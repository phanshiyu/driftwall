//! `driftwall studio`, through the binary: the server's guards, the API, and review mode.

// why: clippy's allow-*-in-tests covers only cfg(test) code, and these helpers are not #[test] fns.
#[cfg(test)]
mod support {
    use std::fmt::Write as _;
    use std::fs;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::{Child, ChildStderr, Command, ExitStatus, Stdio};
    use std::time::{Duration, Instant};

    use serde_json::Value;
    use tempfile::TempDir;

    pub const CONTRACT: &str = "flowchart LR\n  ui\n  api\n  db\n  ui --> api\n  %% map ui: src/ui/\n  %% map api: src/api/\n  %% map db: src/db/\n";

    /// A repository: `ui` and `api` and `db`, one file each, and a contract declaring `ui --> api`.
    pub fn repo() -> TempDir {
        let dir = TempDir::new().unwrap();
        let write = |path: &str, body: &str| {
            let full = dir.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, body).unwrap();
        };
        write("architecture.mmd", CONTRACT);
        write("src/ui/screen.ts", "import \"../api/handler\";\n");
        write("src/api/handler.ts", "");
        write("src/db/store.ts", "");
        dir
    }

    pub struct Reply {
        pub status: u16,
        pub head: String,
        pub body: String,
    }

    impl Reply {
        pub fn json(&self) -> Value {
            serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.body))
        }
    }

    /// A running studio, killed when it goes out of scope, however the test ends.
    pub struct Studio {
        child: Child,
        pub port: u16,
        pub token: String,
        _stderr: BufReader<ChildStderr>,
        pub dir: TempDir,
    }

    impl Drop for Studio {
        fn drop(&mut self) {
            drop(self.child.kill());
            drop(self.child.wait());
        }
    }

    impl Studio {
        pub fn start(dir: TempDir, extra: &[&str]) -> Self {
            let mut child = Command::new(env!("CARGO_BIN_EXE_driftwall"))
                .arg("studio")
                .arg(dir.path())
                .arg("--no-open")
                .args(extra)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let mut stderr = BufReader::new(child.stderr.take().unwrap());
            let mut line = String::new();
            stderr.read_line(&mut line).unwrap();
            let url = line
                .trim()
                .strip_prefix("studio: http://127.0.0.1:")
                .unwrap_or_else(|| panic!("no URL in {line:?}"));
            let (port, token) = url.split_once("/#t=").unwrap();
            let (port, token) = (port.parse().unwrap(), token.to_owned());
            let studio = Self {
                child,
                port,
                token,
                _stderr: stderr,
                dir,
            };
            // why: the first scan runs while the server already answers; most tests want its state.
            studio.get("/api/version");
            studio
        }

        pub fn contract(&self) -> String {
            fs::read_to_string(self.dir.path().join("architecture.mmd")).unwrap()
        }

        pub fn write_contract(&self, text: &str) {
            fs::write(self.dir.path().join("architecture.mmd"), text).unwrap();
        }

        /// One raw request. `None` leaves a header out.
        pub fn raw(
            &self,
            method: &str,
            path: &str,
            host: Option<&str>,
            token: Option<&str>,
            content_type: Option<&str>,
            body: &[u8],
        ) -> Reply {
            let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(20)))
                .unwrap();
            let mut head = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
            if let Some(host) = host {
                write!(head, "Host: {host}\r\n").unwrap();
            }
            if let Some(token) = token {
                write!(head, "X-Driftwall-Token: {token}\r\n").unwrap();
            }
            if let Some(kind) = content_type {
                write!(head, "Content-Type: {kind}\r\n").unwrap();
            }
            write!(head, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
            let mut bytes = Vec::new();
            // why: the server may close with unread bytes pending; what arrived is still the answer.
            drop(stream.read_to_end(&mut bytes));
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
            let status = head.split(' ').nth(1).unwrap().parse().unwrap();
            Reply {
                status,
                head: head.to_lowercase(),
                body: body.to_owned(),
            }
        }

        /// A GET with the token; a `202` is the studio still building its first state, so it asks again.
        pub fn get(&self, path: &str) -> Reply {
            let host = format!("127.0.0.1:{}", self.port);
            let started = Instant::now();
            loop {
                let reply = self.raw("GET", path, Some(&host), Some(&self.token), None, b"");
                if reply.status != 202 || started.elapsed() > Duration::from_secs(60) {
                    return reply;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }

        pub fn post(&self, path: &str, body: &Value) -> Reply {
            let host = format!("127.0.0.1:{}", self.port);
            self.raw(
                "POST",
                path,
                Some(&host),
                Some(&self.token),
                Some("application/json"),
                body.to_string().as_bytes(),
            )
        }

        pub fn state(&self) -> Value {
            self.get("/api/state").json()
        }

        pub fn version(&self) -> String {
            self.get("/api/version").json()["version"]
                .as_str()
                .unwrap()
                .to_owned()
        }

        /// Waits for the process to exit; returns its status and what it printed on stdout.
        pub fn finish(&mut self) -> (ExitStatus, String) {
            let started = Instant::now();
            let status = loop {
                if let Some(status) = self.child.try_wait().unwrap() {
                    break status;
                }
                assert!(started.elapsed() < Duration::from_secs(30), "still running");
                std::thread::sleep(Duration::from_millis(50));
            };
            let mut out = String::new();
            self.child
                .stdout
                .take()
                .unwrap()
                .read_to_string(&mut out)
                .unwrap();
            (status, out)
        }
    }

    pub fn proposal_file(text: &str) -> (TempDir, String) {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("new.mmd");
        std::fs::write(&file, text).unwrap();
        (dir, file.to_string_lossy().into_owned())
    }

    pub fn add_edge(from: &str, to: &str) -> Value {
        serde_json::json!({ "op": "add_edge", "from": from, "to": to, "kind": "implemented" })
    }
}

use serde_json::json;
use support::{CONTRACT, Studio, add_edge, proposal_file, repo};

fn started() -> Studio {
    Studio::start(repo(), &[])
}

fn with_edge(edge: &str) -> String {
    CONTRACT.replace("  ui --> api\n", &format!("  ui --> api\n  {edge}\n"))
}

fn review(proposal: &str, extra: &[&str]) -> (Studio, tempfile::TempDir) {
    let (keep, file) = proposal_file(proposal);
    let mut args = vec!["--propose", file.as_str()];
    args.extend_from_slice(extra);
    (Studio::start(repo(), &args), keep)
}

#[test]
fn an_api_request_without_the_token_is_401() {
    let studio = started();
    let host = format!("127.0.0.1:{}", studio.port);
    let none = studio.raw("GET", "/api/state", Some(&host), None, None, b"");
    assert_eq!(none.status, 401);
    let wrong = studio.raw("GET", "/api/state", Some(&host), Some("nope"), None, b"");
    assert_eq!(wrong.status, 401);
    assert_eq!(studio.get("/api/state").status, 200);
}

#[test]
fn another_host_name_is_403_and_localhost_is_fine() {
    let studio = started();
    let token = Some(studio.token.as_str());
    let evil = studio.raw("GET", "/api/state", Some("evil.example"), token, None, b"");
    assert_eq!(evil.status, 403);
    let rebound = format!("evil.example:{}", studio.port);
    assert_eq!(
        studio
            .raw("GET", "/", Some(&rebound), None, None, b"")
            .status,
        403
    );
    assert_eq!(studio.raw("GET", "/", None, None, None, b"").status, 403);
    let local = format!("localhost:{}", studio.port);
    assert_eq!(
        studio
            .raw("GET", "/api/state", Some(&local), token, None, b"")
            .status,
        200
    );
}

#[test]
fn a_post_must_be_json_and_at_most_a_mebibyte() {
    let studio = started();
    let host = format!("127.0.0.1:{}", studio.port);
    let token = Some(studio.token.as_str());
    let text = studio.raw(
        "POST",
        "/api/layout",
        Some(&host),
        token,
        Some("text/plain"),
        b"{}",
    );
    assert_eq!(text.status, 415);
    let none = studio.raw("POST", "/api/layout", Some(&host), token, None, b"{}");
    assert_eq!(none.status, 415);
    let big = vec![b' '; (1 << 20) + 1];
    let json = Some("application/json");
    let huge = studio.raw("POST", "/api/layout", Some(&host), token, json, &big);
    assert_eq!(huge.status, 413);
    let exact = vec![b' '; 1 << 20];
    let fits = studio.raw("POST", "/api/layout", Some(&host), token, json, &exact);
    assert_eq!(
        fits.status, 400,
        "a body at the cap is read, then found to be empty JSON"
    );
    let bad = studio.raw("POST", "/api/layout", Some(&host), token, json, b"{");
    assert_eq!(bad.status, 400);
}

#[test]
fn the_page_and_its_files_are_served_without_cors_and_nothing_else_is() {
    let studio = started();
    let index = studio.get("/");
    assert_eq!(index.status, 200);
    assert!(index.head.contains("text/html"));
    assert!(index.body.contains("main.js"));
    let js = studio.get("/ui/main.js");
    assert!(js.head.contains("text/javascript"), "{}", js.head);
    assert!(studio.get("/ui/app.css").head.contains("text/css"));
    for missing in [
        "/ui/../mod.rs",
        "/ui/",
        "/ui/nope.js",
        "/nowhere",
        "/api/nowhere",
    ] {
        assert_eq!(studio.get(missing).status, 404, "{missing}");
    }
    assert!(!studio.get("/api/state").head.contains("access-control"));
    let svg = studio.get("/api/svg");
    assert!(svg.head.contains("image/svg+xml"));
    assert!(svg.body.starts_with("<svg") || svg.body.contains("<svg"));
}

#[test]
fn the_state_has_every_part() {
    let studio = started();
    let state = studio.state();
    assert_eq!(state["version"].as_str().unwrap().len(), 32);
    assert_eq!(state["version"], studio.version());
    assert_eq!(state["contract_path"], "architecture.mmd");
    assert_eq!(state["source"], CONTRACT);
    assert_eq!(state["outline"]["edges"].as_array().unwrap().len(), 1);
    assert_eq!(state["lint"]["summary"]["errors"], 0);
    assert!(state["brief"]["nodes"].as_array().unwrap().len() >= 3);
    assert_eq!(state["drawing"]["nodes"].as_array().unwrap().len(), 3);
    assert_eq!(state["atlas"]["nodes"].as_array().unwrap().len(), 3);
    assert_ne!(state["atlas"]["levels"].as_array().map(Vec::len), Some(0));
    assert!(state["parse_error"].is_null());
    assert_eq!(state["stale"], false);
    assert!(state["review"].is_null());
}

#[test]
fn layout_remembers_the_collapsed_set_for_the_state() {
    let dir = repo();
    let text =
        "flowchart LR\n  subgraph g[\"G\"]\n    a\n    b\n  end\n  c\n  a --> b\n  b --> c\n";
    std::fs::write(dir.path().join("architecture.mmd"), text).unwrap();
    let studio = Studio::start(dir, &[]);
    assert_eq!(
        studio.state()["drawing"]["nodes"].as_array().unwrap().len(),
        3
    );
    let reply = studio.post("/api/layout", &json!({ "collapsed": ["g"] }));
    assert_eq!(reply.status, 200);
    assert_eq!(
        reply.json()["drawing"]["nodes"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        studio.state()["drawing"]["nodes"].as_array().unwrap().len(),
        1
    );
    studio.post("/api/layout", &json!({ "collapsed": [] }));
    assert_eq!(
        studio.state()["drawing"]["nodes"].as_array().unwrap().len(),
        3
    );
}

#[test]
fn an_edit_writes_exactly_its_line_and_a_stale_base_or_bad_op_changes_nothing() {
    let studio = started();
    let before = studio.contract();
    let base = studio.version();
    let reply = studio.post(
        "/api/edit",
        &json!({ "base": base, "ops": [add_edge("api", "db")] }),
    );
    assert_eq!(reply.status, 200, "{}", reply.body);
    let after = studio.contract();
    let added: Vec<&str> = after
        .lines()
        .filter(|l| !before.lines().any(|b| b == *l))
        .collect();
    assert_eq!(added, ["  api --> db"]);
    let kept: Vec<&str> = after.lines().filter(|l| *l != "  api --> db").collect();
    assert_eq!(kept, before.lines().collect::<Vec<_>>());
    let state = reply.json();
    assert_eq!(state["source"], after);
    assert_eq!(state["outline"]["edges"].as_array().unwrap().len(), 2);

    let outdated = studio.post(
        "/api/edit",
        &json!({ "base": base, "ops": [add_edge("ui", "db")] }),
    );
    assert_eq!(outdated.status, 409);
    assert_eq!(outdated.json()["state"]["source"], after);
    assert_eq!(studio.contract(), after);

    let current = studio.version();
    let bad = studio.post(
        "/api/edit",
        &json!({ "base": current, "ops": [add_edge("ui", "db"), add_edge("ui", "nowhere")] }),
    );
    assert_eq!(bad.status, 422);
    assert_eq!(bad.json()["index"], 1);
    assert!(bad.json()["error"].is_string());
    assert_eq!(studio.contract(), after);
    let nonsense = studio.post(
        "/api/edit",
        &json!({ "base": current, "ops": [{ "op": "dance" }] }),
    );
    assert_eq!(nonsense.status, 422);
    assert_eq!(nonsense.json()["index"], 0);
}

#[test]
fn a_node_is_what_neighbors_prints_and_an_unknown_one_is_404() {
    let studio = started();
    for id in ["ui", "api"] {
        let printed = std::process::Command::new(env!("CARGO_BIN_EXE_driftwall"))
            .args(["neighbors", id, "--format", "json"])
            .arg(studio.dir.path())
            .output()
            .unwrap();
        assert_eq!(printed.status.code(), Some(0));
        let expected: serde_json::Value = serde_json::from_slice(&printed.stdout).unwrap();
        let reply = studio.get(&format!("/api/node/{id}"));
        assert_eq!(reply.status, 200, "{}", reply.body);
        assert_eq!(reply.json(), expected, "{id}");
        assert_eq!(studio.get(&format!("/api/node/{id}")).json(), expected);
    }
    assert_eq!(studio.get("/api/node/nowhere").status, 404);
    assert_eq!(studio.get("/api/node/").status, 404);
    let host = format!("127.0.0.1:{}", studio.port);
    let none = studio.raw("GET", "/api/node/ui", Some(&host), None, None, b"");
    assert_eq!(none.status, 401);
    let evil = studio.raw(
        "GET",
        "/api/node/ui",
        Some("evil.example"),
        Some(&studio.token),
        None,
        b"",
    );
    assert_eq!(evil.status, 403);
    let base = studio.version();
    let edit = studio.post(
        "/api/edit",
        &json!({ "base": base, "ops": [add_edge("ui", "db")] }),
    );
    assert_eq!(edit.status, 200);
    let after = studio.get("/api/node/ui").json();
    assert!(after.to_string().contains("db"), "{after}");
}

#[test]
fn an_edit_keeps_crlf_line_ends() {
    let dir = repo();
    let crlf = CONTRACT.replace('\n', "\r\n");
    std::fs::write(dir.path().join("architecture.mmd"), &crlf).unwrap();
    let studio = Studio::start(dir, &[]);
    let base = studio.version();
    let reply = studio.post(
        "/api/edit",
        &json!({ "base": base, "ops": [add_edge("api", "db")] }),
    );
    assert_eq!(reply.status, 200);
    let after = studio.contract();
    assert!(after.contains("  api --> db\r\n"));
    assert_eq!(after.matches('\n').count(), after.matches("\r\n").count());
}

#[test]
fn an_external_edit_or_a_broken_one_changes_the_version_and_keeps_the_last_good_state() {
    let studio = started();
    let first = studio.version();
    studio.write_contract(&with_edge("api --> db"));
    let second = studio.version();
    assert_ne!(first, second);
    let started = std::time::Instant::now();
    let state = loop {
        let state = studio.state();
        if state["outline"]["edges"].as_array().unwrap().len() == 2 {
            break state;
        }
        assert!(
            started.elapsed().as_secs() < 5,
            "state never followed the file"
        );
    };
    assert_eq!(state["stale"], false);

    studio.write_contract("flowchart LR\n  a\n  a --> nowhere\n");
    let broken = studio.state();
    assert_eq!(broken["stale"], true);
    assert_eq!(broken["parse_error"]["line"], 3);
    assert!(
        broken["parse_error"]["message"]
            .as_str()
            .unwrap()
            .contains("nowhere")
    );
    assert_eq!(broken["outline"]["edges"].as_array().unwrap().len(), 2);
    assert_eq!(broken["source"], "flowchart LR\n  a\n  a --> nowhere\n");
    assert_ne!(studio.version(), second);
}

#[test]
fn a_code_edit_changes_the_version_within_five_seconds() {
    let studio = started();
    let first = studio.version();
    std::fs::write(studio.dir.path().join("src/db/more.ts"), "").unwrap();
    let started = std::time::Instant::now();
    while studio.version() == first {
        assert!(started.elapsed().as_secs() < 5, "version never moved");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[test]
fn a_review_lists_what_the_file_on_disk_lints_and_what_the_proposal_would() {
    let without = CONTRACT.replace("  ui --> api\n", "");
    let dir = repo();
    std::fs::write(dir.path().join("architecture.mmd"), &without).unwrap();
    let (_keep, file) = proposal_file(CONTRACT);
    let studio = Studio::start(dir, &["--propose", file.as_str()]);
    let review = studio.state()["review"].clone();
    let baseline = review["baseline"].as_array().unwrap();
    assert_eq!(baseline.len(), 1, "{baseline:?}");
    assert_eq!(baseline[0]["kind"], "undeclared-edge");
    assert!(baseline[0]["severity"].is_string());
    let key = baseline[0]["key"].as_str().unwrap().to_owned();
    assert_ne!(key, "");
    assert_eq!(review["proposed"], json!([]));
    // the file changes underneath: the baseline follows it
    studio.write_contract(CONTRACT);
    let started = std::time::Instant::now();
    let moved = loop {
        let state = studio.state();
        if state["review"]["baseline"] == json!([]) {
            break state;
        }
        assert!(started.elapsed().as_secs() < 10, "baseline never moved");
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    assert_eq!(moved["review"]["conflict"], true);
}

#[test]
fn a_review_of_a_new_contract_has_no_baseline() {
    let dir = repo();
    std::fs::remove_file(dir.path().join("architecture.mmd")).unwrap();
    let (_keep, file) = proposal_file(CONTRACT);
    let studio = Studio::start(dir, &["--propose", file.as_str()]);
    assert_eq!(studio.state()["review"]["baseline"], json!(null));
}

#[test]
fn review_accept_writes_the_edited_proposal_and_prints_one_line() {
    let proposal = with_edge("api --> db");
    let (mut studio, _keep) = review(
        &proposal,
        &["--message", "db is below api", "--focus", "api->db"],
    );
    let state = studio.state();
    assert_eq!(state["source"], proposal);
    assert_eq!(state["review"]["message"], "db is below api");
    assert_eq!(
        state["review"]["focus"],
        json!({ "from": "api", "to": "db" })
    );
    assert_eq!(state["review"]["original_source"], CONTRACT);
    assert_eq!(state["review"]["conflict"], false);
    assert_eq!(
        state["review"]["original_outline"]["edges"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        state["review"]["changes"],
        json!([{ "change": "added_edges", "from": "api", "to": "db", "kind": "implemented" }])
    );
    assert_eq!(state["outline"]["edges"].as_array().unwrap().len(), 2);

    let edit = studio.post(
        "/api/edit",
        &json!({ "base": state["version"], "ops": [add_edge("ui", "db")] }),
    );
    assert_eq!(edit.status, 200, "{}", edit.body);
    assert_eq!(
        studio.contract(),
        CONTRACT,
        "an edit must not touch the file before accept"
    );
    let version = studio.version();
    let accepted = studio.post(
        "/api/review/accept",
        &json!({ "base": version, "note": "ok" }),
    );
    assert_eq!(accepted.status, 200);
    assert_eq!(accepted.json(), json!({ "ok": true }));
    let (status, out) = studio.finish();
    assert_eq!(status.code(), Some(0));
    assert_eq!(out.lines().count(), 1, "{out}");
    let line: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(line["decision"], "accepted");
    assert_eq!(line["edited"], true);
    assert_eq!(line["note"], "ok");
    assert_eq!(line["changes"].as_array().unwrap().len(), 2);
    assert!(studio.contract().contains("  ui --> db\n"));
    assert!(studio.contract().contains("  api --> db\n"));
}

#[test]
fn review_accept_without_an_edit_says_edited_false() {
    let proposal = with_edge("api --> db");
    let (mut studio, _keep) = review(&proposal, &[]);
    let version = studio.version();
    let accepted = studio.post(
        "/api/review/accept",
        &json!({ "base": version, "note": "" }),
    );
    assert_eq!(accepted.status, 200);
    let (status, out) = studio.finish();
    assert_eq!(status.code(), Some(0));
    let line: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(line["edited"], false);
    assert_eq!(studio.contract(), proposal);
}

#[test]
fn review_reject_exits_1_and_leaves_the_file() {
    let (mut studio, _keep) = review(&with_edge("api --> db"), &[]);
    let rejected = studio.post("/api/review/reject", &json!({ "note": "no" }));
    assert_eq!(rejected.status, 200);
    let (status, out) = studio.finish();
    assert_eq!(status.code(), Some(1));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&out).unwrap(),
        json!({ "decision": "rejected", "note": "no", "changes": [] })
    );
    assert_eq!(studio.contract(), CONTRACT);
}

#[test]
fn review_times_out_with_exit_1() {
    let (mut studio, _keep) = review(&with_edge("api --> db"), &["--timeout", "1"]);
    let (status, out) = studio.finish();
    assert_eq!(status.code(), Some(1));
    assert_eq!(out.trim(), r#"{"decision":"timeout"}"#);
    assert_eq!(studio.contract(), CONTRACT);
}

#[test]
fn review_accept_is_refused_when_the_file_changed_underneath() {
    let (studio, _keep) = review(&with_edge("api --> db"), &[]);
    let external = with_edge("ui --> db");
    studio.write_contract(&external);
    let state = studio.state();
    assert_eq!(state["review"]["conflict"], true);
    let accepted = studio.post(
        "/api/review/accept",
        &json!({ "base": state["version"], "note": "" }),
    );
    assert_eq!(accepted.status, 409);
    assert_eq!(studio.contract(), external);
    let outdated = studio.post("/api/review/accept", &json!({ "base": "0", "note": "" }));
    assert_eq!(outdated.status, 409);
}

#[test]
fn accept_outside_review_is_404() {
    let studio = started();
    let reply = studio.post("/api/review/accept", &json!({ "base": studio.version() }));
    assert_eq!(reply.status, 404);
}

#[test]
fn an_unparsable_proposal_exits_2_with_the_parse_error() {
    let (_keep, file) = proposal_file("flowchart LR\n  a\n  a --> nowhere\n");
    let dir = repo();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_driftwall"))
        .args(["studio", "--no-open", "--propose", &file])
        .arg(dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("does not parse") && stderr.contains("nowhere"),
        "{stderr}"
    );
    assert_eq!(output.stdout.len(), 0);
}

#[test]
fn a_proposal_may_come_from_stdin() {
    use std::io::Write;
    let dir = repo();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_driftwall"))
        .args(["studio", "--no-open", "--propose", "-", "--timeout", "1"])
        .arg(dir.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(with_edge("api --> db").as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        r#"{"decision":"timeout"}"#
    );
}

#[test]
fn two_edits_on_one_base_give_one_200_and_one_409_and_a_whole_file() {
    let studio = started();
    let base = studio.version();
    let bodies = [
        json!({ "base": base, "ops": [add_edge("api", "db")] }),
        json!({ "base": base, "ops": [add_edge("ui", "db")] }),
    ];
    let statuses: Vec<u16> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for body in &bodies {
            handles.push(scope.spawn(|| studio.post("/api/edit", body).status));
        }
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut sorted = statuses.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, [200, 409], "{statuses:?}");
    let text = studio.contract();
    assert!(text.starts_with("flowchart LR\n"), "{text}");
    assert_eq!(
        text.lines().filter(|l| l.contains("--> db")).count(),
        1,
        "{text}"
    );
}

#[test]
fn many_parallel_connections_all_get_an_answer_while_a_slow_one_sits_open() {
    let studio = started();
    let mut slow = std::net::TcpStream::connect(("127.0.0.1", studio.port)).unwrap();
    std::io::Write::write_all(&mut slow, b"GET /api/ver").unwrap();
    let statuses: Vec<u16> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for _ in 0..200 {
            handles.push(scope.spawn(|| studio.get("/api/version").status));
        }
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(statuses.iter().all(|s| *s == 200), "{statuses:?}");
    drop(slow);
}

#[test]
fn a_missing_contract_is_named_with_the_os_reason_like_every_other_command() {
    let dir = repo();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_driftwall"))
        .args(["studio", "--no-open", "--contract", "nope.mmd"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("cannot read the contract nope.mmd")
            && stderr.contains("No such file or directory"),
        "{stderr}"
    );
}

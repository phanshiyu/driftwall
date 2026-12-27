#!/usr/bin/env python3
"""The supply chain rules for Rust crates that cargo-deny can't check: how old a release is.

    check-cargo-rules.py [--all]

Looks at every crate in Cargo.lock that origin/main doesn't have yet, or at all of them. A release
younger than 7 days is let in only for a security fix, named in deny.toml on a line of its own:
    # release-age-exception: NAME@VERSION RUSTSEC-2026-0001
"""
import concurrent.futures, datetime, json, pathlib, re, subprocess, sys, urllib.request

DAYS = 7
ROOT = pathlib.Path(__file__).resolve().parent.parent
INDEX = "registry+https://github.com/rust-lang/crates.io-index"
EXCEPTION = re.compile(r"^\s*# release-age-exception: (\S+@\S+) (?:RUSTSEC-\d{4}-\d{4}|CVE-\d{4}-\d{4,}|GHSA(?:-[a-z0-9]{4}){3})\b", re.M)


def crates(text):
    # Cargo writes this file itself, always in the same shape.
    found = {}
    for block in text.split("[[package]]")[1:]:
        package = dict(re.findall(r'^(name|version|source|checksum) = "([^"]*)"$', block, re.M))
        if "source" in package:
            found[package["name"], package["version"]] = package
    return found


def ask(crate):
    name, version = crate
    request = urllib.request.Request(
        f"https://crates.io/api/v1/crates/{name}/{version}", headers={"User-Agent": "cargo-release-age-check"}
    )
    with urllib.request.urlopen(request, timeout=60) as answer:
        said = json.load(answer)["version"]
    released = datetime.datetime.strptime(said["created_at"][:19] + "+0000", "%Y-%m-%dT%H:%M:%S%z")
    return released, said["checksum"], said["yanked"]


def main():
    now = crates((ROOT / "Cargo.lock").read_text())
    known = subprocess.run(["git", "show", "origin/main:Cargo.lock"], cwd=ROOT, capture_output=True, text=True)
    old = {} if "--all" in sys.argv[1:] or known.returncode else crates(known.stdout)
    allowed = set(EXCEPTION.findall((ROOT / "deny.toml").read_text()))
    problems = [f"{n} {v} doesn't come from crates.io" for (n, v), p in now.items() if p["source"] != INDEX]
    problems += [f"the exception for {e} is not needed any more" for e in allowed if tuple(e.rsplit("@", 1)) not in now]
    new = [crate for crate in now if crate not in old and now[crate]["source"] == INDEX]
    # crates.io asks for no more than a few requests at a time.
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        for crate, answer in [(c, pool.submit(ask, c)) for c in new]:
            label = "@".join(crate)
            try:
                released, checksum, yanked = answer.result()
            except Exception as error:
                problems.append(f"cannot check {label} with crates.io: {error}")
                continue
            days = (datetime.datetime.now(datetime.timezone.utc) - released).total_seconds() / 86400
            if days < DAYS and label not in allowed:
                problems.append(f"{label} was published {days:.1f} days ago; it must be {DAYS} days old")
            if checksum != now[crate].get("checksum"):
                problems.append(f"{label} has another checksum on crates.io")
            if yanked:
                problems.append(f"{label} was withdrawn by its authors")
    if len(now) != (ROOT / "Cargo.lock").read_text().count("\nsource = "):
        problems.append("Cargo.lock is not in the shape this check knows")
    for problem in problems:
        print(f"cargo rules: {problem}", file=sys.stderr)
    print(f"cargo rules: {len(new)} crates checked")
    return 1 if problems else 0


sys.exit(main())

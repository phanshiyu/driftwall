//! Opens the studio in the user's browser.

use std::process::{Command, Stdio};

/// Asks the system to open `url`. A failure is ignored: the URL is printed anyway.
pub fn open(url: &str) {
    let (program, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(windows) {
        ("cmd", vec!["/c", "start", "", url])
    } else {
        ("xdg-open", vec![url])
    };
    let started = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    // why: a machine with no browser or no opener still has the printed URL.
    drop(started);
}

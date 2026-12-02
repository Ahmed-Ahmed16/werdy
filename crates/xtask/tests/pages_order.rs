//! Deployment order must follow main even when CI finishes in another order.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn commit(dir: &Path, path: &str, content: &str) -> String {
    fs::write(dir.join(path), content).unwrap();
    git(dir, &["add", path]);
    git(dir, &["commit", "-qm", content]);
    git(dir, &["rev-parse", "HEAD"])
}

fn eligible(dir: &Path, candidate: &str, main: &str, live: &str) -> bool {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["pages", "can-publish", candidate, main, live])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

#[test]
fn older_runs_cannot_replace_newer_successful_deployments() {
    let dir = std::env::temp_dir().join(format!("werdy-pages-order-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    git(&dir, &["config", "user.name", "test"]);
    git(&dir, &["config", "user.email", "ci@example.invalid"]);
    let before = commit(&dir, "app.rs", "original");
    let app = commit(&dir, "app.rs", "first app update");
    let docs = commit(&dir, "README.md", "instructions");
    let newer = commit(&dir, "app.rs", "second app update");

    assert!(eligible(&dir, &app, &docs, &before));
    assert!(eligible(&dir, &app, &newer, &before));
    assert!(eligible(&dir, &newer, &newer, &app));
    assert!(!eligible(&dir, &app, &newer, &newer));
    assert!(!eligible(&dir, &newer, &newer, &newer));
    assert!(!eligible(&dir, &newer, &docs, &before));
    assert!(eligible(&dir, &app, &docs, ""));
    fs::remove_dir_all(dir).unwrap();
}

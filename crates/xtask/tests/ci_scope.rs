//! The PR can receive another commit after main has moved.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
    let result = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

fn commit(dir: &Path, file: &str, content: &str) {
    fs::write(dir.join(file), content).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "-qm", content]);
}

fn scope(dir: &Path, args: &[&str]) -> String {
    let result = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("ci-scope")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap().trim().to_owned()
}

#[test]
fn compare_the_whole_pr_after_main_moves() {
    let dir = std::env::temp_dir().join(format!("werdy-ci-pr-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "test"]);
    git(&dir, &["config", "user.email", "ci@example.invalid"]);
    commit(&dir, "README.md", "base");
    git(&dir, &["switch", "-qc", "topic"]);
    commit(&dir, "README.md", "first");
    git(&dir, &["switch", "-q", "main"]);
    commit(&dir, "runtime.rs", "main change");
    git(&dir, &["switch", "-q", "topic"]);
    commit(&dir, "README.md", "second");

    assert_eq!(scope(&dir, &["main", "topic"]), "false");
    // Keep looking at the entire PR even if its newest commit only edits docs.
    commit(&dir, "new.rs", "PR code");
    commit(&dir, "README.md", "third");
    assert_eq!(scope(&dir, &["main", "topic"]), "true");
    assert_eq!(scope(&dir, &["HEAD^"]), "false");
    assert_eq!(scope(&dir, &["HEAD^^"]), "true");
    fs::remove_dir_all(&dir).unwrap();
}

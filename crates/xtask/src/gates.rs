//! The CI gates, run locally.

use crate::process::{self, Step};

/// The gates in the order CI runs them. A test checks that each one still
/// appears in the routine or manual Android workflow.
/// The headless Chrome tests are left out: they need chromedriver.
pub fn steps(android: bool) -> Vec<Step> {
    let mut steps = vec![
        Step::cargo(&["fmt", "--all", "--", "--check"]),
        Step::cargo(&[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]),
        // `cargo xtask` is this program running as `target/debug/xtask.exe`.
        // Windows will not overwrite a running exe, so a step that builds the
        // whole workspace, xtask included, can fail while it relinks that file.
        // Test the other crates here and xtask in the next step, which resolves
        // its dependencies as `cargo xtask` did and so reuses the exe.
        Step::cargo(&["test", "--workspace", "--exclude", "xtask"]),
        Step::cargo(&["test", "-p", "xtask"]),
        Step::cargo(&[
            "clippy",
            "-p",
            "werdy-app",
            "--target",
            "wasm32-unknown-unknown",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]),
    ];
    if android {
        steps.push(Step::cargo(&[
            "clippy",
            "-p",
            "werdy-app",
            "--target",
            "x86_64-linux-android",
            "--no-default-features",
            "--features",
            "mobile",
            "--",
            "-D",
            "warnings",
        ]));
        steps.push(
            Step::new(
                "dx",
                &[
                    "build",
                    "--android",
                    "--no-default-features",
                    "--features",
                    "mobile",
                    "--target",
                    "aarch64-linux-android",
                ],
            )
            .in_dir("crates/werdy-app"),
        );
    }
    steps
}

pub fn run(android: bool, dry_run: bool) -> Result<(), String> {
    eprintln!(
        "The WebKit and Chromium smoke is a CI gate. It needs Playwright browsers, PowerShell and a prepared Pages build. For the local commands, see the webkit job in .github/workflows/ci.yml."
    );
    process::run_all(&steps(android), dry_run)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CI: &str = include_str!("../../../.github/workflows/ci.yml");

    const ANDROID: &str = include_str!("../../../.github/workflows/android-debug.yml");

    /// A Windows checkout with `core.autocrlf` turns workflow files into CRLF,
    /// which would break the multi line searches below.
    fn lf(text: &str) -> String {
        text.replace("\r\n", "\n")
    }

    #[test]
    fn every_gate_is_a_command_ci_runs() {
        for step in steps(true) {
            let command = step.to_string();
            assert!(
                CI.contains(&command) || ANDROID.contains(&command),
                "missing gate: {command}"
            );
        }
    }

    #[test]
    fn no_gate_builds_the_running_xtask_exe_with_the_workspace() {
        // A whole workspace build can relink the running `xtask.exe`, which
        // Windows refuses (#371). Only `-p xtask` may build xtask, so it reuses
        // the exe that `cargo xtask` started.
        for step in steps(true) {
            let builds = step.args.first().is_some_and(|command| {
                matches!(*command, "build" | "test" | "run" | "bench" | "install")
            });
            let whole_workspace = step.args.contains(&"--workspace");
            let excludes_xtask = step
                .args
                .windows(2)
                .any(|pair| pair == ["--exclude", "xtask"]);
            assert!(
                !(builds && whole_workspace && !excludes_xtask),
                "gate would build xtask with the workspace: {step}"
            );
        }
    }

    #[test]
    fn xtask_is_tested_on_its_own() {
        assert!(
            steps(false)
                .iter()
                .any(|s| s.to_string() == "cargo test -p xtask")
        );
    }

    #[test]
    fn routine_ci_does_not_build_an_apk() {
        assert!(!CI.contains("dx build --android"));
        assert!(ANDROID.contains("  workflow_dispatch:"));
        assert!(!ANDROID.contains("  pull_request:"));
    }

    #[test]
    fn merge_candidates_run_all_suites() {
        const SQL: &str = include_str!("../../../.github/workflows/sql-tests.yml");
        assert!(lf(CI).contains("  merge_group:\n    types: [checks_requested]"));
        for workflow in [ANDROID, SQL] {
            assert!(workflow.contains("  workflow_call:"));
        }
    }

    #[test]
    fn pages_runs_when_merge_queue_jobs_are_skipped() {
        let ci = lf(CI);
        let pages = ci
            .split("\n  pages:\n")
            .nth(1)
            .expect("ci.yml must define a pages job");
        assert!(
            pages.contains("!cancelled()") || pages.contains("always()"),
            "pages needs an explicit status function so skipped merge queue ancestors do not skip publication"
        );
        assert!(pages.contains("needs.check.result == 'success'"));
        assert!(pages.contains("needs.webkit.result == 'success'"));
    }

    #[test]
    fn android_gates_run_only_when_asked() {
        let mentions_android = |step: &Step| step.to_string().contains("android");
        assert!(!steps(false).iter().any(mentions_android));
        assert_eq!(
            steps(true).iter().filter(|s| mentions_android(s)).count(),
            2
        );
    }
}

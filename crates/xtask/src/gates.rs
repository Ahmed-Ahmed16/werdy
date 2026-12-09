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
        Step::cargo(&["test", "--workspace"]),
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
    fn routine_ci_does_not_build_an_apk() {
        assert!(!CI.contains("dx build --android"));
        assert!(ANDROID.contains("  workflow_dispatch:"));
        assert!(!ANDROID.contains("  pull_request:"));
    }

    #[test]
    fn merge_candidates_run_all_suites() {
        const SQL: &str = include_str!("../../../.github/workflows/sql-tests.yml");
        assert!(CI.contains("  merge_group:\n    types: [checks_requested]"));
        for workflow in [ANDROID, SQL] {
            assert!(workflow.contains("  workflow_call:"));
        }
    }

    #[test]
    fn pages_runs_when_merge_queue_jobs_are_skipped() {
        let pages = CI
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

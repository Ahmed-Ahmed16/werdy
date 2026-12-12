//! Checks that keep shared CI values in one place (#442).

const CI: &str = include_str!("../../../.github/workflows/ci.yml");
const ANDROID: &str = include_str!("../../../.github/workflows/android-debug.yml");
const RELEASE: &str = include_str!("../../../.github/workflows/release.yml");
const SETUP_DX: &str = include_str!("../../../.github/actions/setup-dx/action.yml");
const SQL: &str = include_str!("../../../.github/workflows/sql-tests.yml");
const DEPLOY: &str = include_str!("../../../.github/workflows/supabase-deploy.yml");
const PUSH_SETUP: &str = include_str!("../../../.github/workflows/push-setup.yml");
const KEEP_ALIVE: &str = include_str!("../../../.github/workflows/keep-alive.yml");
const APP_CONFIG: &str = include_str!("../../werdy-app/src/account/config.rs");
const APP_CARGO: &str = include_str!("../../werdy-app/Cargo.toml");

/// The project ref in the web app's `SUPABASE_URL`.
fn app_project_ref() -> &'static str {
    APP_CONFIG
        .split("SUPABASE_URL: &str = \"https://")
        .nth(1)
        .and_then(|rest| rest.split(".supabase.co\"").next())
        .expect("config.rs must define SUPABASE_URL")
}

#[test]
fn every_dx_install_uses_the_setup_dx_action() {
    for (name, workflow) in [("ci", CI), ("android", ANDROID), ("release", RELEASE)] {
        assert!(
            workflow.contains("uses: ./.github/actions/setup-dx"),
            "{name} must install dx with setup-dx"
        );
        assert!(
            !workflow.contains("dioxus-cli") && !workflow.contains("dioxus/releases"),
            "{name} installs dx on its own"
        );
        assert!(
            workflow.contains("dx-${{ hashFiles('.github/actions/setup-dx/action.yml') }}"),
            "{name} must key its cache on setup-dx"
        );
    }
}

#[test]
fn setup_dx_installs_the_dioxus_version_the_app_uses() {
    let version = SETUP_DX
        .split("DX_VERSION: ")
        .nth(1)
        .and_then(|rest| rest.lines().next())
        .expect("setup-dx must set DX_VERSION")
        .trim();
    assert!(
        APP_CARGO.contains(&format!("dioxus = \"{version}\"")),
        "setup-dx installs dx {version}, which is not the app's Dioxus"
    );
    assert!(SETUP_DX.contains("sha256sum --check"));
}

#[test]
fn each_workflow_names_the_project_ref_once() {
    let project_ref = app_project_ref();
    assert_eq!(project_ref.len(), 20);
    let line = format!(
        "  SUPABASE_PROJECT_REF: ${{{{ vars.SUPABASE_PROJECT_REF || '{project_ref}' }}}}\n"
    );
    for (name, workflow) in [
        ("supabase-deploy", DEPLOY),
        ("push-setup", PUSH_SETUP),
        ("keep-alive", KEEP_ALIVE),
    ] {
        let workflow = workflow.replace("\r\n", "\n");
        assert!(
            workflow.contains(&format!("\nenv:\n{line}")),
            "{name} must set SUPABASE_PROJECT_REF once, at the top, with the app's ref"
        );
        assert_eq!(
            workflow.matches(project_ref).count(),
            1,
            "{name} must not repeat the project ref"
        );
    }
}

#[test]
fn sql_tests_rerun_the_migrations_a_change_touches() {
    let sql = SQL.replace("\r\n", "\n");
    assert!(sql.contains("--merge-base \"$BASE\" HEAD -- 'supabase/migrations/*.sql'"));
    assert!(sql.contains("github.event.merge_group.base_sha"));
    assert!(sql.contains("fetch-depth: 0"));
}

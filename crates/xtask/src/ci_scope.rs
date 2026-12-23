//! Decide whether a CI run needs the application gates.

use std::process::Command;

/// Documentation and the landing site: files no app check reads. The site
/// has its own `site` job in CI.
fn outside_app(path: &str) -> bool {
    // Rust tests compile these files into their test binaries: the style
    // tests read the tokens and werdy-data reads the approved adhkar.
    if matches!(
        path,
        "docs/design/tokens.md" | "docs/context/adhkar-texts.md"
    ) {
        return false;
    }
    path == "README.md"
        || path.starts_with("landing/")
        || (path.starts_with("docs/") && path.ends_with(".md"))
        || path.strip_prefix("docs/readme/").is_some_and(|name| {
            !name.contains('/') && (name.ends_with(".png") || name.ends_with(".svg"))
        })
}

fn needs_app_checks(paths: &[u8]) -> bool {
    paths
        .split(|byte| *byte == 0)
        .any(|name| !name.is_empty() && !std::str::from_utf8(name).is_ok_and(outside_app))
}

pub fn run(base: &str, pr_head: Option<&str>) -> Result<(), String> {
    // Without rename detection both paths count when code is moved into docs.
    let mut git = Command::new("git");
    git.args(["diff", "--no-renames", "--name-only", "-z"]);
    if pr_head.is_some() {
        git.arg("--merge-base");
    }
    let output = git
        .args(["--end-of-options", base, pr_head.unwrap_or("HEAD"), "--"])
        .output()
        .map_err(|error| format!("could not compare files: {error}"))?;
    if output.status.success() {
        println!("{}", needs_app_checks(&output.stdout));
    } else {
        eprintln!("Comparison unavailable. Running all app checks.");
        println!("true");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readme_and_design_prose_skip_app_checks() {
        assert!(!needs_app_checks(
            b"README.md\0docs/readme/today.png\0docs/readme/mark.svg\0docs/design/plan.md\0"
        ));
    }

    #[test]
    fn approved_adhkar_texts_run_app_checks() {
        // A test in werdy-data compares these tables with the app's data.
        assert!(needs_app_checks(b"docs/context/adhkar-texts.md\0"));
    }

    #[test]
    fn landing_site_changes_skip_app_checks() {
        assert!(!needs_app_checks(
            b"landing/src/pages/index.astro\0landing/package-lock.json\0docs/readme/today-ar.png\0"
        ));
    }

    #[test]
    fn tokens_mixed_changes_and_unknown_paths_run_every_gate() {
        for files in [
            &b"docs/design/tokens.md\0"[..],
            b"README.md\0crates/app.rs\0",
            b"docs/old.sql\0docs/new.md\0",
            b".github/workflows/ci.yml\0",
            b"docs/readme/code.js\0",
            b"docs/readme/image.png\n.rs\0",
            b"docs/\xff.md\0",
            b"README.md\0new-runtime-file\0",
            // The site reads the app's tokens, but so does the app.
            b"landing/src/styles/site.css\0crates/werdy-app/assets/tokens.css\0",
            b"landing.rs\0",
        ] {
            assert!(needs_app_checks(files), "{files:?}");
        }
    }
}

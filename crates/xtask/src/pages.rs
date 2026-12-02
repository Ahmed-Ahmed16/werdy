//! Check the tested Pages commit against main and the live deployment.

use std::process::Command;

fn ancestor(older: &str, newer: &str) -> Result<bool, String> {
    let output = Command::new("git")
        .args(["merge-base", "--is-ancestor", "--", older, newer])
        .output()
        .map_err(|err| format!("could not compare deployment commits: {err}"))?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(format!(
            "could not compare deployment commits: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
    }
}

pub fn can_publish(candidate: &str, main: &str, live: &str) -> Result<(), String> {
    let on_main = ancestor(candidate, main)?;
    // A branch rewrite can remove the live commit from main. In that case
    // a tested build on the new history may replace it.
    let superseded = !live.is_empty() && ancestor(live, main)? && ancestor(candidate, live)?;
    println!("{}", on_main && !superseded);
    Ok(())
}

//! iPhone safe areas (#306). WebKit on Linux has no home indicator, so a
//! browser test cannot see this; these checks keep the two parts of the fix.

const INDEX: &str = include_str!("../index.html");
const CSS: &str = include_str!("../assets/app.css");

/// The rule body of the first CSS rule whose selector is exactly `selector`.
fn rule(selector: &str) -> &'static str {
    let start = CSS
        .find(&format!("\n{selector} {{"))
        .unwrap_or_else(|| panic!("no `{selector}` rule in app.css"));
    let body = &CSS[start..];
    &body[..body.find('}').expect("rule is closed")]
}

#[test]
fn the_page_reaches_under_the_home_indicator() {
    // Without `viewport-fit=cover`, Safari reports every safe area inset as 0.
    let meta = INDEX
        .lines()
        .find(|line| line.contains("name=\"viewport\""))
        .expect("index.html has a viewport meta tag");
    assert!(meta.contains("viewport-fit=cover"), "{meta}");
}

#[test]
fn the_bottom_bar_clears_the_home_indicator() {
    assert!(
        rule(".bottom-nav").contains("env(safe-area-inset-bottom"),
        "{}",
        rule(".bottom-nav")
    );
}

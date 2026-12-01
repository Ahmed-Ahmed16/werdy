//! iPhone safe areas (#306). WebKit on Linux has no home indicator, so a
//! browser test cannot see this; these checks keep the two parts of the fix.

const INDEX: &str = include_str!("../index.html");
const CSS: &str = include_str!("../assets/app.css");

/// The rule body of the first CSS rule whose selector is exactly `selector`.
fn rule(selector: &str) -> Option<&'static str> {
    let start = CSS.find(&format!("\n{selector} {{"))?;
    let body = CSS.get(start..)?;
    body.get(..body.find('}')?)
}

#[test]
fn the_page_reaches_under_the_home_indicator() {
    // Without `viewport-fit=cover`, Safari reports every safe area inset as 0.
    let meta = INDEX
        .lines()
        .find(|line| line.contains("name=\"viewport\""));
    assert!(
        meta.is_some_and(|meta| meta.contains("viewport-fit=cover")),
        "{meta:?}"
    );
}

#[test]
fn the_bottom_bar_clears_the_home_indicator() {
    let bar = rule(".bottom-nav");
    assert!(
        bar.is_some_and(|bar| bar.contains("env(safe-area-inset-bottom")),
        "{bar:?}"
    );
}

//! iPhone safe areas (#306). WebKit on Linux has no home indicator, so a
//! browser test cannot see this; these checks keep the two parts of the fix.

const INDEX: &str = include_str!("../index.html");
const CSS: &str = include_str!("../assets/app.css");

/// The iOS only block that holds every safe area rule.
fn ios_block() -> Option<&'static str> {
    let start = CSS.find("@supports (-webkit-touch-callout: none) {")?;
    CSS.get(start..)
}

/// The body of the first rule for `selector` inside the iOS block.
fn ios_rule(selector: &str) -> Option<&'static str> {
    let block = ios_block()?;
    let body = block.get(block.find(&format!("{selector} {{"))?..)?;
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
fn everything_at_the_bottom_edge_clears_the_home_indicator() {
    for selector in [
        ".bottom-nav",
        ".first-run-footer",
        ".cohort-sheet",
        ".cohort-fab",
    ] {
        let rule = ios_rule(selector);
        assert!(
            rule.is_some_and(|rule| rule.contains("env(safe-area-inset-bottom")),
            "{selector}: {rule:?}"
        );
    }
}

#[test]
fn the_sides_clear_the_notch_in_landscape() {
    let body = ios_rule("body");
    assert!(
        body.is_some_and(
            |body| body.contains("padding-left: env(safe-area-inset-left")
                && body.contains("padding-right: env(safe-area-inset-right")
        ),
        "{body:?}"
    );
}

#[test]
fn no_safe_area_padding_outside_the_ios_block() {
    // The Android webview may report insets of its own; outside iOS the
    // layout must not change.
    let before = CSS
        .find("@supports (-webkit-touch-callout: none) {")
        .and_then(|start| CSS.get(..start));
    assert!(before.is_some_and(|css| !css.contains("safe-area-inset")));
}

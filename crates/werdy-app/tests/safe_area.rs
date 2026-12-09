//! iPhone safe areas (#306). WebKit on Linux has no home indicator, so a
//! browser test cannot see this; these checks keep the two parts of the fix.

const INDEX: &str = include_str!("../index.html");
const CSS: &str = include_str!("../assets/app.css");

const START: &str = "/* Safe areas: start.";
const END: &str = "/* Safe areas: end. */";

/// The section of app.css that holds every safe area rule.
fn section() -> Option<&'static str> {
    CSS.get(CSS.find(START)?..CSS.find(END)?)
}

/// The body of the last rule for `selector` in the section: the one that wins.
fn section_rule(selector: &str) -> Option<&'static str> {
    let section = section()?;
    let body = section.get(section.rfind(&format!("{selector} {{"))?..)?;
    body.get(..body.find('}')?)
}

#[test]
fn only_ios_opts_into_an_edge_to_edge_viewport() {
    // Without `viewport-fit=cover`, Safari reports every safe area inset as 0.
    let meta = INDEX
        .lines()
        .find(|line| line.contains("name=\"viewport\""));
    assert!(
        meta.is_some_and(|meta| !meta.contains("viewport-fit")),
        "{meta:?}"
    );
    let ios_check = INDEX.find(r#"CSS.supports("-webkit-touch-callout", "none")"#);
    let cover = INDEX.find("viewport-fit=cover");
    assert!(ios_check.zip(cover).is_some_and(|(guard, fit)| guard < fit));
    assert!(section().is_some_and(|css| css.contains("@supports (-webkit-touch-callout: none)")));
}

#[test]
fn everything_at_the_bottom_edge_clears_the_home_indicator() {
    for selector in [
        ".bottom-nav",
        ".first-run-footer",
        ".cohort-sheet",
        ".support-sheet",
        ".cohort-fab",
        ".note-dialog",
        ".note-prompt-toast",
    ] {
        let rule = section_rule(selector);
        assert!(
            rule.is_some_and(|rule| rule.contains("env(safe-area-inset-bottom")),
            "{selector}: {rule:?}"
        );
    }
}

#[test]
fn the_page_clears_the_notch_in_portrait_and_landscape() {
    let body = section_rule("body");
    assert!(
        body.is_some_and(|body| body.contains("padding-top: env(safe-area-inset-top")
            && body.contains("padding-left: env(safe-area-inset-left")
            && body.contains("padding-right: env(safe-area-inset-right")),
        "{body:?}"
    );
}

#[test]
fn sticky_navigation_and_scroll_targets_clear_the_top() {
    for (selector, property) in [
        (".reports .report-surface", "scroll-margin-block-start"),
        (".slot-strip", "inset-block-start"),
        (".slot-heading", "inset-block-start"),
        (".slot", "scroll-margin-block-start"),
        (".rail", "top"),
    ] {
        let rule = section_rule(selector);
        assert!(
            rule.is_some_and(
                |body| body.contains(property) && body.contains("env(safe-area-inset-top")
            ),
            "{selector}: {rule:?}"
        );
    }
}

#[test]
fn fixed_sheets_clear_the_sides_of_the_viewport() {
    let css = section().unwrap_or_default();
    for selector in [
        ".support-sheet",
        ".cohort-sheet",
        ".note-dialog",
        ".note-prompt-toast",
    ] {
        assert!(
            css.split('}').any(|rule| {
                rule.rsplit_once('{').is_some_and(|(selectors, body)| {
                    selectors
                        .rsplit("*/")
                        .next()
                        .unwrap_or_default()
                        .split(',')
                        .any(|item| item.trim() == selector)
                        && body.contains("safe-area-inset-left")
                        && body.contains("safe-area-inset-right")
                })
            }),
            "{selector}"
        );
    }
}

#[test]
fn every_safe_area_rule_sits_in_its_section() {
    // One place to read and change them all.
    let outside = CSS
        .find(START)
        .zip(CSS.find(END))
        .and_then(|(start, end)| Some(format!("{}{}", CSS.get(..start)?, CSS.get(end..)?)));
    assert!(outside.is_some_and(|css| !css.contains("safe-area-inset")));
}

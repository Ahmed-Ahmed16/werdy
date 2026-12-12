//! The start page of the Android app (issue 440).
//!
//! On the web, `index.html` holds the start splash and a script that reads the
//! saved look from the browser's records. The Android app does not use that
//! file: its webview opens a page that the app hands over at launch. This
//! module builds that page from `native_index.html`, with the same splash
//! block copied out of `index.html`, so both builds always show the same
//! splash and future themes reach both through `tokens.css`.
//!
//! The Android records live in a file that Rust reads after the page opens, so
//! the page cannot read them in time. Instead the app saves its look (theme,
//! palette, language) in the webview's own storage each time the look changes,
//! and the page reads that small entry on the next start. Nothing extra is read
//! from disk, so the start is no slower.

/// The storage key that keeps the look for the next start.
const LOOK_KEY: &str = "werdy.start";

#[cfg(any(test, feature = "mobile"))]
const TEMPLATE: &str = include_str!("native_index.html");
#[cfg(any(test, feature = "mobile"))]
const WEB_INDEX: &str = include_str!("../index.html");
#[cfg(any(test, feature = "mobile"))]
const SPLASH_START: &str = "<!-- Start splash";
#[cfg(any(test, feature = "mobile"))]
const SPLASH_END: &str = "<!-- End splash";

/// The full start page, with links to the two stylesheets so the splash has
/// its colours before the first paint.
#[cfg(any(test, feature = "mobile"))]
pub(crate) fn page(tokens_css: &str, app_css: &str) -> String {
    TEMPLATE
        .replace("{tokens_css}", &attribute(tokens_css))
        .replace("{app_css}", &attribute(app_css))
        .replace("{splash}", splash(WEB_INDEX))
}

/// The splash block of the web page, from its start comment to its end
/// comment. Empty when either comment is missing, so the app still starts.
#[cfg(any(test, feature = "mobile"))]
fn splash(index: &str) -> &str {
    let Some(start) = index.find(SPLASH_START) else {
        return "";
    };
    match index[start..].find(SPLASH_END) {
        Some(length) => index[start..start + length].trim_end(),
        None => "",
    }
}

#[cfg(any(test, feature = "mobile"))]
fn attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

/// A script that saves the look for the next start. Storage can be full or
/// off; the look is only a nicety, so a failure is ignored.
pub(crate) fn remember_look_script(theme: &str, palette: &str, language: &str) -> String {
    let look = serde_json::json!({ "theme": theme, "palette": palette, "language": language });
    format!("try {{ localStorage.setItem(\"{LOOK_KEY}\", JSON.stringify({look})); }} catch {{}}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_carries_the_web_splash_block_whole() {
        let page = page("/assets/tokens.css", "/assets/app.css");
        let block = splash(WEB_INDEX);
        assert!(block.starts_with(SPLASH_START));
        assert!(block.contains(r#"id="werdy-splash""#));
        assert!(block.contains("MutationObserver"));
        assert!(block.trim_end().ends_with("</script>"));
        assert!(page.contains(block));
        assert!(!page.contains("{splash}"));
    }

    #[test]
    fn page_links_both_stylesheets_in_the_head() {
        let page = page("/assets/tokens-1.css", "/assets/app-2.css");
        let head_end = page.find("</head>").expect("head");
        let tokens = page
            .find(r#"href="/assets/tokens-1.css""#)
            .expect("tokens link");
        let app = page.find(r#"href="/assets/app-2.css""#).expect("app link");
        assert!(tokens < app && app < head_end);
    }

    #[test]
    fn page_keeps_what_dioxus_needs() {
        // Dioxus adds its own scripts before these closing tags and renders
        // into the main element.
        let page = page("a", "b");
        assert!(page.contains("</head>"));
        assert!(page.contains("</body>"));
        assert!(page.contains(r#"<div id="main"></div>"#));
        let main = page.find(r#"id="main""#).expect("main");
        let splash = page.find(r#"id="werdy-splash""#).expect("splash");
        assert!(
            main < splash,
            "the splash sits above the app, as on the web"
        );
    }

    #[test]
    fn page_reads_the_same_key_the_app_writes() {
        let page = page("a", "b");
        assert!(page.contains(&format!("localStorage.getItem(\"{LOOK_KEY}\")")));
        let script = remember_look_script("dark", "sky", "en");
        assert!(script.contains(&format!("localStorage.setItem(\"{LOOK_KEY}\"")));
        assert!(script.contains(r#""palette":"sky""#));
        assert!(script.contains(r#""theme":"dark""#));
        assert!(script.contains(r#""language":"en""#));
    }

    #[test]
    fn page_takes_any_palette_code_without_a_list() {
        let page = page("a", "b");
        assert!(page.contains(r#"/^[a-z]+$/.test(look?.palette ?? "")"#));
        for palette in ["fajr", "green", "cream", "sky", "gray"] {
            assert!(
                !page.contains(&format!("\"{palette}\"")),
                "{palette} is hard coded"
            );
        }
    }

    #[test]
    fn stylesheet_links_are_escaped() {
        assert_eq!(attribute(r#"a"b<c&d"#), "a&quot;b&lt;c&amp;d");
    }

    #[test]
    fn a_page_without_markers_has_no_splash() {
        assert_eq!(splash("<body></body>"), "");
        assert_eq!(splash("<!-- Start splash --> no end"), "");
    }
}

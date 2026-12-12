//! The start splash (#440): drawn by index.html while the bundle loads,
//! coloured only by theme tokens, and the same mark as the app icon.

const INDEX: &str = include_str!("../index.html");
const CSS: &str = include_str!("../assets/app.css");
const ICON: &str = include_str!("../assets/icon/icon.svg");

/// Every `cx`, `cy` pair of the `<circle>` elements in `svg`, in order.
fn bead_centres(svg: &str) -> Vec<(String, String)> {
    let attribute = |element: &str, name: &str| {
        element
            .split(&format!(" {name}=\""))
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or_default()
            .to_owned()
    };
    svg.split("<circle")
        .skip(1)
        .map(|element| (attribute(element, "cx"), attribute(element, "cy")))
        .collect()
}

/// The splash markup in index.html, from its outer element to its script.
fn splash_markup() -> &'static str {
    let start = INDEX
        .find(r#"<div class="werdy-splash""#)
        .unwrap_or(INDEX.len());
    let end = INDEX[start..]
        .find("<script>")
        .map_or(INDEX.len(), |end| start + end);
    &INDEX[start..end]
}

/// The splash rules in app.css, from their comment to the end of the file.
fn splash_css() -> &'static str {
    CSS.find("/* Start splash (issue 440)")
        .map_or("", |start| &CSS[start..])
}

#[test]
fn splash_draws_the_same_beads_and_check_as_the_app_icon() {
    let icon = bead_centres(ICON);
    assert_eq!(icon.len(), 10);
    assert_eq!(bead_centres(splash_markup()), icon);
    assert!(ICON.contains(r#"points="45,54 52,61 64,47""#));
    assert!(splash_markup().contains(r#"points="45,54 52,61 64,47""#));
}

#[test]
fn beads_light_up_in_order_around_the_ring() {
    for bead in 0..10 {
        assert!(
            splash_markup().contains(&format!(r#"style="--bead: {bead}""#)),
            "bead {bead} has no turn"
        );
    }
}

#[test]
fn splash_colours_come_only_from_theme_tokens() {
    let css = splash_css();
    for token in ["var(--bg)", "var(--primary)", "var(--on-primary)"] {
        assert!(css.contains(token), "splash does not use {token}");
    }
    // The markup carries no colour of its own; app.css paints it.
    for raw in ["fill=\"#", "stroke=\"#", "style=\"color", "stop-color="] {
        assert!(
            !splash_markup().contains(raw),
            "raw colour {raw} in the splash"
        );
    }
}

#[test]
fn start_script_accepts_any_palette_code() {
    // A new palette must reach the splash with no list to edit. The start
    // script takes any code of the server's shape (`^[a-z_]{1,32}$`, the
    // shape `cargo xtask palettes` checks), so a code with `_` works too.
    assert!(INDEX.contains(r#"/^[a-z_]{1,32}$/.test(settings?.palette ?? "")"#));
    assert!(!INDEX.contains(r#"["fajr", "green", "cream", "sky", "gray"].includes"#));
}

#[test]
fn splash_names_the_app_in_each_language() {
    assert!(splash_markup().contains(r#"lang="ar">وِردي<"#));
    assert!(splash_markup().contains(r#"lang="en">werdy<"#));
    assert!(INDEX.contains("dataset.startLang = settings.language"));
    assert!(splash_css().contains(r#":root[data-start-lang="en"] .werdy-splash-name:lang(en)"#));
}

#[test]
fn reduced_motion_shows_the_finished_logo_still() {
    let css = splash_css();
    let reduced = css
        .find("@media (prefers-reduced-motion: reduce)")
        .map_or("", |start| &css[start..]);
    assert!(reduced.contains("animation: none;"));
    // The fade out is not motion, so it stays.
    assert!(!reduced.contains("transition: none;"));
    assert!(reduced.contains("stroke-dashoffset: 0;"));
}

#[test]
fn splash_is_hidden_from_screen_readers() {
    assert!(splash_markup().contains(r#"aria-hidden="true""#));
}

//! Checks that styles follow the token file (ADR 0024).

const TOKENS_MD: &str = include_str!("../../../docs/design/tokens.md");
const TOKENS_CSS: &str = include_str!("../assets/tokens.css");
const APP_CSS: &str = include_str!("../assets/app.css");

/// Reads `(name, light, dark)` rows from the colour table in tokens.md.
fn colour_tokens() -> Vec<(String, String, String)> {
    TOKENS_MD
        .split("## Colour")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let name = cells.get(1)?.strip_prefix('`')?.strip_suffix('`')?;
            Some((
                name.to_owned(),
                first_hex(cells.get(2)?)?,
                first_hex(cells.get(3)?)?,
            ))
        })
        .collect()
}

fn first_hex(cell: &str) -> Option<String> {
    let start = cell.find('#')?;
    let hex: String = cell[start..]
        .chars()
        .take_while(|c| *c == '#' || c.is_ascii_hexdigit())
        .collect();
    (hex.len() == 7).then_some(hex)
}

fn luminance(hex: &str) -> Option<f64> {
    let rgb = u32::from_str_radix(hex.strip_prefix('#')?, 16).ok()?;
    let channel = |shift| {
        let value = f64::from((rgb >> shift) & 0xff_u32) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    Some(0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0))
}

fn contrast(first: &str, second: &str) -> Option<f64> {
    let a = luminance(first)?;
    let b = luminance(second)?;
    Some((a.max(b) + 0.05) / (a.min(b) + 0.05))
}

#[test]
fn text_and_background_token_pairs_pass_contrast_in_both_themes() {
    use std::collections::BTreeMap;
    use werdy_store::Palette;
    use werdy_store::palette::TOKEN_NAMES;

    let tokens: BTreeMap<_, _> = colour_tokens()
        .into_iter()
        .map(|(name, light, dark)| (name, (light, dark)))
        .collect();
    // The default palette repeats the shared light and dark values, so the
    // page looks the same before and after the app sets data-palette.
    for (token, light, dark) in Palette::default().spec().tokens() {
        assert_eq!(
            tokens.get(token),
            Some(&(light.to_owned(), dark.to_owned())),
            "default palette {token} differs from the shared colour table"
        );
    }
    let table = TOKENS_MD
        .split("## Colour palettes")
        .nth(1)
        .expect("palette table");
    let rows: Vec<Vec<&str>> = table
        .lines()
        .take_while(|line| !line.starts_with("## "))
        .filter(|line| line.starts_with('|'))
        .map(|row| row.split('|').map(str::trim).collect())
        .collect();
    for (column, &palette) in Palette::ALL.iter().enumerate() {
        let spec = palette.spec();
        let name = spec.code;
        assert_eq!(rows[0][column + 2], spec.name, "docs column for {name}");
        let mut colours = tokens.clone();
        let css =
            rule_body(TOKENS_CSS, &format!(r#"[data-palette="{name}"]"#)).expect("palette rule");
        for (token, light, dark) in spec.tokens() {
            assert!(
                has_declaration(css, &format!("--{token}"), light),
                "{name} {token}"
            );
            assert!(
                has_declaration(css, &format!("--dark-{token}"), dark),
                "{name} {token}"
            );
            let row = rows
                .iter()
                .find(|cells| cells.get(1) == Some(&format!("`{token}`").as_str()))
                .expect("docs row");
            assert_eq!(
                row[column + 2],
                format!("`{light}` / `{dark}`"),
                "docs {name} {token}"
            );
            colours.insert(token.to_owned(), (light.to_owned(), dark.to_owned()));
        }
        check_palette_contrast(name, &colours);
        let swatch_rule = rule_body(
            TOKENS_CSS,
            &format!(r#".palette-choice[data-sample="{name}"]"#),
        )
        .expect("palette swatch rule");
        for (index, colour) in spec.swatch.iter().enumerate() {
            let token = format!("--swatch-{}", index + 1);
            assert!(
                swatch_rule.contains(&format!(" {token}: {colour};")),
                "{token} for {name}"
            );
        }
    }
    for token in TOKEN_NAMES {
        let property = format!("--{token}");
        let value = format!("var(--dark-{token})");
        assert!(
            rule_body(TOKENS_CSS, r#"[data-theme="dark"][data-palette]"#)
                .is_some_and(|body| has_declaration(body, &property, &value)),
            "dark theme misses {property}"
        );
        assert!(
            media_rule_has(
                TOKENS_CSS,
                "(prefers-color-scheme: dark)",
                r#"[data-theme="system"][data-palette]"#,
                (&property, &value)
            ),
            "system theme misses {property}"
        );
    }
}

fn check_palette_contrast(
    palette: &str,
    tokens: &std::collections::BTreeMap<String, (String, String)>,
) {
    let surfaces = ["bg", "surface", "surface-muted", "track", "primary-soft"];
    let mut pairs = Vec::new();
    for foreground in ["text", "text-muted", "primary"] {
        for background in surfaces {
            pairs.push((foreground, background));
        }
    }
    pairs.extend([
        ("on-primary", "primary"),
        ("on-mark-done", "mark-done"),
        ("on-mark-partial", "mark-partial"),
        ("on-mark-missed", "mark-missed"),
        ("danger", "bg"),
        ("danger", "surface"),
    ]);
    for (foreground, background) in pairs {
        let text = tokens.get(foreground).expect("text token exists");
        let ground = tokens.get(background).expect("background token exists");
        for (theme, first, second) in [("light", &text.0, &ground.0), ("dark", &text.1, &ground.1)]
        {
            let ratio = contrast(first, second).expect("valid hex colours");
            assert!(
                ratio >= 4.5,
                "{palette} {theme} {foreground} on {background}: {ratio:.2}"
            );
        }
    }
    // The amber ink reads as any text on a card. On the other grounds it is
    // only for large bold percentages, where WCAG asks 3 to 1.
    let ink = tokens.get("mark-partial-text").expect("amber ink exists");
    for background in surfaces {
        let ground = tokens.get(background).expect("background token exists");
        for (theme, first, second) in [("light", &ink.0, &ground.0), ("dark", &ink.1, &ground.1)] {
            let ratio = contrast(first, second).expect("valid hex colours");
            let least = if background == "surface" { 4.5 } else { 3.0 };
            assert!(
                ratio >= least,
                "{palette} {theme} mark-partial-text on {background}: {ratio:.2}"
            );
        }
    }
}

/// Returns raw colours written as hex, rgb or hsl.
fn raw_colours(css: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (index, _) in css.match_indices('#') {
        let digits = css[index + 1..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .count();
        if matches!(digits, 3 | 4 | 6 | 8) {
            found.push(css[index..index + 1 + digits].to_owned());
        }
    }
    for function in ["rgb(", "rgba(", "hsl(", "hsla("] {
        if css.contains(function) {
            found.push(function.to_owned());
        }
    }
    found
}

#[test]
fn every_colour_token_has_its_light_and_dark_value_in_css() {
    let tokens = colour_tokens();
    assert_eq!(tokens.len(), 23, "colour table rows in tokens.md");
    for (name, light, dark) in tokens {
        let property = format!("--{name}");
        assert!(has_declaration(
            rule_body(TOKENS_CSS, r#"[data-theme="light"]"#).expect("light rule"),
            &property,
            &light
        ));
        if light != dark {
            assert!(has_declaration(
                rule_body(TOKENS_CSS, r#"[data-theme="dark"]"#).expect("dark rule"),
                &property,
                &dark
            ));
            assert!(media_rule_has(
                TOKENS_CSS,
                "(prefers-color-scheme: dark)",
                r#"[data-theme="system"]"#,
                (&property, &dark)
            ));
        }
    }
}

#[test]
fn app_css_uses_no_raw_colours() {
    assert_eq!(raw_colours(APP_CSS), Vec::<String>::new());
}

#[test]
fn the_raw_colour_check_finds_hex_and_functions() {
    assert_eq!(
        raw_colours("a { color: #fff; b: rgb(0 0 0); c: #21 }"),
        ["#fff", "rgb("]
    );
}

fn rule_body<'a>(css: &'a str, selector: &str) -> Option<&'a str> {
    css.match_indices('{').find_map(|(open, _)| {
        let start = css[..open].rfind(['{', '}']).map_or(0, |index| index + 1);
        let head = css[start..open].rsplit("*/").next()?.trim();
        let matches = head.split(',').any(|part| part.trim() == selector);
        matches.then(|| css[open + 1..].split('}').next()).flatten()
    })
}

fn has_declaration(body: &str, property: &str, value: &str) -> bool {
    body.lines()
        .any(|line| line.trim() == format!("{property}: {value};"))
}

fn media_block<'a>(css: &'a str, query: &str) -> Option<&'a str> {
    let marker = format!("@media {query} {{");
    let start = css.find(&marker)? + marker.len();
    let mut depth = 1;
    for (index, ch) in css[start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some(&css[start..start + index]);
        }
    }
    None
}

fn media_rule_has(css: &str, query: &str, selector: &str, declaration: (&str, &str)) -> bool {
    let marker = format!("@media {query} {{");
    css.match_indices(&marker).any(|(start, _)| {
        media_block(&css[start..], query)
            .and_then(|block| rule_body(block, selector))
            .is_some_and(|body| has_declaration(body, declaration.0, declaration.1))
    })
}

fn touch_sized(css: &str, selector: &str) -> bool {
    let Some(body) = rule_body(css, selector) else {
        return false;
    };
    has_declaration(body, "height", "var(--touch-min)")
        || has_declaration(body, "min-height", "var(--touch-min)")
}

/// Sheet controls (#73) use the smaller sheet tap area, at least 44px.
fn mark_touch_sized(css: &str, selector: &str) -> bool {
    rule_body(css, selector).is_some_and(|body| {
        has_declaration(body, "min-height", "var(--mark-touch)")
            && has_declaration(body, "min-width", "var(--mark-touch)")
    })
}

/// `anywhere` lets a column shrink below its longest word, so a weekday split
/// in two on a 320px phone. The tools move to their own row instead.
#[test]
fn the_date_heading_wraps_the_tools_before_it_splits_a_word() {
    let dates = rule_body(APP_CSS, ".day-dates").expect("date column");
    assert!(has_declaration(dates, "overflow-wrap", "break-word"));
    assert!(!has_declaration(dates, "min-inline-size", "0"));
    let nav = rule_body(APP_CSS, ".day-nav").expect("date and arrows");
    assert!(has_declaration(nav, "flex", "1 1 0"));
    assert!(!has_declaration(nav, "min-inline-size", "0"));
    let row = rule_body(APP_CSS, ".day-header-row").expect("header row");
    assert!(has_declaration(row, "flex-wrap", "wrap"));
}

#[test]
fn the_wide_slot_strip_wraps_instead_of_cutting_a_chip() {
    for (property, value) in [
        ("flex-wrap", "wrap"),
        ("-webkit-mask-image", "none"),
        ("mask-image", "none"),
    ] {
        assert!(
            media_rule_has(
                APP_CSS,
                "(min-width: 840px)",
                ".slot-strip",
                (property, value)
            ),
            "{property}"
        );
    }
}

/// Seven 44px days need the card's own padding and no gaps on a 375px phone.
#[test]
fn week_strip_days_use_the_full_card_width() {
    let body = rule_body(APP_CSS, ".week-ribbon-mobile").expect("week strip");
    assert!(has_declaration(body, "gap", "0"));
    assert!(has_declaration(
        body,
        "margin-inline",
        "calc(-1 * var(--gap-s))"
    ));
}

/// The global rule fades every disabled button to 0.4. A deed added by
/// Support cannot be edited, but it must still be readable.
#[test]
fn a_locked_deed_row_is_not_faded() {
    assert!(
        rule_body(APP_CSS, ".deeds-row-main:disabled")
            .is_some_and(|body| has_declaration(body, "opacity", "1"))
    );
}

/// On the narrowest phones the floating button covered the summary cards.
#[test]
fn the_cohort_button_stops_floating_on_the_narrowest_phones() {
    assert!(media_rule_has(
        APP_CSS,
        "(max-width: 359px)",
        ".cohort-fab",
        ("position", "static")
    ));
}

/// The mark's amber is too light to read as text on a light page. The marks
/// keep it; a percentage written in amber uses the darker ink.
#[test]
fn amber_percentages_use_the_text_ink() {
    for selector in [
        r#".report-lead-score[data-band="mid"]"#,
        r#".report-score[data-band="mid"]"#,
        r#".cohort-summary strong[data-tone="mid"]"#,
    ] {
        assert!(
            rule_body(APP_CSS, selector).is_some_and(|body| has_declaration(
                body,
                "color",
                "var(--mark-partial-text)"
            )),
            "{selector}"
        );
    }
}

/// The five periods share one row from 320px up. English took two rows up
/// to 374px, so the spacing gives way there and the words keep their size.
#[test]
fn the_report_periods_share_one_row_on_small_phones() {
    for (selector, declaration) in [
        (".period-chips", ("gap", "0")),
        (".period-chips", ("padding-inline", "0")),
        (".period-chip", ("padding-inline", "var(--gap-xs)")),
        // A short word such as "Year" still gets a full target.
        (".period-chip", ("min-inline-size", "var(--touch-min)")),
    ] {
        assert!(
            media_rule_has(APP_CSS, "(max-width: 374px)", selector, declaration),
            "{selector}"
        );
    }
    let small = media_block(APP_CSS, "(max-width: 374px)").expect("small phones");
    assert!(!small.contains("font-size"));
}

/// The dates carry meaning, so they keep a reading size on a phone and may
/// take two lines. The narrower gap gives them the room there is.
#[test]
fn the_report_date_range_keeps_a_reading_size_on_a_phone() {
    for (selector, declaration) in [
        (".period-nav", ("gap", "var(--gap-xs)")),
        (".period-dates", ("font-size", "var(--size-label)")),
    ] {
        assert!(
            media_rule_has(APP_CSS, "(max-width: 599px)", selector, declaration),
            "{selector}"
        );
    }
}

/// Equal columns made "Yesterday" run into "3 days" on a 320px phone. A tab
/// keeps at least its own words, and a row that is full wraps.
#[test]
fn switch_tabs_wrap_instead_of_running_into_each_other() {
    let bar = rule_body(APP_CSS, ".cohort-switch").expect("switch");
    assert!(has_declaration(bar, "display", "flex"));
    assert!(has_declaration(bar, "flex-wrap", "wrap"));
    let tab = rule_body(APP_CSS, ".cohort-switch button").expect("switch tab");
    assert!(has_declaration(tab, "flex", "1 1 0"));
    assert!(has_declaration(tab, "max-inline-size", "100%"));
    assert!(has_declaration(tab, "overflow-wrap", "break-word"));
    assert!(!has_declaration(tab, "min-inline-size", "0"));
    let period = rule_body(APP_CSS, ".cohort-periods button").expect("period tab");
    assert!(has_declaration(period, "white-space", "nowrap"));
    assert!(include_str!("ui/cohort.rs").contains(r#"class: "cohort-switch cohort-periods""#));
}

/// A fieldset draws its legend across the card's top edge unless it floats.
#[test]
fn a_heading_in_an_editor_card_sits_inside_it() {
    let legend = rule_body(APP_CSS, ".editor-card legend").expect("card heading");
    assert!(has_declaration(legend, "float", "inline-start"));
    assert!(has_declaration(legend, "inline-size", "100%"));
}

/// Lists of settings and people are hard to read across a whole desktop.
#[test]
fn settings_and_support_stay_narrow_on_a_wide_screen() {
    let screen = rule_body(APP_CSS, ".settings-screen").expect("settings screen");
    assert!(has_declaration(screen, "max-width", "var(--settings-max)"));
    assert!(has_declaration(screen, "width", "100%"));
}

/// "System" is two words in Arabic and broke in two inside an equal third.
/// The theme choices start from their own words, then share what is left.
#[test]
fn a_theme_choice_starts_from_the_width_of_its_words() {
    let choice = rule_body(APP_CSS, ".theme-options .settings-choice").expect("theme choice");
    assert!(has_declaration(choice, "flex-basis", "auto"));
    assert!(include_str!("ui/settings.rs").contains(r#"class: "settings-options theme-options""#));
}

#[test]
fn locked_reminder_controls_look_unavailable() {
    for control in ["select", ".reminder-switch span"] {
        let selector = format!(".reminder-rows:disabled {control}");
        assert!(
            rule_body(APP_CSS, &selector)
                .is_some_and(|body| has_declaration(body, "opacity", "0.4")),
            "{selector}"
        );
    }
}

#[test]
fn responsive_rules_cover_phone_tablet_and_wide_web() {
    let tablet = media_block(APP_CSS, "(min-width: 600px)").expect("tablet rules");
    let expanded = media_block(APP_CSS, "(min-width: 840px)").expect("expanded rules");
    let wide = media_block(APP_CSS, "(min-width: 1280px)").expect("wide rules");
    assert!(
        rule_body(APP_CSS, ".panes").is_some_and(|body| has_declaration(
            body,
            "grid-template-columns",
            "minmax(0, 1fr)"
        ))
    );
    assert!(rule_body(tablet, ".note-dialog").is_some());
    assert!(
        rule_body(expanded, ".rail").is_some_and(|body| has_declaration(body, "display", "flex")
            && has_declaration(body, "position", "sticky"))
    );
    assert!(
        rule_body(expanded, ".panes").is_some_and(|body| has_declaration(
            body,
            "grid-template-columns",
            "minmax(0, 3fr) minmax(0, 2fr)"
        ))
    );
    assert!(media_rule_has(
        APP_CSS,
        "(min-width: 840px)",
        ".week-card",
        ("display", "block")
    ));
    assert!(
        rule_body(wide, ".panes").is_some_and(|body| has_declaration(
            body,
            "max-width",
            "var(--content-max)"
        ))
    );
    for selector in [
        ".werdy-root",
        ".panes",
        ".report-panes",
        ".page-content",
        ".onboarding-content",
    ] {
        for block in APP_CSS.split(&format!("{selector} {{")).skip(1) {
            let declarations = block.split('}').next().unwrap_or_default();
            assert!(
                !declarations.lines().any(|line| {
                    let rule = line.trim();
                    rule.starts_with("width:") && rule.ends_with("px;")
                }),
                "{selector} must stay fluid"
            );
        }
    }
}

#[test]
fn interactive_controls_keep_touch_size_and_visible_focus() {
    assert!(TOKENS_CSS.contains("--touch-min: 48px;"));
    assert!(APP_CSS.contains("button:focus-visible"));
    assert!(APP_CSS.contains("input:focus-visible"));
    assert!(APP_CSS.contains("select:focus-visible"));
    assert!(APP_CSS.contains("textarea:focus-visible"));
    assert!(APP_CSS.contains("a:focus-visible"));
    for selector in [".step-button", ".rail-item", ".bottom-item", ".period-chip"] {
        assert!(
            touch_sized(APP_CSS, selector),
            "{selector} must use the touch token"
        );
    }
}

#[test]
fn sheet_controls_keep_a_44px_tap_area_around_a_smaller_face() {
    assert!(TOKENS_CSS.contains("--mark-touch: max(44px, min(2.75rem, 25vw));"));
    assert!(TOKENS_CSS.contains("--mark-face: 2rem;"));
    for selector in [".mark-button", ".slot-chip"] {
        assert!(
            mark_touch_sized(APP_CSS, selector),
            "{selector} must use the sheet touch token"
        );
    }
    for selector in [".slot-toggle", ".deed-row", ".count-input"] {
        let body = rule_body(APP_CSS, selector).expect("rule");
        assert!(
            has_declaration(body, "min-height", "var(--mark-touch)"),
            "{selector} must be at least the sheet touch height"
        );
    }
    // Tap areas sit side by side. A margin or an inset hit area (the prototype's
    // ::before trick) would let neighbouring tap areas overlap.
    let button = rule_body(APP_CSS, ".mark-button").expect("rule");
    assert!(!button.contains("margin"));
    assert!(!APP_CSS.contains(".mark-button::before"));
    let face = rule_body(APP_CSS, ".mark-face").expect("rule");
    assert!(has_declaration(face, "block-size", "var(--mark-face)"));
    let count_face = rule_body(APP_CSS, ".count-face").expect("rule");
    assert!(has_declaration(count_face, "block-size", "auto"));
    assert!(has_declaration(
        count_face,
        "min-block-size",
        "var(--mark-face)"
    ));
}

#[test]
fn adhkar_controls_are_touch_sized_and_its_sizes_match_the_design() {
    for selector in [
        ".adhkar-tool",
        ".adhkar-part",
        ".adhkar-line",
        ".adhkar-card-line",
        ".adhkar-card-extra",
        ".adhkar-skip",
    ] {
        assert!(
            touch_sized(APP_CSS, selector),
            "{selector} must use the touch token"
        );
    }
    let circle = rule_body(APP_CSS, ".adhkar-circle").expect("circle rule");
    assert!(has_declaration(circle, "block-size", "var(--circle-size)"));
    // The five text sizes and the line height of the spec (#528).
    for (token, value) in [
        ("dhikr-size-1", "1.125rem"),
        ("dhikr-size-2", "1.3125rem"),
        ("dhikr-size-3", "1.5rem"),
        ("dhikr-size-4", "1.75rem"),
        ("dhikr-size-5", "2.0625rem"),
        ("dhikr-line", "2.15"),
        ("circle-size", "3.5rem"),
        ("bead-size", "0.875rem"),
        ("ring-size", "min(58vw, 15rem, 30dvh)"),
    ] {
        assert!(
            TOKENS_CSS.contains(&format!("--{token}: {value};")),
            "tokens.css: {token}"
        );
        assert!(
            TOKENS_MD.contains(&format!("| `{token}` | `{value}`")),
            "tokens.md: {token}"
        );
    }
}

#[test]
fn dhikr_words_use_the_naskh_face_and_arabic_gets_a_taller_line() {
    // Decision 0081: Amiri for the words of a dhikr, Plex for everything else.
    for (token, value) in [
        ("font-naskh", r#""Amiri", "IBM Plex Sans Arabic", serif"#),
        ("line-height-body", "1.5"),
        ("line-height-body-ar", "1.7"),
    ] {
        assert!(
            TOKENS_CSS.contains(&format!("--{token}: {value};")),
            "tokens.css: {token}"
        );
        assert!(
            TOKENS_MD.contains(&format!("| `{token}` | {value}")),
            "tokens.md: {token}"
        );
    }
    for selector in [".adhkar-dhikr", ".adhkar-text"] {
        let body = rule_body(APP_CSS, selector).expect(selector);
        assert!(
            has_declaration(body, "font-family", "var(--font-naskh)"),
            "{selector} must use the Naskh face"
        );
    }
    let heading = rule_body(APP_CSS, r#".werdy-root[lang="ar"] .adhkar-heading h1"#)
        .expect("Arabic adhkar heading rule");
    assert!(has_declaration(heading, "font-family", "var(--font-naskh)"));
    assert!(has_declaration(heading, "font-size", "var(--size-screen)"));
    // Amiri looks smaller than Plex, so the list line is 0.85 of the counter.
    let list = rule_body(APP_CSS, ".adhkar-text").expect("list text rule");
    assert!(has_declaration(
        list,
        "font-size",
        "calc(var(--dhikr-size) * 0.85)"
    ));
    assert!(
        TOKENS_CSS.contains("unicode-range: U+20, U+A0, U+600-6FF,"),
        "the Amiri faces must cover the Arabic block"
    );
    let root = rule_body(APP_CSS, ".werdy-root").expect("root rule");
    assert!(has_declaration(
        root,
        "line-height",
        "var(--line-height-body)"
    ));
    let arabic = rule_body(APP_CSS, r#".werdy-root[lang="ar"]"#).expect("Arabic root rule");
    assert!(has_declaration(
        arabic,
        "--line-height-body",
        "var(--line-height-body-ar)"
    ));
}

#[test]
fn bottom_nav_stays_above_the_sticky_slot_strip_and_headings() {
    let layer = |selector| {
        rule_body(APP_CSS, selector)
            .and_then(|body| {
                body.lines()
                    .find_map(|line| line.trim().strip_prefix("z-index:"))
                    .and_then(|value| value.trim().trim_end_matches(';').parse::<i32>().ok())
            })
            .expect("z-index")
    };
    assert!(layer(".bottom-nav") > layer(".sheet-top"));
    assert!(layer(".sheet-top") > layer(".slot-heading"));
}

/// Today reads a step larger than the rest of the app (decision 0082), and
/// the bottom bar outside the page keeps its sizes.
#[test]
fn today_reads_a_step_larger() {
    let page = rule_body(APP_CSS, ".panes").expect("Today page");
    for (token, value) in [
        ("--size-caption-small", "0.8125rem"),
        ("--size-caption", "0.9375rem"),
        ("--size-label", "1rem"),
    ] {
        assert!(has_declaration(page, token, value), "{token}");
    }
    assert!(TOKENS_MD.contains("Today reads a step larger"));
}

/// The word for today in the week card stays whole at Today's larger size.
#[test]
fn the_week_card_keeps_the_word_today_on_one_line() {
    let days = rule_body(APP_CSS, ".week-card .report-days").expect("week card days");
    assert!(has_declaration(
        days,
        "grid-template-columns",
        "repeat(7, minmax(0, 1fr)) auto"
    ));
    let today = rule_body(APP_CSS, ".week-card .report-today-compact").expect("today");
    assert!(has_declaration(today, "white-space", "nowrap"));
}

/// Reports reads a step larger too, its long lists fold, and a tight grid
/// takes a tap anywhere in a day's column (decision 0083).
#[test]
fn reports_read_larger_and_fold_their_long_lists() {
    let reports = rule_body(APP_CSS, ".reports").expect("Reports");
    for (token, value) in [
        ("--size-caption-small", "0.8125rem"),
        ("--size-caption", "0.9375rem"),
        ("--size-label", "1rem"),
    ] {
        assert!(has_declaration(reports, token, value), "{token}");
    }
    let fold = rule_body(APP_CSS, ".report-fold").expect("fold button");
    assert!(has_declaration(fold, "min-height", "var(--touch-min)"));
    // `display: flex` would otherwise show a hidden list.
    let hidden = rule_body(APP_CSS, ".report-fold-list[hidden]").expect("folded list");
    assert!(has_declaration(hidden, "display", "none"));
    let target = rule_body(
        APP_CSS,
        r#".report-prayer-grid[data-density="dense"] .report-dot-button::after"#,
    )
    .expect("tap area");
    assert!(has_declaration(
        target,
        "inset-block",
        "calc(-1 * var(--gap-s))"
    ));
    let close = rule_body(
        APP_CSS,
        r#".report-day-strip[data-steps="true"] .report-day-strip-close"#,
    )
    .expect("close");
    assert!(has_declaration(close, "position", "absolute"));
    let chips = rule_body(APP_CSS, ".period-chips").expect("period tabs");
    assert!(has_declaration(chips, "--size-label", "0.9375rem"));
}

/// The open count and the chips stay at the top as one bar, and a row brought
/// up from the count clears that bar and its section heading (0082).
#[test]
fn the_open_count_and_the_chips_stick_together() {
    let top = rule_body(APP_CSS, ".sheet-top").expect("top bar");
    assert!(has_declaration(top, "position", "sticky"));
    let strip = rule_body(APP_CSS, ".slot-strip").expect("strip");
    assert!(!has_declaration(strip, "position", "sticky"));
    assert!(mark_touch_sized(APP_CSS, ".open-count"));
    let row = rule_body(APP_CSS, ".deed-row").expect("row");
    assert!(has_declaration(
        row,
        "scroll-margin-block-start",
        "calc(var(--strip-block) + var(--mark-touch))"
    ));
}

#[test]
fn the_adhkar_card_keeps_each_list_to_one_row() {
    let list = rule_body(APP_CSS, ".adhkar-card-list").expect("list row");
    assert!(has_declaration(list, "display", "flex"));
    let hundreds = rule_body(APP_CSS, ".adhkar-card-extra").expect("hundreds");
    assert!(has_declaration(hundreds, "flex-direction", "column"));
    assert!(has_declaration(hundreds, "max-inline-size", "40%"));
}

/// Marking is the most repeated tap in the app, so a button changes at once,
/// with no press or tick animation (decision 0084).
#[test]
fn a_mark_changes_at_once_when_tapped() {
    let buttons = [
        ".mark-button",
        ".mark-face",
        ".slot-done-rest",
        ".open-count",
    ];
    for line in APP_CSS.lines().filter(|line| line.contains(":active")) {
        assert!(
            !buttons.iter().any(|button| line.contains(button)),
            "{line}"
        );
    }
    // Every rule for these buttons, a shared one included.
    for (open, _) in APP_CSS.match_indices('{') {
        let start = APP_CSS[..open].rfind(['{', '}']).map_or(0, |at| at + 1);
        let head = APP_CSS[start..open].rsplit("*/").next().unwrap_or_default();
        if !head
            .split(',')
            .any(|selector| buttons.contains(&selector.trim()))
        {
            continue;
        }
        let body = APP_CSS[open + 1..].split('}').next().unwrap_or_default();
        // The browser's own highlight answers the finger at once, so it stays.
        for property in ["transition:", "animation:", "transform:", "tap-highlight"] {
            assert!(!body.contains(property), "{head} {property}");
        }
    }
    let marks = include_str!("ui/marks.rs");
    assert!(!marks.contains("tick"), "a mark's face stays still");
}

/// The finished section still closes gently, and the found row's flash stops
/// for people who ask for less motion (decision 0082).
#[test]
fn a_finished_section_closes_gently() {
    let still = APP_CSS
        .match_indices("@media (prefers-reduced-motion: reduce) {")
        .filter_map(|(at, _)| media_block(&APP_CSS[at..], "(prefers-reduced-motion: reduce)"))
        .any(|block| block.contains(".deed-row-found"));
    assert!(still, "the flash needs a reduced motion rule");
    let closing =
        rule_body(APP_CSS, r#".slot[data-folding="true"] > .slot-rows"#).expect("closing rows");
    assert!(has_declaration(
        closing,
        "height",
        "var(--fold-height, auto)"
    ));
}

#[test]
fn type_sizes_follow_the_phone_text_size() {
    for token in [
        "--size-micro",
        "--size-caption-small",
        "--size-caption",
        "--size-body",
        "--size-label",
        "--size-title",
        "--size-screen",
        "--size-headline",
    ] {
        let line = TOKENS_CSS
            .lines()
            .find(|line| line.trim_start().starts_with(&format!("{token}:")))
            .expect("token");
        assert!(line.trim_end().ends_with("rem;"), "{token} must be in rem");
    }
}

/// The markup side of the switch is checked by rendering it, in
/// `ui::reminders` tests.
#[test]
fn slot_reminder_switch_keeps_visible_states() {
    assert!(touch_sized(APP_CSS, ".reminder-switch"));
    for (selector, property, value) in [
        (
            ".reminder-switch span::before",
            "background",
            "var(--track)",
        ),
        (
            ".reminder-switch input:checked + span::before",
            "background",
            "var(--primary)",
        ),
        (
            ".reminder-switch span::after",
            "background",
            "var(--text-muted)",
        ),
        (
            ".reminder-switch input:checked + span::after",
            "background",
            "var(--on-primary)",
        ),
        (
            ".reminder-switch input:focus-visible + span::before",
            "outline",
            "var(--stroke-strong) solid var(--primary)",
        ),
    ] {
        assert!(
            rule_body(APP_CSS, selector).is_some_and(|body| has_declaration(body, property, value)),
            "missing switch state: {selector}"
        );
    }
}

#[test]
fn reminder_switch_thumb_moves_from_inline_start_in_both_directions() {
    for (selector, position) in [
        (".reminder-switch span::after", "var(--gap-xs)"),
        (
            ".reminder-switch input:checked + span::after",
            "calc(var(--touch-min) - var(--gap-l) - var(--gap-xs))",
        ),
    ] {
        let body = rule_body(APP_CSS, selector).expect("switch thumb rule");
        assert!(has_declaration(body, "inset-inline-start", position));
        assert!(!body.contains("left:"));
        assert!(!body.contains("right:"));
    }
}

/// `index.html` starts as `<html dir="rtl">` and the app root sets the real
/// direction, so an ancestor `[dir="rtl"]` selector matches in English too.
/// Direction flips use `:dir(rtl)`, which reads the nearest `dir`.
#[test]
fn direction_flips_follow_the_app_language_not_the_html_tag() {
    assert!(!APP_CSS.contains("[dir=\"rtl\"]"));
    assert!(!APP_CSS.contains("[dir=rtl]"));
    for selector in [
        ".chevron:dir(rtl)",
        ".slot[data-open=\"false\"] .fold-chevron:dir(rtl)",
    ] {
        assert!(rule_body(APP_CSS, selector).is_some(), "missing {selector}");
    }
}

#[test]
fn compact_week_keeps_note_signs_and_short_today_label() {
    assert!(!APP_CSS.contains(".week-card .report-day-cell small {"));
    for selector in [
        ".week-card .report-score-detail",
        ".week-card .report-today-label",
    ] {
        assert!(
            rule_body(APP_CSS, selector)
                .is_some_and(|body| has_declaration(body, "display", "none"))
        );
    }
    assert!(
        rule_body(APP_CSS, ".week-card .report-today-compact")
            .is_some_and(|body| has_declaration(body, "display", "inline"))
    );
    // The rendered week shows the short today label: see `ui::reports` tests.
}

#[test]
fn account_profile_keeps_one_column_on_wide_screens() {
    let profile = rule_body(APP_CSS, ".settings-card.account-profile").unwrap_or_default();
    assert!(has_declaration(
        profile,
        "grid-template-columns",
        "minmax(0, 1fr)"
    ));
}

/// The CSS without comments.
fn without_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start + 2..]
            .split_once("*/")
            .map_or("", |(_, after)| after);
    }
    out.push_str(rest);
    out
}

/// The selector of every rule outside any at rule, in source order, with
/// spaces made single.
fn top_level_selectors(css: &str) -> Vec<String> {
    let css = without_comments(css);
    let mut selectors = Vec::new();
    let mut depth = 0_usize;
    let mut start = 0;
    for (index, ch) in css.char_indices() {
        match ch {
            '{' => {
                if depth == 0 {
                    let head = css[start..index].trim();
                    if !head.starts_with('@') {
                        selectors.push(head.split_whitespace().collect::<Vec<_>>().join(" "));
                    }
                }
                depth += 1;
            }
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    start = index + 1;
                }
            }
            ';' if depth == 0 => start = index + 1,
            _ => {}
        }
    }
    selectors
}

#[test]
fn no_top_level_selector_has_two_rules() {
    // #442: one rule per selector, so a later block cannot quietly undo an
    // earlier one. Shared groups like ".a, .b" may still sit next to a
    // rule of their own for one member.
    let mut seen = std::collections::BTreeSet::new();
    let repeated: Vec<_> = top_level_selectors(APP_CSS)
        .into_iter()
        .filter(|selector| !seen.insert(selector.clone()))
        .collect();
    assert!(repeated.is_empty(), "declared twice: {repeated:?}");
}

#[test]
fn the_selector_list_finds_repeats_and_skips_at_rules() {
    let css =
        "/* a { */ .a { x: 1; }\n@media (x) { .a { y: 2; } }\n.b,\n.c { z: 3; }\n.a { y: 4; }";
    assert_eq!(top_level_selectors(css), [".a", ".b, .c", ".a"]);
}

/// Every source file of the app that can put a class on an element.
fn app_source() -> String {
    fn walk(dir: &std::path::Path, out: &mut String) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "rs" || extension == "js")
            {
                out.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
                out.push('\n');
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut source = include_str!("../index.html").to_owned();
    walk(&root.join("src"), &mut source);
    source
}

#[test]
fn every_class_in_app_css_is_named_by_the_app() {
    // A class no Rust, JS or HTML file names is a dead rule (#442). Class
    // names built with format! still have their parts in the source as
    // words, so this also accepts any whole word of the source.
    let source = app_source();
    let words: std::collections::BTreeSet<&str> = source
        .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'))
        .collect();
    let mut dead = std::collections::BTreeSet::new();
    for selector in top_level_selectors(APP_CSS) {
        for (index, _) in selector.match_indices('.') {
            let class: String = selector[index + 1..]
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_')
                .collect();
            if class.starts_with(|ch: char| ch.is_ascii_alphabetic()) && !words.contains(&*class) {
                dead.insert(class);
            }
        }
    }
    assert!(dead.is_empty(), "no app file names: {dead:?}");
}

#[test]
fn every_size_token_is_used_and_small_text_uses_one() {
    for line in TOKENS_CSS.lines() {
        let Some(token) = line.trim_start().strip_prefix("--size-") else {
            continue;
        };
        let name = token.split(':').next().unwrap_or_default();
        assert!(
            APP_CSS.contains(&format!("var(--size-{name})")),
            "--size-{name} is not used"
        );
    }
    for raw in ["font-size: 0.6875rem", "font-size: 0.625rem"] {
        assert!(!APP_CSS.contains(raw), "{raw} should use its size token");
    }
}

/// The glass chrome block (#383), from its start comment to its end comment.
fn glass_block() -> &'static str {
    let start = APP_CSS
        .find("/* Glass chrome (issue 383): start.")
        .expect("glass start");
    let end = APP_CSS.find("/* Glass chrome: end. */").expect("glass end");
    &APP_CSS[start..end]
}

#[test]
fn glass_chrome_is_only_drawn_where_supported_and_can_be_turned_off() {
    let block = glass_block();
    let supports = block.find("@supports").expect("an @supports guard");
    assert!(block[supports..].contains("-webkit-backdrop-filter: blur(1px)"));
    // Every glass rule sits under the guard and skips the solid choice.
    for line in block.lines().filter(|line| line.trim_end().ends_with('{')) {
        let line = line.trim();
        if line.starts_with("@supports")
            || line.starts_with("and ")
            || line.starts_with(".glass-setting")
        {
            continue;
        }
        assert!(
            line.starts_with(r#".werdy-root:not([data-surface="solid"])"#),
            "glass rule outside the switch: {line}"
        );
    }
    // The switch hides where glass can not draw.
    assert!(block.contains("@supports not ("));
    assert!(block.contains(".glass-setting { display: none; }"));
    // iOS Safari needs the prefixed property next to every blur.
    assert_eq!(
        block
            .matches("  backdrop-filter: var(--glass-filter)")
            .count(),
        block
            .matches("-webkit-backdrop-filter: var(--glass-filter)")
            .count()
    );
}

#[test]
fn glass_keeps_most_of_the_surface_colour_for_contrast() {
    let block = glass_block();
    assert!(block.contains("--glass-opacity: 90%;"));
    // Lists and cards stay solid: glass is for the chrome only.
    for selector in [
        ".slot ",
        ".slot-strip",
        ".deed-row",
        ".settings-card",
        ".report-surface",
    ] {
        assert!(!block.contains(selector), "{selector} must stay solid");
    }
}

#[test]
fn the_tracker_prints_dark_ink_on_white_in_both_themes() {
    let start = APP_CSS
        .find("/* Printable tracker (issue 172): start.")
        .expect("tracker start");
    let end = APP_CSS
        .find("/* Printable tracker: end. */")
        .expect("tracker end");
    let block = &APP_CSS[start..end];
    let print = &block[block.find("@media print").expect("print rules")..];
    assert!(print.contains("color-scheme: light;"));
    assert!(print.contains("color: CanvasText;"));
    assert!(print.contains("background: Canvas;"));
    // Only the tracker's own page turns sideways.
    assert!(print.contains("@page tracker {"));
    assert!(!print.contains("@page {"));
    // Shaded squares keep their shade in Safari too.
    assert!(print.contains("-webkit-print-color-adjust: exact;"));
}

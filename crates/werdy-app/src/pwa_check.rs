//! Checks the install manifest and local font assets against shipped files.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::Value;

#[test]
fn manifest_icons_exist_with_declared_png_sizes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("public");
    let manifest: Value = serde_json::from_str(include_str!("../public/manifest.webmanifest"))
        .expect("manifest must parse as JSON");
    let icons = manifest["icons"]
        .as_array()
        .expect("icons must be an array");
    assert_eq!(icons.len(), 3);

    for icon in icons {
        let source = icon["src"].as_str().expect("icon source must be text");
        let size = icon["sizes"].as_str().expect("icon size must be text");
        let expected = match size {
            "192x192" => 192_u32,
            "512x512" => 512_u32,
            _ => panic!("unexpected icon size: {size}"),
        };
        assert!(source.starts_with("icons/") && !source.contains(".."));
        assert_eq!(icon["type"], "image/png");
        let bytes = fs::read(root.join(source)).expect("manifest icon must exist");
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "icon must be PNG");
        assert_eq!(
            u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
            expected
        );
        assert_eq!(
            u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
            expected
        );
    }
    assert_eq!(manifest["icons"][2]["purpose"], "maskable");
}

#[test]
fn bundled_fonts_match_font_face_declarations_and_woff2_header() {
    let assets_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tokens_css = include_str!("../assets/tokens.css");
    let blocks: Vec<&str> = tokens_css
        .split("@font-face")
        .skip(1)
        .map(|rest| {
            let body = rest
                .split_once('{')
                .expect("font face rule must open with a brace")
                .1;
            body.split_once('}')
                .expect("font face rule must close with a brace")
                .0
        })
        .collect();
    assert_eq!(blocks.len(), 4, "expected 4 bundled weights");

    let mut weights = BTreeSet::new();
    let mut urls = Vec::new();
    for block in blocks {
        assert!(
            block.contains(r#"font-family: "IBM Plex Sans Arabic";"#),
            "font face must declare IBM Plex Sans Arabic"
        );
        assert!(
            block.contains("font-display: swap;"),
            "font face must set font display swap"
        );
        let weight = block
            .lines()
            .find_map(|line| {
                line.trim()
                    .strip_prefix("font-weight:")
                    .map(|value| value.trim().trim_end_matches(';'))
            })
            .expect("font face must declare a weight");
        weights.insert(weight);

        let mut rest = block;
        while let Some((_, after_url)) = rest.split_once("url(") {
            let (raw_url, remaining) = after_url.split_once(')').expect("url() must close cleanly");
            rest = remaining;
            let trimmed = raw_url.trim().trim_matches(['"', '\'']);
            if trimmed.ends_with(".woff2") {
                urls.push(trimmed);
            }
        }
    }

    assert_eq!(
        weights,
        BTreeSet::from(["400", "500", "600", "700"]),
        "expected regular, medium, semibold and bold weights"
    );
    assert_eq!(urls.len(), 4, "every font face must reference a woff2 file");

    for url in urls {
        assert!(
            url.starts_with("./fonts/") && !url.contains(".."),
            "font path must stay relative to assets/tokens.css: {url}"
        );
        let relative = url.trim_start_matches("./");
        let bytes = fs::read(assets_root.join(relative)).expect("font file must exist on disk");
        assert!(
            bytes.starts_with(b"wOF2"),
            "bundled font must start with wOF2 header: {url}"
        );
    }

    let license =
        fs::read_to_string(assets_root.join("fonts/LICENSE.txt")).expect("OFL license must exist");
    assert!(
        license.contains("SIL OPEN FONT LICENSE Version 1.1"),
        "font license must record SIL OFL 1.1"
    );

    let ui_mod = include_str!("ui/mod.rs");
    assert!(!ui_mod.contains("fonts.googleapis.com"));
    assert!(!ui_mod.contains("fonts.gstatic.com"));
    assert!(ui_mod.contains(r#"asset!("/assets/fonts", AssetOptions::folder())"#));
}

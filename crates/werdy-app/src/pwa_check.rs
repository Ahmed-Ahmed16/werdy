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
    assert_eq!(blocks.len(), 6, "expected 4 Plex and 2 Amiri faces");

    let mut faces = BTreeSet::new();
    let mut urls = Vec::new();
    for block in blocks {
        let family = if block.contains(r#"font-family: "IBM Plex Sans Arabic";"#) {
            "IBM Plex Sans Arabic"
        } else if block.contains(r#"font-family: "Amiri";"#) {
            // Amiri only draws Arabic, so Latin text keeps IBM Plex Sans Arabic.
            assert!(
                block.contains("unicode-range:"),
                "the Amiri faces must name their Arabic range"
            );
            "Amiri"
        } else {
            panic!("font face must declare IBM Plex Sans Arabic or Amiri: {block}");
        };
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
        faces.insert((family, weight));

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
        faces,
        BTreeSet::from([
            ("Amiri", "400"),
            ("Amiri", "700"),
            ("IBM Plex Sans Arabic", "400"),
            ("IBM Plex Sans Arabic", "500"),
            ("IBM Plex Sans Arabic", "600"),
            ("IBM Plex Sans Arabic", "700"),
        ]),
        "expected Plex regular, medium, semibold and bold, and Amiri regular and bold"
    );
    assert_eq!(urls.len(), 6, "every font face must reference a woff2 file");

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
    let amiri_license = fs::read_to_string(assets_root.join("fonts/Amiri-LICENSE.txt"))
        .expect("Amiri OFL license must exist");
    assert!(
        amiri_license.contains("SIL OPEN FONT LICENSE Version 1.1")
            && amiri_license.contains("The Amiri Project Authors"),
        "Amiri license must record SIL OFL 1.1 and its authors"
    );

    // The fonts folder ships whole with the app, so the fonts work offline.
    let fonts = crate::ui::FONT_FILES.bundled();
    assert!(
        Path::new(fonts.absolute_source_path()).ends_with("assets/fonts"),
        "{}",
        fonts.absolute_source_path()
    );
    assert!(matches!(
        fonts.options().variant(),
        dioxus::prelude::manganis::AssetVariant::Folder(_)
    ));
    // No page or app file loads a font from Google.
    let mut files = vec![
        include_str!("../index.html").to_owned(),
        tokens_css.to_owned(),
        include_str!("../assets/app.css").to_owned(),
    ];
    collect_rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert!(files.len() > 50, "the scan found too few files");
    for file in files {
        assert!(!file.contains("fonts.googleapis.com"));
        assert!(!file.contains("fonts.gstatic.com"));
    }
}

/// The code of every Rust file under `dir`, tests and this file left out.
fn collect_rust_files(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rust_files(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "rs")
            && !path.ends_with("pwa_check.rs")
        {
            let source = fs::read_to_string(&path).unwrap_or_default();
            out.push(
                source
                    .split("#[cfg(test)]")
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
            );
        }
    }
}

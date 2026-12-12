//! `cargo xtask icons`: draws every app icon from `tokens.css`.
//!
//! The beads and check are the werdy mark. Its colours come from the palette
//! tokens, never from this file: the tile is a palette's dark theme primary and
//! the mark is the colour that sits on it. So a new palette in `tokens.css`
//! gets its icons the next time this job runs, and the default icon follows the
//! default palette.

use std::fs;
use std::path::{Path, PathBuf};

use resvg::{tiny_skia, usvg};

/// The palette new users start with (`werdy_store::Palette::default`).
pub const DEFAULT_PALETTE: &str = "gold";

/// Bead centres on the 108 unit canvas, clockwise from the top.
pub const BEADS: [(u32, u32); 10] = [
    (54, 32),
    (67, 36),
    (75, 47),
    (75, 61),
    (67, 72),
    (54, 76),
    (41, 72),
    (33, 61),
    (33, 47),
    (41, 36),
];
const BEAD_RADIUS: u32 = 4;
const CHECK: &str = "45,54 52,61 64,47";
const CHECK_WIDTH: u32 = 4;

/// An sRGB colour, as `#RRGGBB` in the tokens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn parse(hex: &str) -> Result<Self, String> {
        let digits = hex.trim().trim_start_matches('#');
        let byte = |at: usize| {
            digits
                .get(at..at + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .ok_or_else(|| format!("not a #RRGGBB colour: {hex}"))
        };
        if digits.len() != 6 {
            return Err(format!("not a #RRGGBB colour: {hex}"));
        }
        Ok(Self(byte(0)?, byte(2)?, byte(4)?))
    }

    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
}

/// The two colours of one palette's icon.
#[derive(Clone, Debug, PartialEq)]
pub struct IconLook {
    pub palette: String,
    pub tile: Rgb,
    pub mark: Rgb,
}

/// Every palette in `tokens.css`, the default first. The default palette's
/// dark colours sit in the `[data-theme="dark"]` block; every other palette
/// keeps them as `--dark-primary` and `--dark-on-primary` in its own block.
pub fn palettes(tokens: &str) -> Result<Vec<IconLook>, String> {
    let dark = block(tokens, r#"[data-theme="dark"] {"#)?;
    let mut looks = vec![IconLook {
        palette: DEFAULT_PALETTE.to_owned(),
        tile: Rgb::parse(&token(dark, "--primary")?)?,
        mark: Rgb::parse(&token(dark, "--on-primary")?)?,
    }];
    let marker = r#"[data-palette=""#;
    let mut rest = tokens;
    while let Some(at) = rest.find(marker) {
        rest = &rest[at + marker.len()..];
        let Some((name, after)) = rest.split_once('"') else {
            break;
        };
        // Only a palette's own block, not a rule that also names a theme.
        if !after.starts_with("] {") || looks.iter().any(|look| look.palette == name) {
            continue;
        }
        let body = block(rest, "] {")?;
        looks.push(IconLook {
            palette: name.to_owned(),
            tile: Rgb::parse(&token(body, "--dark-primary")?)?,
            mark: Rgb::parse(&token(body, "--dark-on-primary")?)?,
        });
    }
    Ok(looks)
}

fn block<'a>(css: &'a str, opening: &str) -> Result<&'a str, String> {
    let start = css
        .find(opening)
        .ok_or_else(|| format!("tokens.css has no {opening}"))?
        + opening.len();
    let end = css[start..]
        .find('}')
        .ok_or_else(|| format!("tokens.css: {opening} is not closed"))?;
    Ok(&css[start..start + end])
}

fn token(block: &str, name: &str) -> Result<String, String> {
    let key = format!("{name}:");
    block
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix(&key))
        .map(|value| value.trim().trim_end_matches(';').trim().to_owned())
        .ok_or_else(|| format!("tokens.css: a palette has no {name}"))
}

/// The app icon as SVG, on the 108 unit canvas Android uses.
pub fn app_icon_svg(look: &IconLook) -> String {
    let tile = look.tile.hex();
    let mark = look.mark.hex();
    let beads: String = BEADS
        .iter()
        .map(|(x, y)| format!("    <circle cx=\"{x}\" cy=\"{y}\" r=\"{BEAD_RADIUS}\"/>\n"))
        .collect();
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 108 108\">\n  \
         <rect width=\"108\" height=\"108\" fill=\"{tile}\"/>\n  <g fill=\"{mark}\">\n{beads}  </g>\n  \
         <polyline points=\"{CHECK}\" fill=\"none\" stroke=\"{mark}\" stroke-width=\"{CHECK_WIDTH}\" \
         stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n</svg>\n"
    )
}

/// The Android adaptive icon foreground: the mark alone, in vector form.
pub fn android_foreground(look: &IconLook) -> String {
    let mark = look.mark.hex();
    let beads: String = BEADS
        .iter()
        .map(|(x, y)| {
            let r = BEAD_RADIUS;
            format!(
                "    <path android:fillColor=\"{mark}\" android:pathData=\"M{},{y} a{r},{r} 0,1 0 {},0 a{r},{r} 0,1 0 -{},0\"/>\n",
                x - r,
                2 * r,
                2 * r
            )
        })
        .collect();
    let check = format!("M{}", CHECK.replace(' ', " L"));
    format!(
        "<vector xmlns:android=\"http://schemas.android.com/apk/res/android\" android:width=\"108dp\" \
         android:height=\"108dp\" android:viewportWidth=\"108\" android:viewportHeight=\"108\">\n{beads}    \
         <path android:fillColor=\"@android:color/transparent\" android:strokeColor=\"{mark}\" \
         android:strokeWidth=\"{CHECK_WIDTH}\" android:strokeLineCap=\"round\" android:strokeLineJoin=\"round\" \
         android:pathData=\"{check}\"/>\n</vector>\n"
    )
}

/// Draws an SVG into a square PNG of `size` pixels.
pub fn render_png(svg: &str, size: u32) -> Result<Vec<u8>, String> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default())
        .map_err(|error| format!("bad SVG: {error}"))?;
    let mut pixmap =
        tiny_skia::Pixmap::new(size, size).ok_or_else(|| format!("bad size {size}"))?;
    let scale = size as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().map_err(|error| format!("PNG: {error}"))
}

/// Every file this job writes, by path under `crates/werdy-app`.
pub fn outputs(tokens: &str) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let looks = palettes(tokens)?;
    let default = looks
        .iter()
        .find(|look| look.palette == DEFAULT_PALETTE)
        .ok_or("tokens.css has no default palette")?;
    let svg = app_icon_svg(default);
    let res = Path::new("src/android/src/main/res");
    let mut files = vec![
        (
            PathBuf::from("assets/icon/icon.svg"),
            svg.clone().into_bytes(),
        ),
        (
            PathBuf::from("public/icons/favicon.svg"),
            svg.clone().into_bytes(),
        ),
        (
            PathBuf::from("public/apple-touch-icon.png"),
            render_png(&svg, 180)?,
        ),
        (
            PathBuf::from("public/icons/icon-192.png"),
            render_png(&svg, 192)?,
        ),
        (
            PathBuf::from("public/icons/icon-512.png"),
            render_png(&svg, 512)?,
        ),
        (
            PathBuf::from("public/icons/icon-maskable-512.png"),
            render_png(&svg, 512)?,
        ),
        (
            res.join("drawable/werdy_foreground.xml"),
            android_foreground(default).into_bytes(),
        ),
        (
            res.join("values/werdy_icon.xml"),
            format!(
                "<resources><color name=\"werdy_icon_background\">{}</color></resources>\n",
                default.tile.hex()
            )
            .into_bytes(),
        ),
    ];
    for (density, size) in [
        ("mdpi", 48),
        ("hdpi", 72),
        ("xhdpi", 96),
        ("xxhdpi", 144),
        ("xxxhdpi", 192),
    ] {
        files.push((
            res.join(format!("mipmap-{density}/werdy_launcher.png")),
            render_png(&svg, size)?,
        ));
    }
    Ok(files)
}

/// Writes every icon under `crates/werdy-app`.
pub fn run() -> Result<(), String> {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../werdy-app");
    let tokens = fs::read_to_string(app.join("assets/tokens.css"))
        .map_err(|error| format!("tokens.css: {error}"))?;
    let files = outputs(&tokens)?;
    for (path, bytes) in &files {
        let target = app.join(path);
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        }
        fs::write(&target, bytes).map_err(|error| format!("{}: {error}", target.display()))?;
    }
    println!("wrote {} icon files under crates/werdy-app", files.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKENS: &str = include_str!("../../werdy-app/assets/tokens.css");

    #[test]
    fn every_palette_in_tokens_has_an_icon_look() {
        let looks = palettes(TOKENS).unwrap();
        let names: Vec<&str> = looks.iter().map(|look| look.palette.as_str()).collect();
        assert_eq!(names[0], DEFAULT_PALETTE);
        for name in ["fajr", "green", "cream", "sky", "gray"] {
            assert!(names.contains(&name), "{name} missing");
        }
        assert_eq!(names.len(), 6, "each palette once: {names:?}");
    }

    #[test]
    fn default_icon_is_the_golden_dark_primary() {
        let looks = palettes(TOKENS).unwrap();
        assert_eq!(looks[0].tile, Rgb::parse("#DFBD72").unwrap());
        assert_eq!(looks[0].mark, Rgb::parse("#171308").unwrap());
    }

    #[test]
    fn a_new_palette_gets_an_icon_without_code_changes() {
        let tokens = format!(
            "{TOKENS}\n[data-palette=\"rose\"] {{\n  --dark-primary: #E8A0B4;\n  --dark-on-primary: #2A0F18;\n}}\n"
        );
        let looks = palettes(&tokens).unwrap();
        let rose = looks.iter().find(|look| look.palette == "rose").unwrap();
        assert_eq!(rose.tile.hex(), "#E8A0B4");
    }

    #[test]
    fn a_palette_without_dark_colours_is_an_error() {
        let tokens = format!("{TOKENS}\n[data-palette=\"rose\"] {{\n  --primary: #E8A0B4;\n}}\n");
        assert!(palettes(&tokens).is_err());
    }

    #[test]
    fn icon_svg_uses_only_the_palette_colours() {
        let look = &palettes(TOKENS).unwrap()[0];
        let svg = app_icon_svg(look);
        assert!(svg.contains("fill=\"#DFBD72\""));
        assert_eq!(svg.matches("<circle ").count(), BEADS.len());
        assert!(svg.contains("stroke=\"#171308\""));
        assert!(!svg.contains("#0F5C45"));
    }

    #[test]
    fn rendered_png_has_the_asked_size() {
        let look = &palettes(TOKENS).unwrap()[0];
        let png = render_png(&app_icon_svg(look), 48).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 48);
    }

    /// The committed icons are what `cargo xtask icons` draws today, so a
    /// palette change without a rerun fails here.
    /// How far a committed PNG channel may drift from a fresh drawing, for
    /// rounding that differs between systems.
    const PIXEL_TOLERANCE: u8 = 3;

    #[test]
    fn committed_icons_match_the_tokens() {
        let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../werdy-app");
        let tile = palettes(TOKENS).unwrap()[0].tile;
        for (path, bytes) in outputs(TOKENS).unwrap() {
            let committed = fs::read(app.join(&path)).unwrap();
            if path.extension().is_some_and(|ext| ext == "png") {
                // Pixels can differ by a rounding step between systems, so a
                // PNG is checked by size and by the tile colour in a corner.
                let size = |png: &[u8]| u32::from_be_bytes(png[16..20].try_into().unwrap());
                assert_eq!(size(&committed), size(&bytes), "{}", path.display());
                let pixmap = tiny_skia::Pixmap::decode_png(&committed).unwrap();
                let corner = pixmap.pixel(1, 1).unwrap();
                assert_eq!(
                    (corner.red(), corner.green(), corner.blue()),
                    (tile.0, tile.1, tile.2),
                    "{} is not the default tile colour: run cargo xtask icons",
                    path.display()
                );
                // The tile alone would pass with a stale mark, so every pixel,
                // beads and check included, must match a fresh drawing.
                let fresh = tiny_skia::Pixmap::decode_png(&bytes).unwrap();
                let close = |a: u8, b: u8| a.abs_diff(b) <= PIXEL_TOLERANCE;
                for (index, (old, new)) in pixmap.pixels().iter().zip(fresh.pixels()).enumerate() {
                    assert!(
                        close(old.red(), new.red())
                            && close(old.green(), new.green())
                            && close(old.blue(), new.blue())
                            && close(old.alpha(), new.alpha()),
                        "{} differs from a fresh drawing at pixel {index}: run cargo xtask icons",
                        path.display()
                    );
                }
            } else {
                assert_eq!(
                    String::from_utf8_lossy(&committed).replace("\r\n", "\n"),
                    String::from_utf8_lossy(&bytes),
                    "{} is out of date: run cargo xtask icons",
                    path.display()
                );
            }
        }
    }

    #[test]
    fn colour_parsing_rejects_bad_values() {
        assert!(Rgb::parse("#12345").is_err());
        assert!(Rgb::parse("var(--x)").is_err());
        assert_eq!(Rgb::parse("#0a0B0c").unwrap().hex(), "#0A0B0C");
    }
}

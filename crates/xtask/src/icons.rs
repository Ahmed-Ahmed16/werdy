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
/// Launcher entries in the Android manifest are named by this prefix and the
/// palette code. `LauncherIcon.kt` builds the same names.
pub const LAUNCHER_ALIAS_PREFIX: &str = "com.ahmedhossam.werdy.icon.";
/// The Android manifest that carries the launcher entries, under `werdy-app`.
pub const MANIFEST: &str = "assets/icon/AndroidManifest.xml";
const ALIASES_START: &str = "<!-- launcher icons: written by cargo xtask icons -->";
const ALIASES_END: &str = "<!-- end of launcher icons -->";
/// Pixels of a prayer reminder picture: Android shows it at 64dp, 192 px on
/// the densest screens.
const NOTIFY_SIZE: u32 = 192;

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

/// One prayer's reminder picture: the sky's colour at that hour, mixed into
/// the palette, and a line drawing on a 48 unit grid in `currentColor`.
pub struct Prayer {
    pub key: &'static str,
    pub tint: &'static str,
    pub glyph: &'static str,
}

pub const PRAYERS: [Prayer; 5] = [
    Prayer {
        key: "fajr",
        tint: "#8FA8E0",
        glyph: r#"<path d="M8 33h32" stroke-width="2.6"/><path d="M15 33a9 9 0 0 1 18 0" stroke-width="2.6"/><path d="M24 18v-4M14.5 22l-2.8-2.8M33.5 22l2.8-2.8" stroke-width="2.2"/><circle cx="37" cy="10" r="1.6" fill="currentColor" stroke="none"/>"#,
    },
    Prayer {
        key: "dhuhr",
        tint: "#F2C14E",
        glyph: r#"<circle cx="24" cy="22" r="7" stroke-width="2.6"/><path d="M24 8v4M24 32v4M10 22h4M34 22h4M14 12l2.8 2.8M34 12l-2.8 2.8M14 32l2.8-2.8M34 32l-2.8-2.8" stroke-width="2.2"/><path d="M10 41h28" stroke-width="2.2" opacity=".55"/>"#,
    },
    Prayer {
        key: "asr",
        tint: "#E39B3A",
        glyph: r#"<circle cx="31" cy="20" r="6.5" stroke-width="2.6"/><path d="M31 8.5v3M42.5 20h-3M39 12l-2 2" stroke-width="2.2"/><path d="M6 37h36" stroke-width="2.6"/><path d="M14 37V24l3-4 3 4v13" stroke-width="2.2"/><path d="M20 37l10 0" stroke-width="2.2" opacity=".55"/>"#,
    },
    Prayer {
        key: "maghrib",
        tint: "#DD6B4A",
        glyph: r#"<path d="M6 30h36" stroke-width="2.6"/><path d="M14 30a10 10 0 0 1 20 0" stroke-width="2.6"/><path d="M12 36h24M17 41h14" stroke-width="2.2" opacity=".6"/>"#,
    },
    Prayer {
        key: "isha",
        tint: "#2C3A6B",
        // Drawn 4 units left and 2 down of the first sketch, so the crescent,
        // star and dot sit in the middle of the tile like the other drawings.
        glyph: r#"<path d="M26 11a13 13 0 1 0 9.5 21A11 11 0 0 1 26 11z" stroke-width="2.6"/><path d="M32 14l1 2.4 2.4 1-2.4 1-1 2.4-1-2.4-2.4-1 2.4-1z" fill="currentColor" stroke="none"/><circle cx="36" cy="27" r="1.4" fill="currentColor" stroke="none"/>"#,
    },
];

/// Mixes two colours in Oklab, as CSS `color-mix(in oklab, a share, b)` does.
pub fn mix_oklab(a: Rgb, share: f32, b: Rgb) -> Rgb {
    let (la, lb) = (to_oklab(a), to_oklab(b));
    let mixed = [0, 1, 2].map(|i| la[i] * share + lb[i] * (1.0 - share));
    from_oklab(mixed)
}

fn to_linear(channel: u8) -> f32 {
    let c = f32::from(channel) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let encoded = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round() as u8
}

fn to_oklab(colour: Rgb) -> [f32; 3] {
    let [r, g, b] = [colour.0, colour.1, colour.2].map(to_linear);
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn from_oklab([l, a, b]: [f32; 3]) -> Rgb {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    Rgb(
        to_srgb(4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_),
        to_srgb(-1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_),
        to_srgb(-0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_),
    )
}

/// A prayer reminder's picture: the sky at that hour over the palette's tile
/// colour, with the prayer's drawing in white.
pub fn prayer_tile_svg(look: &IconLook, prayer: &Prayer) -> String {
    let tint = Rgb::parse(prayer.tint).unwrap_or(look.tile);
    let top = mix_oklab(tint, 0.7, look.tile).hex();
    let bottom = mix_oklab(tint, 0.25, look.tile).hex();
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 48 48\"><defs><linearGradient id=\"sky\" \
         x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"{top}\"/><stop offset=\"1\" \
         stop-color=\"{bottom}\"/></linearGradient></defs><rect width=\"48\" height=\"48\" fill=\"url(#sky)\"/>\
         <g color=\"#FFFFFF\" fill=\"none\" stroke=\"currentColor\" stroke-linecap=\"round\" \
         stroke-linejoin=\"round\">{}</g></svg>\n",
        prayer.glyph
    )
}

/// The one colour mark for the notification bar: Android shows only its
/// shape, so beads and check are bolder than in the app icon.
pub fn badge_svg() -> String {
    let beads: String = BEADS
        .iter()
        .map(|(x, y)| format!("<circle cx=\"{x}\" cy=\"{y}\" r=\"7\"/>"))
        .collect();
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 108 108\"><g fill=\"#FFFFFF\">{beads}</g>\
         <polyline points=\"{BADGE_CHECK}\" fill=\"none\" stroke=\"#FFFFFF\" stroke-width=\"8\" \
         stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>\n"
    )
}

const BADGE_CHECK: &str = "43,54 52,63 66,46";

/// The Android notification bar icon, the same shape as [`badge_svg`].
pub fn android_small_icon() -> String {
    let beads: String = BEADS
        .iter()
        .map(|(x, y)| {
            format!(
                "    <path android:fillColor=\"#FFFFFFFF\" android:pathData=\"M{},{y} a7,7 0,1 0 14,0 a7,7 0,1 0 -14,0\"/>\n",
                x - 7
            )
        })
        .collect();
    let check = format!("M{}", BADGE_CHECK.replace(' ', " L"));
    format!(
        "<vector xmlns:android=\"http://schemas.android.com/apk/res/android\" android:width=\"24dp\" \
         android:height=\"24dp\" android:viewportWidth=\"108\" android:viewportHeight=\"108\">\n{beads}    \
         <path android:fillColor=\"@android:color/transparent\" android:strokeColor=\"#FFFFFFFF\" \
         android:strokeWidth=\"8\" android:strokeLineCap=\"round\" android:strokeLineJoin=\"round\" \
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
            icon_colours(default, &looks).into_bytes(),
        ),
    ];
    files.push((
        PathBuf::from("public/icons/badge-96.png"),
        render_png(&badge_svg(), 96)?,
    ));
    files.push((
        res.join("drawable/ic_reminder.xml"),
        android_small_icon().into_bytes(),
    ));
    for look in &looks {
        for prayer in &PRAYERS {
            let png = render_png(&prayer_tile_svg(look, prayer), NOTIFY_SIZE)?;
            files.push((
                PathBuf::from(format!("public/notify/{}-{}.png", look.palette, prayer.key)),
                png.clone(),
            ));
            files.push((
                res.join(format!(
                    "drawable-nodpi/notify_{}_{}.png",
                    look.palette, prayer.key
                )),
                png,
            ));
        }
    }
    for (density, size) in LAUNCHER_SIZES {
        files.push((
            res.join(format!("mipmap-{density}/werdy_launcher.png")),
            render_png(&svg, size)?,
        ));
    }
    // One launcher icon per palette, so the home screen can follow the
    // palette the user picks. Android 8 and later use the adaptive icon; older
    // phones use the PNGs.
    for look in &looks {
        let name = &look.palette;
        files.push((
            res.join(format!("drawable/werdy_foreground_{name}.xml")),
            android_foreground(look).into_bytes(),
        ));
        files.push((
            res.join(format!("mipmap-anydpi-v26/werdy_launcher_{name}.xml")),
            adaptive_icon(name).into_bytes(),
        ));
        let palette_svg = app_icon_svg(look);
        for (density, size) in LAUNCHER_SIZES {
            files.push((
                res.join(format!("mipmap-{density}/werdy_launcher_{name}.png")),
                render_png(&palette_svg, size)?,
            ));
        }
    }
    Ok(files)
}

/// Launcher PNG sizes by screen density.
const LAUNCHER_SIZES: [(&str, u32); 5] = [
    ("mdpi", 48),
    ("hdpi", 72),
    ("xhdpi", 96),
    ("xxhdpi", 144),
    ("xxxhdpi", 192),
];

/// The tile colours: the default one, which the app's own icon uses, and one
/// per palette for the launcher entries.
fn icon_colours(default: &IconLook, looks: &[IconLook]) -> String {
    let mut xml = format!(
        "<resources>\n    <color name=\"werdy_icon_background\">{}</color>\n",
        default.tile.hex()
    );
    for look in looks {
        xml.push_str(&format!(
            "    <color name=\"werdy_icon_background_{}\">{}</color>\n",
            look.palette,
            look.tile.hex()
        ));
    }
    xml.push_str("</resources>\n");
    xml
}

/// One palette's adaptive launcher icon: its tile colour behind its mark.
fn adaptive_icon(palette: &str) -> String {
    format!(
        "<adaptive-icon xmlns:android=\"http://schemas.android.com/apk/res/android\">\n    \
         <background android:drawable=\"@color/werdy_icon_background_{palette}\"/>\n    \
         <foreground android:drawable=\"@drawable/werdy_foreground_{palette}\"/>\n</adaptive-icon>\n"
    )
}

/// The launcher entries: one alias of the app's activity per palette, each
/// with that palette's icon. Only the default palette's entry starts on, so a
/// new install shows one icon; the app turns on the entry for the palette the
/// user picks and turns the rest off.
pub fn launcher_aliases(looks: &[IconLook]) -> String {
    let mut xml = format!("{ALIASES_START}\n");
    for look in looks {
        let name = &look.palette;
        let enabled = name == DEFAULT_PALETTE;
        xml.push_str(&format!(
            "        <activity-alias android:name=\"{LAUNCHER_ALIAS_PREFIX}{name}\" \
             android:targetActivity=\"dev.dioxus.main.MainActivity\"\n            \
             android:enabled=\"{enabled}\" android:exported=\"true\" \
             android:icon=\"@mipmap/werdy_launcher_{name}\" android:roundIcon=\"@mipmap/werdy_launcher_{name}\">\n            \
             <intent-filter>\n                \
             <action android:name=\"android.intent.action.MAIN\"/>\n                \
             <category android:name=\"android.intent.category.LAUNCHER\"/>\n            \
             </intent-filter>\n        </activity-alias>\n"
        ));
    }
    xml.push_str("        ");
    xml.push_str(ALIASES_END);
    xml
}

/// The manifest with its launcher entries replaced by `aliases`. The two
/// marker comments must already be in the manifest.
pub fn with_aliases(manifest: &str, aliases: &str) -> Result<String, String> {
    let start = manifest
        .find(ALIASES_START)
        .ok_or("AndroidManifest.xml has no launcher icons marker")?;
    let end = manifest[start..]
        .find(ALIASES_END)
        .ok_or("AndroidManifest.xml has no end of launcher icons marker")?
        + start
        + ALIASES_END.len();
    Ok(format!(
        "{}{aliases}{}",
        &manifest[..start],
        &manifest[end..]
    ))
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
    let manifest_path = app.join(MANIFEST);
    let manifest = fs::read_to_string(&manifest_path)
        .map_err(|error| format!("{}: {error}", manifest_path.display()))?;
    let updated = with_aliases(&manifest, &launcher_aliases(&palettes(&tokens)?))?;
    fs::write(&manifest_path, updated)
        .map_err(|error| format!("{}: {error}", manifest_path.display()))?;
    println!(
        "wrote {} icon files and the launcher entries under crates/werdy-app",
        files.len()
    );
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
        for (path, bytes) in outputs(TOKENS).unwrap() {
            let committed = fs::read(app.join(&path))
                .unwrap_or_else(|_| panic!("{} is missing: run cargo xtask icons", path.display()));
            if path.extension().is_some_and(|ext| ext == "png") {
                // Pixels can differ by a rounding step between systems, so a
                // PNG is checked by size and by every pixel, within a few
                // steps. Every pixel, so a stale bead or check cannot pass.
                let (old, new) = (
                    tiny_skia::Pixmap::decode_png(&committed).unwrap(),
                    tiny_skia::Pixmap::decode_png(&bytes).unwrap(),
                );
                assert_eq!(old.width(), new.width(), "{}", path.display());
                assert_eq!(old.height(), new.height(), "{}", path.display());
                let near = |p: u8, q: u8| p.abs_diff(q) <= PIXEL_TOLERANCE;
                for (index, (a, b)) in old.pixels().iter().zip(new.pixels()).enumerate() {
                    assert!(
                        near(a.red(), b.red())
                            && near(a.green(), b.green())
                            && near(a.blue(), b.blue())
                            && near(a.alpha(), b.alpha()),
                        "{} is out of date at pixel {index}: run cargo xtask icons",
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

    /// Where a prayer drawing's ink sits on its 48 unit grid: the middle of
    /// its left and right edges, and of its top and bottom edges.
    fn ink_centre(prayer: &Prayer) -> (f32, f32) {
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 48 48\"><g color=\"#FFFFFF\" \
             fill=\"none\" stroke=\"currentColor\" stroke-linecap=\"round\">{}</g></svg>",
            prayer.glyph
        );
        let pixmap = tiny_skia::Pixmap::decode_png(&render_png(&svg, 480).unwrap()).unwrap();
        let (mut left, mut top, mut right, mut bottom) = (480, 480, 0, 0);
        for y in 0..480 {
            for x in 0..480 {
                if pixmap.pixel(x, y).unwrap().alpha() > 40 {
                    (left, top) = (left.min(x), top.min(y));
                    (right, bottom) = (right.max(x), bottom.max(y));
                }
            }
        }
        ((left + right) as f32 / 20.0, (top + bottom) as f32 / 20.0)
    }

    #[test]
    fn every_prayer_drawing_is_centred_across_the_tile() {
        for prayer in &PRAYERS {
            let (x, _) = ink_centre(prayer);
            assert!((x - 24.0).abs() < 0.6, "{} sits at x {x}", prayer.key);
        }
    }

    #[test]
    fn the_isha_moon_sits_in_the_middle() {
        let isha = PRAYERS.iter().find(|prayer| prayer.key == "isha").unwrap();
        let (x, y) = ink_centre(isha);
        assert!(
            (x - 24.0).abs() < 0.6 && (y - 24.0).abs() < 0.6,
            "isha at ({x}, {y})"
        );
    }

    #[test]
    fn oklab_mix_matches_css() {
        // color-mix(in oklab, white 50%, black) is a mid grey, not #808080.
        assert_eq!(
            mix_oklab(Rgb(255, 255, 255), 0.5, Rgb(0, 0, 0)),
            Rgb(99, 99, 99)
        );
        assert_eq!(
            mix_oklab(Rgb(18, 52, 86), 1.0, Rgb(0, 0, 0)),
            Rgb(18, 52, 86)
        );
    }

    #[test]
    fn every_palette_has_a_picture_for_every_prayer() {
        let files = outputs(TOKENS).unwrap();
        for look in palettes(TOKENS).unwrap() {
            for prayer in &PRAYERS {
                let web = format!("public/notify/{}-{}.png", look.palette, prayer.key);
                let android = format!(
                    "src/android/src/main/res/drawable-nodpi/notify_{}_{}.png",
                    look.palette, prayer.key
                );
                for path in [web, android] {
                    assert!(
                        files.iter().any(|(file, _)| file == Path::new(&path)),
                        "{path}"
                    );
                }
            }
        }
    }

    #[test]
    fn launcher_has_one_entry_per_palette_and_only_the_default_starts_on() {
        let looks = palettes(TOKENS).unwrap();
        let aliases = launcher_aliases(&looks);
        assert_eq!(aliases.matches("<activity-alias").count(), looks.len());
        assert_eq!(aliases.matches("android:enabled=\"true\"").count(), 1);
        assert!(aliases.contains(&format!(
            "android:name=\"{LAUNCHER_ALIAS_PREFIX}{DEFAULT_PALETTE}\" \
             android:targetActivity=\"dev.dioxus.main.MainActivity\"\n            \
             android:enabled=\"true\""
        )));
        for look in &looks {
            let name = &look.palette;
            assert!(aliases.contains(&format!("@mipmap/werdy_launcher_{name}\"")));
        }
    }

    #[test]
    fn every_palette_gets_launcher_files() {
        let files: Vec<PathBuf> = outputs(TOKENS)
            .unwrap()
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        let res = Path::new("src/android/src/main/res");
        for look in palettes(TOKENS).unwrap() {
            let name = &look.palette;
            assert!(
                files.contains(&res.join(format!("mipmap-anydpi-v26/werdy_launcher_{name}.xml")))
            );
            assert!(files.contains(&res.join(format!("drawable/werdy_foreground_{name}.xml"))));
            for (density, _) in LAUNCHER_SIZES {
                assert!(
                    files
                        .contains(&res.join(format!("mipmap-{density}/werdy_launcher_{name}.png")))
                );
            }
        }
        let colours = icon_colours(&palettes(TOKENS).unwrap()[0], &palettes(TOKENS).unwrap());
        assert!(colours.contains("<color name=\"werdy_icon_background\">#DFBD72</color>"));
        assert!(colours.contains("<color name=\"werdy_icon_background_gold\">#DFBD72</color>"));
    }

    #[test]
    fn committed_manifest_has_the_launcher_entries() {
        let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../werdy-app");
        let manifest = fs::read_to_string(app.join(MANIFEST))
            .unwrap()
            .replace("\r\n", "\n");
        let fresh = with_aliases(&manifest, &launcher_aliases(&palettes(TOKENS).unwrap())).unwrap();
        assert_eq!(
            manifest, fresh,
            "AndroidManifest.xml is out of date: run cargo xtask icons"
        );
        // The app's activity no longer has its own launcher entry, or the
        // home screen would show two icons.
        let activity_end = manifest.find("</activity>").unwrap();
        assert!(!manifest[..activity_end].contains("android.intent.category.LAUNCHER"));
    }

    #[test]
    fn manifest_without_markers_is_an_error() {
        assert!(with_aliases("<manifest/>", "x").is_err());
        let marked = format!("a{ALIASES_START}old{ALIASES_END}b");
        assert_eq!(with_aliases(&marked, "new").unwrap(), "anewb");
    }

    #[test]
    fn colour_parsing_rejects_bad_values() {
        assert!(Rgb::parse("#12345").is_err());
        assert!(Rgb::parse("var(--x)").is_err());
        assert_eq!(Rgb::parse("#0a0B0c").unwrap().hex(), "#0A0B0C");
    }
}

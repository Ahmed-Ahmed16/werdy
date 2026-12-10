//! Build the landing site in `landing/` and check what the build wrote
//! (spec #382, decision 0064).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::html::{self, Tag};
use crate::process::workspace_root;

const LANDING: &str = "landing";
const TEXT_FILES: [&str; 2] = ["src/i18n/ar.json", "src/i18n/en.json"];

/// `npm ci`, `npm test`, `npm run build`, then the checks on `landing/dist`.
pub fn check() -> Result<(), String> {
    let landing = workspace_root().join(LANDING);
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    for args in [
        &["ci", "--no-audit", "--no-fund"][..],
        &["test"],
        &["run", "build"],
    ] {
        println!("> {npm} {}", args.join(" "));
        let status = Command::new(npm)
            .args(args)
            .current_dir(&landing)
            // Astro would otherwise report usage to its makers on each build.
            .env("ASTRO_TELEMETRY_DISABLED", "1")
            .status()
            .map_err(|error| format!("could not start {npm}: {error}"))?;
        if !status.success() {
            return Err(format!("{npm} {} failed", args.join(" ")));
        }
    }
    let problems = check_landing(&landing)?;
    if problems.is_empty() {
        println!("The built site passed every check.");
        return Ok(());
    }
    for problem in &problems {
        println!("PROBLEM: {problem}");
    }
    Err(format!("{} problem(s) in the built site", problems.len()))
}

/// The checks on the text files and the build output under `landing`.
pub fn check_landing(landing: &Path) -> Result<Vec<String>, String> {
    let [ar, en] = TEXT_FILES.map(|name| read(&landing.join(name)));
    let mut problems = text_keys(&ar?, &en?);
    let dist = landing.join("dist");
    let mut files = Vec::new();
    collect_files(&dist, &mut files)?;
    let pages = files
        .iter()
        .filter(|path| has_extension(path, "html"))
        .count();
    if pages == 0 {
        problems.push(format!("{} holds no built page", dist.display()));
    }
    for path in &files {
        let name = relative_name(&dist, path);
        if has_extension(path, "html") {
            let source = read(path)?;
            problems.extend(page(&name, &source));
            problems.extend(card_file(&dist, &name, &source));
            problems.extend(internal_links(&dist, &name, &source));
        } else if has_extension(path, "css") {
            problems.extend(stylesheet(&name, &read(path)?));
        }
    }
    Ok(problems)
}

/// The card image an `og:image` tag points to must be a built file.
fn card_file(dist: &Path, name: &str, source: &str) -> Option<String> {
    let tags = html::tags(source);
    let url = tags
        .iter()
        .find(|tag| tag.name == "meta" && tag.attr("property") == Some("og:image"))?
        .attr("content")?;
    let path = url.split_once("://")?.1.split_once('/')?.1;
    (!dist.join(path).is_file())
        .then(|| format!("{name}: og:image points to {url}, which was not built"))
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("could not read {}: {error}", path.display()))
}

fn collect_files(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|error| format!("could not list {}: {error}", dir.display()))?;
    for entry in entries {
        let path = entry
            .map_err(|error| format!("could not list {}: {error}", dir.display()))?
            .path();
        if path.is_dir() {
            collect_files(&path, files)?;
        } else {
            files.push(path);
        }
    }
    files.sort();
    Ok(())
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension().is_some_and(|found| found == extension)
}

/// The path under `dist` with forward slashes, such as `en/index.html`.
fn relative_name(dist: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(dist).unwrap_or(path);
    relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Both languages must have the same keys, each holding text.
pub fn text_keys(ar: &str, en: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let mut keys = Vec::new();
    for (lang, source) in [("ar", ar), ("en", en)] {
        match serde_json::from_str::<Value>(source) {
            Ok(value) => {
                let mut found = BTreeSet::new();
                leaves(&value, "", lang, &mut found, &mut problems);
                keys.push(found);
            }
            Err(error) => problems.push(format!("{lang}.json is not valid JSON: {error}")),
        }
    }
    if let [ar_keys, en_keys] = keys.as_slice() {
        for key in ar_keys.difference(en_keys) {
            problems.push(format!("key {key} is in ar.json but missing from en.json"));
        }
        for key in en_keys.difference(ar_keys) {
            problems.push(format!("key {key} is in en.json but missing from ar.json"));
        }
    }
    problems
}

fn leaves(
    value: &Value,
    path: &str,
    lang: &str,
    keys: &mut BTreeSet<String>,
    problems: &mut Vec<String>,
) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let child_path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                leaves(child, &child_path, lang, keys, problems);
            }
        }
        Value::String(text) => {
            if text.trim().is_empty() {
                problems.push(format!("key {path} in {lang}.json has no text"));
            }
            if has_joining_dash(text) {
                problems.push(format!(
                    "key {path} in {lang}.json has a dash joining words (AGENTS.md writing rules)"
                ));
            }
            keys.insert(path.to_string());
        }
        _ => {
            problems.push(format!("key {path} in {lang}.json is not text"));
            keys.insert(path.to_string());
        }
    }
}

/// Checks one built page. `name` is its path under `dist`; pages under
/// `en/` are English, all others Arabic.
pub fn page(name: &str, source: &str) -> Vec<String> {
    let tags = html::tags(source);
    let mut problems = Vec::new();
    let (lang, dir) = if name.starts_with("en/") {
        ("en", "ltr")
    } else {
        ("ar", "rtl")
    };
    match tags.iter().find(|tag| tag.name == "html") {
        Some(root) => {
            for (attr, wanted) in [("lang", lang), ("dir", dir)] {
                let found = root.attr(attr).unwrap_or("");
                if found != wanted {
                    problems.push(format!(
                        "{name}: <html {attr}> is \"{found}\", expected \"{wanted}\""
                    ));
                }
            }
        }
        None => problems.push(format!("{name}: no <html> tag")),
    }
    let has_title = tags.iter().any(|tag| {
        tag.name == "title" && tag.text.as_deref().is_some_and(|t| !t.trim().is_empty())
    });
    if !has_title {
        problems.push(format!("{name}: no title"));
    }
    let has_description = tags.iter().any(|tag| {
        tag.name == "meta"
            && tag.attr("name") == Some("description")
            && tag
                .attr("content")
                .is_some_and(|text| !text.trim().is_empty())
    });
    if !has_description {
        problems.push(format!("{name}: no description"));
    }
    problems.extend(link_preview(name, lang, &tags));
    problems.extend(other_language_images(name, lang, &tags));
    for tag in &tags {
        for url in resource_urls(tag) {
            if from_another_host(&url) {
                problems.push(format!(
                    "{name}: <{}> loads {url} from another host",
                    tag.name
                ));
            }
        }
    }
    problems
}

/// The tags WhatsApp, Telegram and X read for a link preview. The card image
/// is an absolute address (the crawlers do not resolve a relative one) and is
/// the one made for the page's language.
fn link_preview(name: &str, lang: &str, tags: &[Tag]) -> Vec<String> {
    let meta = |key: &str, value: &str| {
        tags.iter()
            .filter(|tag| tag.name == "meta" && tag.attr(key) == Some(value))
            .filter_map(|tag| tag.attr("content"))
            .find(|text| !text.trim().is_empty())
    };
    let mut problems = Vec::new();
    for (key, value) in PREVIEW_TAGS {
        if meta(key, value).is_none() {
            problems.push(format!("{name}: no {value} tag"));
        }
    }
    let card = format!("/og/werdy-card-{lang}.png");
    for (key, value) in [("property", "og:image"), ("name", "twitter:image")] {
        let wrong =
            meta(key, value).filter(|url| !url.starts_with("https://") || !url.ends_with(&card));
        if let Some(url) = wrong {
            problems.push(format!(
                "{name}: {value} is \"{url}\", expected an https address ending in {card}"
            ));
        }
    }
    problems
}

/// The (attribute, value) pair of each tag a page needs for a link preview.
const PREVIEW_TAGS: [(&str, &str); 9] = [
    ("property", "og:title"),
    ("property", "og:description"),
    ("property", "og:url"),
    ("property", "og:type"),
    ("property", "og:locale"),
    ("property", "og:image"),
    ("name", "twitter:card"),
    ("name", "twitter:title"),
    ("name", "twitter:image"),
];

/// An em dash or an en dash anywhere, or a hyphen with a letter on both sides
/// ("local-first"). A hyphen next to a digit ("SHA-256") is syntax, not prose.
fn has_joining_dash(text: &str) -> bool {
    if text.contains(['\u{2014}', '\u{2013}']) {
        return true;
    }
    let chars: Vec<char> = text.chars().collect();
    chars
        .windows(3)
        .any(|w| w[1] == '-' && w[0].is_alphabetic() && w[2].is_alphabetic())
}

/// A page shows only screenshots in its own language. Shots are named
/// `<screen>-<ar|en>[-dark].<hash>.<ext>` (docs/readme/README.md).
fn other_language_images(name: &str, lang: &str, tags: &[Tag]) -> Vec<String> {
    let other = if lang == "ar" { "en" } else { "ar" };
    let mut problems = Vec::new();
    for tag in tags
        .iter()
        .filter(|tag| matches!(tag.name.as_str(), "img" | "source"))
    {
        for url in resource_urls(tag) {
            let file = url.rsplit('/').next().unwrap_or("");
            if file.contains(&format!("-{other}.")) || file.contains(&format!("-{other}-dark.")) {
                problems.push(format!(
                    "{name}: shows {url}, a screenshot in the other language"
                ));
            }
        }
    }
    problems
}

/// Every internal link must reach a built page or file, and a `#fragment`
/// must name an id on that page. Links to other sites, `mailto:` and `tel:`
/// are not checked.
fn internal_links(dist: &Path, name: &str, source: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for tag in html::tags(source).iter().filter(|tag| tag.name == "a") {
        let Some(href) = tag.attr("href") else {
            continue;
        };
        let lower = href.to_ascii_lowercase();
        if from_another_host(href) || lower.starts_with("mailto:") || lower.starts_with("tel:") {
            continue;
        }
        let (before_fragment, fragment) = href.split_once('#').unwrap_or((href, ""));
        let path = before_fragment.split('?').next().unwrap_or("");
        let target = if path.is_empty() {
            Some(dist.join(name))
        } else if let Some(absolute) = path.strip_prefix('/') {
            built_file(dist, absolute)
        } else {
            let folder = name.rsplit_once('/').map_or("", |(folder, _)| folder);
            built_file(dist, &format!("{folder}/{path}"))
        };
        let Some(target) = target.filter(|target| target.is_file()) else {
            problems.push(format!(
                "{name}: link {href} points to no built page or file"
            ));
            continue;
        };
        if fragment.is_empty() || !has_extension(&target, "html") {
            continue;
        }
        let found = fs::read_to_string(&target).is_ok_and(|text| {
            html::tags(&text)
                .iter()
                .any(|t| t.attr("id") == Some(fragment))
        });
        if !found {
            problems.push(format!(
                "{name}: link {href} points to an id that is not on the page"
            ));
        }
    }
    problems
}

/// The file a site path maps to: the file itself, or `index.html` in a folder.
fn built_file(dist: &Path, path: &str) -> Option<PathBuf> {
    let path = path.trim_matches('/');
    let direct = dist.join(path);
    if direct.is_file() {
        return Some(direct);
    }
    Some(direct.join("index.html"))
}

/// Checks one built stylesheet for fonts, images or imports from another host.
pub fn stylesheet(name: &str, css: &str) -> Vec<String> {
    css_urls(css)
        .into_iter()
        .filter(|url| from_another_host(url))
        .map(|url| format!("{name}: loads {url} from another host"))
        .collect()
}

/// `link` relations that only point somewhere and load nothing.
const LINK_ONLY: [&str; 10] = [
    "alternate",
    "author",
    "bookmark",
    "canonical",
    "help",
    "license",
    "me",
    "next",
    "prev",
    "search",
];

/// Every address the browser fetches for this tag while showing the page.
fn resource_urls(tag: &Tag) -> Vec<String> {
    let mut urls = Vec::new();
    for (key, value) in &tag.attrs {
        match key.as_str() {
            "src" | "poster" | "data" => urls.push(value.clone()),
            "srcset" | "imagesrcset" => urls.extend(
                value
                    .split(',')
                    .filter_map(|candidate| candidate.split_whitespace().next())
                    .map(str::to_string),
            ),
            "href" | "xlink:href" if loads_href(tag) => urls.push(value.clone()),
            "style" => urls.extend(css_urls(value)),
            _ => {}
        }
    }
    if tag.name == "style" {
        urls.extend(css_urls(tag.text.as_deref().unwrap_or("")));
    }
    urls
}

fn loads_href(tag: &Tag) -> bool {
    match tag.name.as_str() {
        "link" => {
            let rel = tag.attr("rel").unwrap_or("").to_ascii_lowercase();
            rel.split_whitespace()
                .any(|word| !LINK_ONLY.contains(&word))
        }
        "image" | "use" | "feimage" | "script" => true,
        _ => false,
    }
}

/// The addresses in `url(...)` and `@import "..."` in a piece of CSS.
fn css_urls(css: &str) -> Vec<String> {
    let lower = css.to_ascii_lowercase();
    let mut urls = Vec::new();
    for (start, _) in lower.match_indices("url(") {
        let rest = &css[start + 4..];
        let end = rest.find(')').unwrap_or(rest.len());
        urls.push(unquote(&rest[..end]));
    }
    for (start, _) in lower.match_indices("@import") {
        let rest = css[start + 7..].trim_start();
        if let Some(quote @ ('"' | '\'')) = rest.chars().next() {
            let body = &rest[1..];
            urls.push(body[..body.find(quote).unwrap_or(body.len())].to_string());
        }
    }
    urls
}

fn unquote(text: &str) -> String {
    text.trim().trim_matches(['"', '\'']).trim().to_string()
}

/// True for an absolute `http:` or `https:` address or one that starts with
/// `//`. The site serves every file itself, under a relative path.
fn from_another_host(url: &str) -> bool {
    let url = url.trim().to_ascii_lowercase();
    url.starts_with("http:") || url.starts_with("https:") || url.starts_with("//")
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD_AR: &str = r#"<!doctype html><html lang="ar" dir="rtl"><head>
        <title>وِردي</title><meta name="description" content="ورقة يومية">
        <meta property="og:title" content="وِردي"><meta property="og:description" content="ورقة يومية">
        <meta property="og:url" content="https://werdy-app.vercel.app/"><meta property="og:type" content="website">
        <meta property="og:locale" content="ar_AR">
        <meta property="og:image" content="https://werdy-app.vercel.app/og/werdy-card-ar.png">
        <meta name="twitter:card" content="summary_large_image"><meta name="twitter:title" content="وِردي">
        <meta name="twitter:image" content="https://werdy-app.vercel.app/og/werdy-card-ar.png">
        <link rel="canonical" href="https://werdy-app.vercel.app/">
        <link rel="alternate" hreflang="en" href="https://werdy-app.vercel.app/en/">
        <link rel="stylesheet" href="/_astro/site.css"></head>
        <body><a href="https://github.com/Ahmed-Ahmed16/werdy">GitHub</a>
        <img src="/_astro/icon.svg" srcset="/_astro/icon.svg 1x"></body></html>"#;

    fn english(page_source: &str) -> String {
        page_source
            .replace(r#"lang="ar" dir="rtl""#, r#"lang="en" dir="ltr""#)
            .replace("werdy-card-ar", "werdy-card-en")
    }

    #[test]
    fn good_pages_in_both_languages_pass() {
        assert_eq!(page("index.html", GOOD_AR), Vec::<String>::new());
        assert_eq!(
            page("en/index.html", &english(GOOD_AR)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_key_missing_from_one_language_fails() {
        let problems = text_keys(
            r#"{"hero": {"open": "افتح", "demo": "جرّب"}}"#,
            r#"{"hero": {"open": "Open"}, "extra": "x"}"#,
        );
        assert_eq!(
            problems,
            [
                "key hero.demo is in ar.json but missing from en.json",
                "key extra is in en.json but missing from ar.json",
            ]
        );
    }

    #[test]
    fn empty_or_non_text_values_and_bad_json_fail() {
        let problems = text_keys(r#"{"a": " ", "b": 1}"#, r#"{"a": "x", "b": "y"}"#);
        assert_eq!(
            problems,
            [
                "key a in ar.json has no text",
                "key b in ar.json is not text"
            ]
        );
        let problems = text_keys("{", r#"{}"#);
        assert!(
            problems[0].starts_with("ar.json is not valid JSON"),
            "{problems:?}"
        );
    }

    #[test]
    fn matching_text_files_pass() {
        let source = r#"{"meta": {"title": "t"}, "hero": {"open": "o"}}"#;
        assert_eq!(text_keys(source, source), Vec::<String>::new());
    }

    #[test]
    fn a_wrong_lang_or_dir_fails() {
        assert_eq!(
            page(
                "en/index.html",
                &GOOD_AR.replace("werdy-card-ar", "werdy-card-en")
            ),
            [
                "en/index.html: <html lang> is \"ar\", expected \"en\"",
                "en/index.html: <html dir> is \"rtl\", expected \"ltr\"",
            ]
        );
        let no_dir = GOOD_AR.replace(r#" dir="rtl""#, "");
        assert_eq!(
            page("get/index.html", &no_dir),
            ["get/index.html: <html dir> is \"\", expected \"rtl\""]
        );
        assert_eq!(
            page(
                "x.html",
                "<title>t</title><meta name=description content=d>"
            )[0],
            "x.html: no <html> tag"
        );
    }

    #[test]
    fn a_missing_title_or_description_fails() {
        let no_title = GOOD_AR.replace("<title>وِردي</title>", "<title> </title>");
        assert_eq!(page("index.html", &no_title), ["index.html: no title"]);
        let no_description = GOOD_AR.replace(
            r#"name="description" content="ورقة يومية""#,
            r#"name="description" content="""#,
        );
        assert_eq!(
            page("index.html", &no_description),
            ["index.html: no description"]
        );
    }

    #[test]
    fn a_page_missing_its_open_graph_tags_fails() {
        for tag in PREVIEW_TAGS {
            let key = format!(r#"{}="{}""#, tag.0, tag.1);
            let broken = GOOD_AR.replace(&key, &format!(r#"{}="x:{}""#, tag.0, tag.1));
            assert_eq!(
                page("index.html", &broken),
                [format!("index.html: no {} tag", tag.1)],
                "{key}"
            );
        }
        let empty = GOOD_AR.replace(r#"content="summary_large_image""#, r#"content="""#);
        assert_eq!(
            page("index.html", &empty),
            ["index.html: no twitter:card tag"]
        );
    }

    #[test]
    fn the_card_must_be_absolute_and_in_the_pages_language() {
        let relative = GOOD_AR.replace("https://werdy-app.vercel.app/og/", "/og/");
        assert_eq!(page("index.html", &relative).len(), 2, "{relative}");
        let arabic_card_on_english_page =
            GOOD_AR.replace(r#"lang="ar" dir="rtl""#, r#"lang="en" dir="ltr""#);
        let wrong = "https://werdy-app.vercel.app/og/werdy-card-ar.png";
        let expected = "an https address ending in /og/werdy-card-en.png";
        assert_eq!(
            page("en/index.html", &arabic_card_on_english_page),
            [
                format!("en/index.html: og:image is \"{wrong}\", expected {expected}"),
                format!("en/index.html: twitter:image is \"{wrong}\", expected {expected}"),
            ]
        );
    }

    #[test]
    fn a_resource_from_another_host_fails() {
        let cases = [
            (
                r#"<img src="https://example.com/a.png">"#,
                "<img> loads https://example.com/a.png",
            ),
            (
                r#"<script src="//cdn.example.com/a.js"></script>"#,
                "<script> loads //cdn.example.com/a.js",
            ),
            (
                r#"<link rel="stylesheet" href="https://fonts.example.com/css">"#,
                "<link> loads https://fonts.example.com/css",
            ),
            (
                r#"<link rel="preconnect" href="https://x.example">"#,
                "<link> loads https://x.example",
            ),
            (
                r#"<img srcset="/a.png 1x, http://example.com/b.png 2x">"#,
                "<img> loads http://example.com/b.png",
            ),
            (
                r#"<div style="background: url('https://example.com/c.png')"></div>"#,
                "<div> loads https://example.com/c.png",
            ),
            (
                r#"<style>@font-face{src:url(https://example.com/f.woff2)}</style>"#,
                "<style> loads https://example.com/f.woff2",
            ),
            (
                r#"<svg><use href="https://example.com/s.svg#i"></use></svg>"#,
                "<use> loads https://example.com/s.svg#i",
            ),
        ];
        for (tag, expected) in cases {
            let source = GOOD_AR.replace("</body>", &format!("{tag}</body>"));
            let problems = page("index.html", &source);
            assert_eq!(
                problems,
                [format!("index.html: {expected} from another host")],
                "{tag}"
            );
        }
    }

    #[test]
    fn plain_links_and_local_files_are_not_resources() {
        let source = GOOD_AR.replace(
            "</body>",
            r#"<a href="https://ahmed-ahmed16.github.io/werdy/?demo">x</a>
               <img src="data:image/png;base64,AA"><link rel="alternate" href="https://example.com/">
               <style>p{background:url("/_astro/a.png")}</style></body>"#,
        );
        assert_eq!(page("index.html", &source), Vec::<String>::new());
    }

    #[test]
    fn a_stylesheet_from_another_host_fails() {
        let css = r#"@import "https://example.com/a.css";@font-face{src:url(/_astro/f.woff2)}
            body{background:URL( "https://example.com/b.png" )}"#;
        assert_eq!(
            stylesheet("_astro/site.css", css),
            [
                "_astro/site.css: loads https://example.com/b.png from another host",
                "_astro/site.css: loads https://example.com/a.css from another host",
            ]
        );
        assert_eq!(stylesheet("a.css", "p{color:red}"), Vec::<String>::new());
    }

    #[test]
    fn check_landing_walks_the_build_output() {
        let root = std::env::temp_dir().join(format!("werdy-site-check-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let write = |name: &str, text: &str| {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap_or(&root)).map_err(|e| e.to_string())?;
            fs::write(path, text).map_err(|e| e.to_string())
        };
        let setup = || -> Result<(), String> {
            write("src/i18n/ar.json", r#"{"a": "أ"}"#)?;
            write("src/i18n/en.json", r#"{"a": "a"}"#)?;
            write(
                "dist/index.html",
                &GOOD_AR.replace("</body>", r#"<a href="/gone/">x</a></body>"#),
            )?;
            write("dist/en/index.html", GOOD_AR)?;
            write("dist/og/werdy-card-ar.png", "png")?;
            write(
                "dist/_astro/site.css",
                "p{background:url(https://example.com/x.png)}",
            )
        };
        let result = setup().and_then(|()| check_landing(&root));
        let _ = fs::remove_dir_all(&root);
        assert_eq!(
            result,
            Ok(vec![
                "_astro/site.css: loads https://example.com/x.png from another host".to_string(),
                "en/index.html: <html lang> is \"ar\", expected \"en\"".to_string(),
                "en/index.html: <html dir> is \"rtl\", expected \"ltr\"".to_string(),
                "en/index.html: og:image is \"https://werdy-app.vercel.app/og/werdy-card-ar.png\", expected an https address ending in /og/werdy-card-en.png".to_string(),
                "en/index.html: twitter:image is \"https://werdy-app.vercel.app/og/werdy-card-ar.png\", expected an https address ending in /og/werdy-card-en.png".to_string(),
                "index.html: link /gone/ points to no built page or file".to_string(),
            ])
        );
    }

    #[test]
    fn a_card_image_that_was_not_built_fails() {
        let root = std::env::temp_dir().join(format!("werdy-site-card-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let made = fs::create_dir_all(root.join("og"));
        let missing = card_file(&root, "index.html", GOOD_AR);
        let written = made.and_then(|()| fs::write(root.join("og/werdy-card-ar.png"), "png"));
        let present = card_file(&root, "index.html", GOOD_AR);
        let _ = fs::remove_dir_all(&root);
        assert!(written.is_ok());
        assert_eq!(
            missing.as_deref(),
            Some(
                "index.html: og:image points to https://werdy-app.vercel.app/og/werdy-card-ar.png, which was not built"
            )
        );
        assert_eq!(present, None);
    }

    #[test]
    fn a_dash_joining_words_in_a_text_value_fails() {
        let problems = text_keys(
            r#"{"a": "local-first", "b": "one — two", "c": "SHA-256", "d": "fine"}"#,
            r#"{"a": "local first", "b": "one – two", "c": "SHA-256", "d": "x - y"}"#,
        );
        let tail = "dash joining words (AGENTS.md writing rules)";
        assert_eq!(
            problems,
            [
                format!("key a in ar.json has a {tail}"),
                format!("key b in ar.json has a {tail}"),
                format!("key b in en.json has a {tail}"),
            ]
        );
    }

    #[test]
    fn a_screenshot_in_the_other_language_fails() {
        let own = r#"<img src="/_astro/today-ar.abc.webp" srcset="/_astro/today-ar.abc.webp 1x">"#;
        assert_eq!(
            page(
                "index.html",
                &GOOD_AR.replace("<img", &format!("{own}<img"))
            ),
            Vec::<String>::new()
        );
        let mixed = r#"<picture><source srcset="/_astro/reports-en-dark.x.webp 1x"><img src="/_astro/month-en.y.webp"></picture>"#;
        assert_eq!(
            page(
                "index.html",
                &GOOD_AR.replace("<img", &format!("{mixed}<img"))
            ),
            [
                "index.html: shows /_astro/reports-en-dark.x.webp, a screenshot in the other language",
                "index.html: shows /_astro/month-en.y.webp, a screenshot in the other language",
            ]
        );
    }

    #[test]
    fn a_broken_internal_link_or_fragment_fails() {
        let root = std::env::temp_dir().join(format!("werdy-site-links-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let made = fs::create_dir_all(root.join("get"))
            .and_then(|()| fs::write(root.join("get/index.html"), r#"<h2 id="android">A</h2>"#))
            .and_then(|()| fs::write(root.join("index.html"), "<p id=top>x</p>"));
        let links = r##"<a href="/get/#android">ok</a><a href="/get/">ok</a><a href="#top">ok</a>
            <a href="/gone/">a</a><a href="/get/#nope">b</a><a href="/get/missing.png">c</a>
            <a href="https://example.com/x">out</a><a href="mailto:a@b.c">mail</a>"##;
        let problems = internal_links(&root, "index.html", links);
        let _ = fs::remove_dir_all(&root);
        assert!(made.is_ok());
        assert_eq!(
            problems,
            [
                "index.html: link /gone/ points to no built page or file",
                "index.html: link /get/#nope points to an id that is not on the page",
                "index.html: link /get/missing.png points to no built page or file",
            ]
        );
    }

    #[test]
    fn an_empty_build_fails() {
        let root = std::env::temp_dir().join(format!("werdy-site-empty-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let made = fs::create_dir_all(root.join("dist"))
            .and_then(|()| fs::create_dir_all(root.join("src/i18n")))
            .and_then(|()| fs::write(root.join("src/i18n/ar.json"), "{}"))
            .and_then(|()| fs::write(root.join("src/i18n/en.json"), "{}"));
        let result = made
            .map_err(|e| e.to_string())
            .and_then(|()| check_landing(&root));
        let _ = fs::remove_dir_all(&root);
        let problems = result.unwrap_or_default();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].ends_with("holds no built page"));
    }
}

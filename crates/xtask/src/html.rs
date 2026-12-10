//! A small HTML tag reader for the built site checker. It reads the tags and
//! attributes a static site build writes; it is not a full HTML parser.

/// One start tag. Names are lower case. `text` holds the content of the
/// elements whose content is not markup: `title`, `style`, `script` and
/// `textarea`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub text: Option<String>,
}

impl Tag {
    /// The value of an attribute, or `None` when it is absent. An attribute
    /// with no value reads as an empty string.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

const TEXT_ELEMENTS: [&str; 4] = ["title", "style", "script", "textarea"];

/// Every start tag in the document, in order. Comments, doctypes and end
/// tags are skipped.
pub fn tags(html: &str) -> Vec<Tag> {
    let mut found = Vec::new();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        rest = &rest[open..];
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.find("-->").map_or("", |end| &after[end + 3..]);
            continue;
        }
        let starts_name = rest[1..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic());
        if !starts_name {
            // `</p>`, `<!doctype html>` or a stray `<` in text.
            rest = skip_past(rest, 1);
            continue;
        }
        let (mut tag, after) = start_tag(&rest[1..]);
        rest = after;
        if TEXT_ELEMENTS.contains(&tag.name.as_str()) {
            let close = format!("</{}", tag.name);
            let end = find_ignore_case(rest, &close).unwrap_or(rest.len());
            tag.text = Some(decode(&rest[..end]));
            rest = &rest[end..];
        }
        found.push(tag);
    }
    found
}

fn skip_past(text: &str, from: usize) -> &str {
    text[from..]
        .find('>')
        .map_or("", |end| &text[from + end + 1..])
}

fn find_ignore_case(haystack: &str, needle: &str) -> Option<usize> {
    haystack
        .to_ascii_lowercase()
        .find(&needle.to_ascii_lowercase())
}

/// Reads `name attr="value" ...>` and returns the tag and the text after it.
fn start_tag(text: &str) -> (Tag, &str) {
    let name_end = text
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(text.len());
    let mut tag = Tag {
        name: text[..name_end].to_ascii_lowercase(),
        ..Tag::default()
    };
    let mut rest = &text[name_end..];
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if rest.is_empty() {
            return (tag, rest);
        }
        if let Some(after) = rest.strip_prefix('>') {
            return (tag, after);
        }
        let key_end = rest
            .find(|c: char| c.is_whitespace() || c == '=' || c == '>' || c == '/')
            .unwrap_or(rest.len())
            .max(1);
        let key = rest[..key_end].to_ascii_lowercase();
        rest = rest[key_end..].trim_start();
        let mut value = String::new();
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let (raw, remaining) = match after.chars().next() {
                Some(quote @ ('"' | '\'')) => {
                    let body = &after[1..];
                    let end = body.find(quote).unwrap_or(body.len());
                    (&body[..end], body.get(end + 1..).unwrap_or(""))
                }
                _ => {
                    let end = after
                        .find(|c: char| c.is_whitespace() || c == '>')
                        .unwrap_or(after.len());
                    (&after[..end], &after[end..])
                }
            };
            value = decode(raw);
            rest = remaining;
        }
        tag.attrs.push((key, value));
    }
}

/// Decodes the character references a build writes into attributes.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let reference = rest
            .find(';')
            .filter(|end| *end <= 10)
            .map(|end| &rest[1..end]);
        match reference.and_then(character) {
            Some(c) => {
                out.push(c);
                rest = &rest[reference.map_or(0, str::len) + 2..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn character(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "lt" => Some('<'),
        "gt" => Some('>'),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_attributes_in_every_quoting_style() {
        let found = tags(r#"<!doctype html><HTML Lang="ar" dir='rtl' data-x=1 hidden><body>"#);
        assert_eq!(found[0].name, "html");
        assert_eq!(found[0].attr("lang"), Some("ar"));
        assert_eq!(found[0].attr("dir"), Some("rtl"));
        assert_eq!(found[0].attr("data-x"), Some("1"));
        assert_eq!(found[0].attr("hidden"), Some(""));
        assert_eq!(found[1].name, "body");
    }

    #[test]
    fn keeps_the_text_of_title_and_style_and_skips_comments() {
        let found = tags(
            "<!-- <img src=x> --><title>a &amp; b</title><style>p{background:url(x.png)}</style><p>",
        );
        let names: Vec<_> = found.iter().map(|tag| tag.name.as_str()).collect();
        assert_eq!(names, ["title", "style", "p"]);
        assert_eq!(found[0].text.as_deref(), Some("a & b"));
        assert_eq!(found[1].text.as_deref(), Some("p{background:url(x.png)}"));
    }

    #[test]
    fn decodes_references_in_attribute_values() {
        let found = tags(r#"<a href="/?a=1&amp;b=2&#x2F;&#47;&nope;">"#);
        assert_eq!(found[0].attr("href"), Some("/?a=1&b=2//&nope;"));
    }

    #[test]
    fn a_cut_off_document_does_not_panic() {
        for html in [
            "<",
            "<a",
            "<a href=\"x",
            "<!--",
            "<title>open",
            "<a =>",
            "<a b=>",
        ] {
            let _ = tags(html);
        }
    }
}

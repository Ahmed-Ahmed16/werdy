//! Destinations and labels for the project links in Settings.

use crate::ui::icons::line;

pub const REPO_URL: &str = "https://github.com/Ahmed-Ahmed16/werdy";
// Use the download page until the project website is ready. An empty string hides the row.
pub const WEBSITE_URL: &str = "https://ahmed-ahmed16.github.io/werdy/get/";

const STAR_TITLE: &str = "settings-project-star";
const WEBSITE_TITLE: &str = "settings-project-website";

pub struct ProjectLink<'a> {
    pub key: &'static str,
    pub url: &'a str,
    pub title: &'static str,
    pub summary: &'static str,
    pub icon: &'static str,
}

pub(crate) fn project_links(website: &str) -> Vec<ProjectLink<'_>> {
    let mut links = vec![ProjectLink {
        key: STAR_TITLE,
        url: REPO_URL,
        title: STAR_TITLE,
        summary: "settings-project-star-summary",
        icon: line::STAR,
    }];
    if is_https_website(website) {
        links.push(ProjectLink {
            key: WEBSITE_TITLE,
            url: website,
            title: WEBSITE_TITLE,
            summary: "settings-project-website-summary",
            icon: line::BROWSER,
        });
    }
    links
}

pub(crate) fn project_links_now() -> Vec<ProjectLink<'static>> {
    project_links(WEBSITE_URL)
}

fn is_https_website(website: &str) -> bool {
    let Some(authority_and_rest) = website.strip_prefix("https://") else {
        return false;
    };
    let authority = authority_and_rest.split(['/', '?', '#']).next();
    authority.is_some_and(|authority| !authority.is_empty())
        && !website.chars().any(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::{project_links, project_links_now};
    use crate::i18n::{Language, Texts};

    #[test]
    fn configured_project_links_show_repository_then_website() {
        let links = project_links_now();
        assert_eq!(links.len(), 2, "expected two project links");
        let (star, website) = (&links[0], &links[1]);

        assert_eq!(star.key, "settings-project-star");
        assert_eq!(star.url, "https://github.com/Ahmed-Ahmed16/werdy");
        assert_eq!(website.key, "settings-project-website");
        assert_eq!(website.url, "https://ahmed-ahmed16.github.io/werdy/get/");
        assert!(links.iter().all(|link| link.url.starts_with("https://")));
    }

    #[test]
    fn an_invalid_website_leaves_only_the_repository_link() {
        for website in [
            "",
            "http://example.org/",
            "javascript:alert(1)",
            "//example.org/",
            "https://",
            "https:///get/",
            "https://?get",
            "https://#get",
            " https://example.org/",
            "https://example.org/get here",
            "https://example.org/\n",
            "https://example.org/\u{a0}",
        ] {
            let links = project_links(website);
            assert_eq!(links.len(), 1, "{website:?}");
            assert_eq!(links[0].key, "settings-project-star", "{website:?}");
        }
    }

    #[test]
    fn a_valid_website_keeps_its_destination() {
        let website = "https://example.org/get?source=settings#download";
        let links = project_links(website);
        assert_eq!(links.get(1).map(|link| link.url), Some(website));
    }

    #[test]
    fn each_project_link_has_english_and_arabic_text() {
        let texts = Texts::load();
        for link in project_links_now() {
            for key in [link.title, link.summary] {
                for language in [Language::English, Language::Arabic] {
                    let value = texts.get(language, key, &[]);
                    assert!(!value.trim().is_empty(), "{} {key}", language.code());
                    assert_ne!(value, key, "{} {key}", language.code());
                }
            }
        }
    }
}

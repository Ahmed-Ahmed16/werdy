//! Destinations and labels for the project links in Settings.

pub const REPO_URL: &str = "https://github.com/Ahmed-Ahmed16/werdy";
// The landing site (#382, #392). An empty string hides the button.
pub const WEBSITE_URL: &str = "https://werdy-app.vercel.app/";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectLinkKind {
    GitHub,
    Website,
}

pub struct ProjectLink<'a> {
    pub kind: ProjectLinkKind,
    pub url: &'a str,
    pub label: &'static str,
}

pub(crate) fn project_links(website: &str) -> Vec<ProjectLink<'_>> {
    let mut links = vec![ProjectLink {
        kind: ProjectLinkKind::GitHub,
        url: REPO_URL,
        label: "settings-project-star-button",
    }];
    if is_https_website(website) {
        links.push(ProjectLink {
            kind: ProjectLinkKind::Website,
            url: website,
            label: "settings-project-website-button",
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
    use super::{ProjectLinkKind, REPO_URL, WEBSITE_URL, project_links, project_links_now};
    use crate::i18n::{Language, Texts};

    #[test]
    fn configured_project_links_show_repository_then_website() {
        let links = project_links_now();
        assert_eq!(links.len(), 2, "expected two project links");
        let (star, website) = (&links[0], &links[1]);

        assert_eq!(star.kind, ProjectLinkKind::GitHub);
        assert_eq!(star.url, REPO_URL);
        assert_eq!(website.kind, ProjectLinkKind::Website);
        assert_eq!(website.url, WEBSITE_URL);
        assert!(links.iter().all(|link| link.url.starts_with("https://")));
    }

    #[test]
    fn the_website_button_opens_the_landing_site() {
        assert_eq!(WEBSITE_URL, "https://werdy-app.vercel.app/");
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
            assert_eq!(links[0].kind, ProjectLinkKind::GitHub, "{website:?}");
        }
    }

    #[test]
    fn a_valid_website_keeps_its_destination() {
        let website = "https://example.org/get?source=settings#download";
        let links = project_links(website);
        assert_eq!(links.get(1).map(|link| link.url), Some(website));
    }

    #[test]
    fn project_links_have_the_expected_labels_in_order() {
        let texts = Texts::load();
        let links = project_links_now();
        for (language, expected) in [
            (Language::English, ["Star on GitHub", "werdy website"]),
            (Language::Arabic, ["ضع نجمة على GitHub", "موقع وِردي"]),
        ] {
            let labels: Vec<_> = links
                .iter()
                .map(|link| texts.get(language, link.label, &[]))
                .collect();
            assert_eq!(labels, expected, "{}", language.code());
        }
    }
}

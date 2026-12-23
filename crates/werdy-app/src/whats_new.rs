//! Release notes selected without storage or UI work.

use serde::Deserialize;
pub use werdy_store::AppVersion as Version;

pub const MAX_VERSIONS: usize = 3;
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ReleaseNotes {
    pub version: String,
    pub groups: Vec<NoteGroup>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct NoteGroup {
    pub section: Section,
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Section {
    Settings,
    Sheet,
    Reports,
    Support,
}

#[derive(Deserialize)]
struct ReleaseData {
    releases: Vec<ReleaseNotes>,
}

pub fn load() -> Result<Vec<ReleaseNotes>, String> {
    parse(include_str!("../../../data/whats-new.json"))
}

fn parse(text: &str) -> Result<Vec<ReleaseNotes>, String> {
    let data: ReleaseData = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let mut versions = std::collections::BTreeSet::new();
    for release in &data.releases {
        let version = Version::parse(&release.version).ok_or("invalid release version")?;
        if !versions.insert(version) {
            return Err("duplicate release version".into());
        }
    }
    Ok(data.releases)
}

pub fn notes_to_show(
    releases: &[ReleaseNotes],
    seen: Option<&str>,
    current: &str,
    max_versions: usize,
) -> Vec<ReleaseNotes> {
    let Some(current) = Version::parse(current) else {
        return Vec::new();
    };
    let seen = seen.and_then(Version::parse);
    let mut selected: Vec<_> = releases
        .iter()
        .filter_map(|release| {
            let version = Version::parse(&release.version)?;
            (version <= current && release.groups.iter().any(|group| !group.notes.is_empty()))
                .then_some((version, release))
        })
        .collect();
    selected.sort_by_key(|(version, _)| std::cmp::Reverse(*version));
    // A new release opens the card. Its folded history stays available even
    // when the reader dismissed the previous release.
    if selected
        .first()
        .is_none_or(|(latest, _)| seen.is_some_and(|seen| *latest <= seen))
    {
        return Vec::new();
    }
    selected
        .into_iter()
        .take(max_versions)
        .map(|(_, release)| release.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn releases() -> Vec<ReleaseNotes> {
        ["0.11.0", "0.10.0", "0.9.3", "0.8.0", "0.7.0"]
            .into_iter()
            .map(|version| ReleaseNotes {
                version: version.into(),
                groups: vec![NoteGroup {
                    section: Section::Sheet,
                    notes: vec!["note".into()],
                }],
            })
            .collect()
    }

    #[test]
    fn versions_parse_strictly_and_order_numerically() {
        assert!(Version::parse("0.10.0") > Version::parse("0.9.3"));
        for bad in [
            "1.2",
            "1.2.3.4",
            "a.b.c",
            "",
            " 1.2.3",
            "+1.2.3",
            "4294967296.0.0",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn missed_notes_obey_seen_current_and_cap() {
        let releases = releases();
        for (seen, current, cap, expected) in [
            (None, "0.10.0", 3, vec!["0.10.0", "0.9.3", "0.8.0"]),
            (Some("0.9.3"), "0.10.0", 3, vec!["0.10.0", "0.9.3", "0.8.0"]),
            (
                Some("0.7.0"),
                "0.11.0",
                3,
                vec!["0.11.0", "0.10.0", "0.9.3"],
            ),
            (Some("0.10.0"), "0.10.0", 3, vec![]),
            (Some("1.0.0"), "0.10.0", 3, vec![]),
            (Some("bad"), "0.10.0", 3, vec!["0.10.0", "0.9.3", "0.8.0"]),
            (None, "bad", 3, vec![]),
            (None, "0.10.0", 0, vec![]),
        ] {
            let shown = notes_to_show(&releases, seen, current, cap);
            assert_eq!(
                shown.iter().map(|r| r.version.as_str()).collect::<Vec<_>>(),
                expected
            );
        }
    }

    #[test]
    fn empty_notes_do_not_consume_cap_and_input_is_sorted() {
        let mut releases = releases();
        releases[0].groups.clear();
        releases.reverse();
        let shown = notes_to_show(&releases, None, "0.11.0", 1);
        assert_eq!(shown[0].version, "0.10.0");
        assert!(notes_to_show(&releases[4..], None, "0.11.0", 3).is_empty());
    }

    /// True when both versions share major and minor, such as 0.8.0 and 0.8.1.
    fn same_minor(a: &str, b: &str) -> bool {
        fn minor(v: &str) -> Vec<&str> {
            v.split('.').take(2).collect()
        }
        a.split('.').count() == 3 && b.split('.').count() == 3 && minor(a) == minor(b)
    }

    #[test]
    fn a_new_minor_app_needs_its_own_notes() {
        assert!(same_minor("0.8.0", "0.8.1"));
        assert!(same_minor("0.8.0", "0.8.0"));
        assert!(!same_minor("0.8.0", "0.9.0"));
        assert!(!same_minor("0.8.0", "1.8.0"));
        assert!(!same_minor("0.8.0", "0.80.0"));
    }

    #[test]
    fn bundled_releases_are_valid_ordered_translated_and_stay_within_current_version()
    -> Result<(), Box<dyn std::error::Error>> {
        let releases = load()?;
        let texts = crate::i18n::Texts::load();
        let mut previous = None;
        for release in &releases {
            let version = Version::parse(&release.version).ok_or("bad version")?;
            assert!(previous.is_none_or(|p| p > version));
            previous = Some(version);
            for note in release.groups.iter().flat_map(|group| &group.notes) {
                for key in [note.clone(), format!("{note}-title")] {
                    for language in [
                        crate::i18n::Language::Arabic,
                        crate::i18n::Language::English,
                    ] {
                        assert_ne!(texts.get(language, &key, &[]), key);
                    }
                }
            }
        }
        // A patch release with no user facing change (such as a release check
        // fix) has no entry of its own, but its minor version must have one.
        let newest = releases.first().ok_or("no releases")?;
        assert!(
            same_minor(&newest.version, env!("CARGO_PKG_VERSION")),
            "the newest notes ({}) must be for the app's major and minor ({})",
            newest.version,
            env!("CARGO_PKG_VERSION")
        );
        Ok(())
    }

    #[test]
    fn upgrading_from_0_8_6_shows_0_9_0_and_keeps_folded_history()
    -> Result<(), Box<dyn std::error::Error>> {
        let releases = load()?;
        let shown = notes_to_show(&releases, Some("0.8.0"), CURRENT_VERSION, MAX_VERSIONS);
        assert_eq!(
            shown.iter().map(|r| r.version.as_str()).collect::<Vec<_>>(),
            vec!["0.9.0", "0.8.6", "0.8.5"]
        );
        assert_eq!(
            shown[0]
                .groups
                .iter()
                .map(|group| group.section)
                .collect::<Vec<_>>(),
            vec![
                Section::Settings,
                Section::Sheet,
                Section::Reports,
                Section::Support
            ]
        );
        assert_eq!(
            shown[0]
                .groups
                .iter()
                .map(|group| group.notes.len())
                .sum::<usize>(),
            7
        );
        // 0.8.1 had no notes of its own, so a reader on it opens on 0.9.0.
        assert_eq!(
            notes_to_show(&releases, Some("0.8.1"), CURRENT_VERSION, MAX_VERSIONS)[0].version,
            "0.9.0"
        );
        assert_eq!(
            notes_to_show(&releases, Some("0.8.6"), CURRENT_VERSION, MAX_VERSIONS)[0].version,
            "0.9.0"
        );
        assert!(notes_to_show(&releases, Some("0.9.0"), CURRENT_VERSION, MAX_VERSIONS).is_empty());
        Ok(())
    }

    #[test]
    fn bundled_release_copy_has_no_prose_dashes_or_hyphens()
    -> Result<(), Box<dyn std::error::Error>> {
        let releases = load()?;
        let texts = crate::i18n::Texts::load();
        for note in releases
            .iter()
            .flat_map(|release| &release.groups)
            .flat_map(|group| &group.notes)
        {
            for key in [note.clone(), format!("{note}-title")] {
                for language in [
                    crate::i18n::Language::Arabic,
                    crate::i18n::Language::English,
                ] {
                    let text = texts.get(language, &key, &[]);
                    for forbidden in ['-', '\u{2013}', '\u{2014}'] {
                        assert!(
                            !text.contains(forbidden),
                            "{language:?} {key} contains forbidden dash {forbidden:?}: {text}"
                        );
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn malformed_release_data_returns_error() {
        for text in [
            "bad",
            r#"{"releases":[{"version":"bad","groups":[]}]}"#,
            r#"{"releases":[{"version":"1.0.0","groups":[]},{"version":"1.0.0","groups":[]}]}"#,
        ] {
            assert!(parse(text).is_err());
        }
    }
}

//! Importing past history into the late sign up window (#171, #499,
//! decision 0075). The owner pastes the reply of an AI chat of their own;
//! core reads it into a preview, and only a confirm writes anything.

use werdy_core::{
    Amount, DayStatus, DeedId, ImportDay, ImportDeed, ImportPreview, ImportRefused,
    LATE_SIGN_UP_DAYS, MarkEntry, Schedule, WerdyDay, first_markable_day, read_import_amounts,
    read_import_daily,
};
use werdy_store::{DeedName, Store};

use std::collections::{BTreeMap, BTreeSet};

use super::{AppState, EditorDraft, EditorError};
use crate::i18n::{Language, Texts};

/// What a confirmed import wrote.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ImportWritten {
    /// Marks written.
    pub marks: usize,
    /// The days those marks fall on.
    pub days: usize,
}

/// What the owner picked for a name werdy did not know (#501).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NameChoice {
    /// Leave its lines out.
    Drop,
    /// Add it as a new deed in the any time slot, with a count goal when
    /// `goal` is set.
    NewDeed {
        /// The count goal, or `None` for a yes or no deed.
        goal: Option<u32>,
    },
    /// Add it as a new deed counted in pages, for lines with a fraction.
    NewPagesDeed {
        /// The page goal.
        goal: Amount,
    },
    /// It is one of the owner's deeds. `rename` gives that deed the import's
    /// name; otherwise the deed keeps its own name.
    SameAs {
        /// The deed it means.
        deed: DeedId,
        /// Whether that deed takes the import's name.
        rename: bool,
    },
}

/// Every pick the owner made on the preview.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ImportChoices {
    /// Picks for unknown names, by the name as the preview lists it.
    pub names: BTreeMap<String, NameChoice>,
    /// Days where the import's mark replaces the owner's (#502). Every
    /// other conflict keeps the owner's mark.
    pub use_import: std::collections::BTreeSet<(DeedId, WerdyDay)>,
    /// Bad lines the owner chose to skip, by line number (#503). They stay
    /// out of the import either way; skipping only says they were seen.
    pub skipped_lines: std::collections::BTreeSet<usize>,
}

impl ImportChoices {
    /// Forgets name picks for names `base` no longer has, after the text
    /// changed, so a pick never adds a deed the text no longer names. A
    /// counted pick for a name whose lines hold a fraction becomes a pages
    /// deed with the goal they now give. Run this before reading the text
    /// with the picks.
    pub fn keep_names(&mut self, base: &ImportPreview) {
        self.names
            .retain(|name, _| base.unknown_names.contains_key(name));
        for (name, choice) in &mut self.names {
            let counted = matches!(
                choice,
                NameChoice::NewDeed { goal: Some(_) } | NameChoice::NewPagesDeed { .. }
            );
            if let Some(goal) = base.fraction_goal(name).filter(|_| counted) {
                *choice = NameChoice::NewPagesDeed { goal };
            }
        }
    }

    /// Forgets conflict and bad line picks that `current`, the preview read
    /// with the name picks, no longer has. A conflict or a bad line can
    /// exist only after a name pick, so this checks `current`, not the base.
    pub fn keep_marks(&mut self, current: &ImportPreview) {
        self.use_import.retain(|key| {
            current
                .conflicts
                .iter()
                .any(|conflict| (conflict.deed, conflict.day) == *key)
        });
        self.skipped_lines
            .retain(|line| current.bad.iter().any(|bad| bad.line == *line));
    }
}

impl ImportChoices {
    /// How many marks Confirm writes for this preview: its fills, and the
    /// conflicts where the import's mark wins.
    pub fn marks_to_write(&self, preview: &ImportPreview) -> usize {
        preview.fills.len()
            + preview
                .conflicts
                .iter()
                .filter(|conflict| self.use_import.contains(&(conflict.deed, conflict.day)))
                .count()
    }

    /// The days those marks fall on.
    pub fn days_to_write(&self, preview: &ImportPreview) -> usize {
        let mut days = preview.days.clone();
        days.extend(
            preview
                .conflicts
                .iter()
                .filter(|conflict| self.use_import.contains(&(conflict.deed, conflict.day)))
                .map(|conflict| conflict.day),
        );
        days.len()
    }
}

impl AppState {
    /// The days an import can fill, through yesterday. Every account can
    /// import once (owner, 2026-12-16). While the sign up day is under 90
    /// days ago, the days start 90 days before sign up, so the empty days
    /// since sign up can be filled too (owner, 2026-12-15). An account set
    /// up before the window existed uses its first day as its sign up day.
    /// Any other account fills the 90 days before today. `None` hides the
    /// Settings entry. The second day is outside.
    pub fn import_window(&self) -> Option<(WerdyDay, WerdyDay)> {
        if self.data.history_imported {
            return None;
        }
        let sign_up = match &self.data.sign_up_window {
            Some(window) => Some(window.end),
            None => self.older_account_sign_up_day(),
        };
        let recent = sign_up.filter(|end| {
            self.today.days_since_unix_epoch() - end.days_since_unix_epoch()
                < i64::from(LATE_SIGN_UP_DAYS)
        });
        let first = match recent {
            Some(end) => first_markable_day(end),
            None if self.data.first_run_complete && self.data.demo_generation.is_none() => {
                first_markable_day(self.today)
            }
            None => return None,
        };
        Some((first, self.today))
    }

    /// The ready prompt for an AI chat, in `language`, with this owner's
    /// deed names and import days filled in (#500). `None` when import is
    /// closed or nothing is left to import.
    pub fn import_prompt(&self, language: Language, source: ImportSource) -> Option<String> {
        let (first, end) = self.import_window()?;
        let last = end.previous().ok()?;
        if last < first {
            return None;
        }
        let texts = Texts::load();
        let names = self.import_deeds_in(language);
        let decimals = self.writes_decimals();
        Some(build_import_prompt(
            &texts, language, source, &names, first, last, decimals,
        ))
    }

    /// Reads pasted text into a preview against this owner's deeds and
    /// marks. Nothing changes.
    pub fn import_preview(&self, text: &str) -> Option<Result<ImportPreview, ImportRefused>> {
        self.import_preview_aliased(text, &BTreeMap::new())
    }

    /// The preview as it would be once the owner's picks for unknown names
    /// are made (#501). It works on a copy, so nothing changes. `None` when
    /// import is closed or a pick can not be made.
    pub fn import_preview_with(
        &self,
        text: &str,
        choices: &ImportChoices,
    ) -> Option<Result<ImportPreview, ImportRefused>> {
        if choices.names.is_empty() {
            return self.import_preview(text);
        }
        let mut trial = self.clone();
        let aliases = trial.make_name_choices(choices).ok()?;
        trial.import_preview_aliased(text, &aliases)
    }

    /// Reads `text` again after a fix or a new file, keeping the owner's
    /// picks that still apply. Gives the preview without picks and the one
    /// with them.
    pub fn import_reread(
        &self,
        text: &str,
        choices: &mut ImportChoices,
    ) -> Option<Result<(ImportPreview, ImportPreview), ImportRefused>> {
        let base = match self.import_preview(text)? {
            Ok(base) => base,
            Err(refused) => return Some(Err(refused)),
        };
        choices.keep_names(&base);
        let current = match self.import_preview_with(text, choices)? {
            Ok(current) => current,
            Err(refused) => return Some(Err(refused)),
        };
        choices.keep_marks(&current);
        Some(Ok((base, current)))
    }

    /// Makes the owner's picks for unknown names, reads the text again and
    /// writes its marks. Returns the marks written and the days they fill.
    /// Nothing changes on an error, including import having closed.
    pub fn apply_import_with(
        &mut self,
        text: &str,
        choices: &ImportChoices,
    ) -> Result<ImportWritten, EditorError> {
        let previous = self.clone();
        let result = (|| {
            let aliases = self.make_name_choices(choices)?;
            let preview = self
                .import_preview_aliased(text, &aliases)
                .and_then(Result::ok)
                .ok_or(EditorError::RuleChange)?;
            // A confirm that would write nothing, because the marks changed
            // since the preview, keeps no deeds or renames either.
            self.write_import(&preview, &choices.use_import)
                .filter(|written| written.marks > 0)
                .ok_or(EditorError::RuleChange)
        })();
        if result.is_err() {
            *self = previous;
        }
        result
    }

    /// Like `apply_import_with`, but first reads the saved copy, so an
    /// import another tab or an older copy of this one already made keeps
    /// import closed here too. Import works once per device (2026-12-16).
    pub fn apply_import_from(
        &mut self,
        store: &dyn Store,
        text: &str,
        choices: &ImportChoices,
    ) -> Result<ImportWritten, EditorError> {
        if matches!(store.load(), Ok(Some(stored)) if stored.history_imported) {
            self.data.history_imported = true;
            return Err(EditorError::RuleChange);
        }
        self.apply_import_with(text, choices)
    }

    /// Adds, renames or links deeds as the picks say, and returns the extra
    /// names each kept deed answers to in this import.
    fn make_name_choices(
        &mut self,
        choices: &ImportChoices,
    ) -> Result<BTreeMap<DeedId, Vec<String>>, EditorError> {
        let mut aliases: BTreeMap<DeedId, Vec<String>> = BTreeMap::new();
        let mut added = Vec::new();
        for (name, choice) in &choices.names {
            match *choice {
                NameChoice::Drop => {}
                NameChoice::SameAs {
                    deed,
                    rename: false,
                } => {
                    aliases.entry(deed).or_default().push(name.clone());
                }
                NameChoice::SameAs { deed, rename: true } => {
                    // The old names still read the rest of this paste, so a
                    // line under the old name is not left unknown.
                    let old_names = self
                        .import_deeds()
                        .into_iter()
                        .find(|known| known.id == deed)
                        .map(|known| known.names)
                        .unwrap_or_default();
                    let mut draft = self.draft_for(deed).ok_or(EditorError::MissingDeed)?;
                    draft.name = name.clone();
                    draft.original_name = None;
                    self.save_deed(Some(deed), &draft)?;
                    aliases.entry(deed).or_default().extend(old_names);
                }
                NameChoice::NewDeed { goal } => {
                    let goal = goal.map(|goal| (Amount::whole(goal.max(1)), "times"));
                    added.push(self.add_imported_deed(name, goal)?);
                }
                NameChoice::NewPagesDeed { goal } => {
                    added.push(self.add_imported_deed(name, Some((goal, "pages")))?);
                }
            }
        }
        // A deed added here joins the sign up window, so it can be filled
        // on the days before sign up, like a set added later (#496).
        self.join_sign_up_window(&added);
        Ok(aliases)
    }

    /// Adds a deed under the import's name, counted when `goal` holds an
    /// amount and its unit.
    fn add_imported_deed(
        &mut self,
        name: &str,
        goal: Option<(Amount, &str)>,
    ) -> Result<DeedId, EditorError> {
        let mut draft = EditorDraft {
            name: name.to_owned(),
            ..EditorDraft::default()
        };
        if let Some((amount, unit)) = goal {
            draft.target_enabled = true;
            draft.target_amount = amount;
            unit.clone_into(&mut draft.target_unit);
        }
        self.save_deed(None, &draft)
    }

    fn import_preview_aliased(
        &self,
        text: &str,
        aliases: &BTreeMap<DeedId, Vec<String>>,
    ) -> Option<Result<ImportPreview, ImportRefused>> {
        if self.older_account_sign_up_day().is_some() {
            // An older account reads the preview on a copy with its window
            // open, so its deeds take lines before its first day.
            let mut trial = self.clone();
            return if trial.open_window_for_older_account() {
                trial.import_preview_aliased(text, aliases)
            } else {
                None
            };
        }
        let range = self.import_window()?;
        let mut deeds = self.import_deeds();
        for deed in &mut deeds {
            if let Some(extra) = aliases.get(&deed.id) {
                deed.names.extend(extra.iter().cloned());
            }
        }
        let calendar = &self.data.settings.calendar;
        let marks = &self.data.marks;
        // An account past its window, or with none, fills only days its
        // deeds were already on.
        let window = self.data.sign_up_window.as_ref();
        // A deed in the sign up window reads as open from the window's first
        // day. Each day takes the goal the deed had on that day, so a goal
        // changed since then never rescales an old day.
        let as_read = |id: DeedId| {
            let deed = self.data.deeds.iter().find(|deed| deed.id == id)?;
            Some(match window {
                Some(window) if window.deeds.contains(&id) => deed.with_window_open(window.end),
                _ => deed.clone(),
            })
        };
        let rule = |id: DeedId, day: WerdyDay| {
            let deed = as_read(id)?;
            // A once a week deed is open on every day of a week with no
            // mark yet, and a when it comes up deed on any day, so only a
            // day that is not on the sheet at all refuses a line.
            if deed.status_on(day, calendar, marks) == DayStatus::NotDue {
                return None;
            }
            let rule = deed.rule_on(day);
            Some(ImportDay {
                goal: rule
                    .and_then(|rule| rule.target.as_ref())
                    .map(|target| target.amount()),
                once_a_week: rule.is_some_and(|rule| rule.schedule == Schedule::OnceAWeek),
            })
        };
        if !self.writes_decimals() {
            return Some(read_import_daily(text, &deeds, marks, range, &rule));
        }
        let takes_fraction = |id: DeedId, day: WerdyDay| {
            as_read(id).is_some_and(|deed| {
                let target = deed.rule_on(day).and_then(|rule| rule.target.as_ref());
                target.is_some_and(|target| self.places(target.unit()) > 0)
            })
        };
        Some(read_import_amounts(
            text,
            &deeds,
            marks,
            range,
            &rule,
            &takes_fraction,
        ))
    }

    /// Writes the preview's marks. Each carries today as its entry day, so
    /// it shows the "added later" sign when the day is more than two days
    /// back. On a day that had no marks before, every window deed the import
    /// leaves blank sits out that day, so a blank never counts as missed.
    /// A mark already there is kept, and a deed no longer live is skipped.
    /// `None` when import has closed since the preview was read, and then
    /// nothing changes.
    #[cfg(test)]
    pub fn apply_import(&mut self, preview: &ImportPreview) -> Option<ImportWritten> {
        self.write_import(preview, &BTreeSet::new())
    }

    /// Writes the preview's marks, as `apply_import` does, and also the
    /// conflicts named in `replace`, where the import's mark takes the place
    /// of the owner's (#502).
    fn write_import(
        &mut self,
        preview: &ImportPreview,
        replace: &BTreeSet<(DeedId, WerdyDay)>,
    ) -> Option<ImportWritten> {
        self.import_window()?;
        // An older account's window opens with its first import. A failed
        // confirm puts the whole state back, window included.
        self.open_window_for_older_account();
        let window = self.data.sign_up_window.clone();
        let live: BTreeSet<DeedId> = self
            .data
            .deeds
            .iter()
            .filter(|deed| deed.archived_from().is_none())
            .map(|deed| deed.id)
            .collect();
        let marked_days: BTreeSet<WerdyDay> = self.data.marks.keys().map(|(_, day)| *day).collect();
        let mut marks = 0;
        let mut days = BTreeSet::new();
        for fill in &preview.fills {
            if !live.contains(&fill.deed) || self.data.marks.contains_key(&(fill.deed, fill.day)) {
                continue;
            }
            self.data.set_mark(
                fill.deed,
                fill.day,
                Some(MarkEntry::new(fill.mark, self.today)),
                crate::platform::change_time(),
            );
            marks += 1;
            days.insert(fill.day);
        }
        for conflict in &preview.conflicts {
            if !live.contains(&conflict.deed) || !replace.contains(&(conflict.deed, conflict.day)) {
                continue;
            }
            self.data.set_mark(
                conflict.deed,
                conflict.day,
                Some(MarkEntry::new(conflict.imported, self.today)),
                crate::platform::change_time(),
            );
            marks += 1;
            days.insert(conflict.day);
        }
        if marks == 0 {
            return Some(ImportWritten::default());
        }
        // Import works once: the Settings entry goes away after this.
        self.data.history_imported = true;
        // Only days before sign up get the sit out rule. Days since sign up
        // are ordinary days, where a blank already counts as it always has.
        if let Some(mut window) = window {
            for day in days
                .iter()
                .filter(|day| **day < window.end && !marked_days.contains(day))
            {
                for id in &window.deeds {
                    if !self.data.marks.contains_key(&(*id, *day)) {
                        window.sit_out.entry(*id).or_default().insert(*day);
                    }
                }
            }
            self.data.sign_up_window = Some(window);
            self.refresh_sign_up_window();
        }
        self.invalidate_kept_days();
        Some(ImportWritten {
            marks,
            days: days.len(),
        })
    }

    /// Each live deed's name in one language, for the prompt: a starter deed
    /// by its translation, a deed the owner wrote by its own text. In sheet
    /// order, without repeats.
    pub(super) fn import_deeds_in(&self, language: Language) -> Vec<String> {
        let texts = Texts::load();
        let mut seen = std::collections::BTreeSet::new();
        self.data
            .deeds
            .iter()
            .filter(|deed| deed.archived_from().is_none())
            .filter_map(|deed| match self.data.names.get(&deed.id)? {
                DeedName::Key(key) => {
                    let name = texts.get(language, key, &[]);
                    (name != *key).then_some(name)
                }
                DeedName::Text(text) => Some(text.clone()),
            })
            .map(|name| strip_isolation(&name))
            .filter(|name| seen.insert(werdy_core::normalise_name(name)))
            .collect()
    }

    /// Every live deed by each name it goes by: a starter deed in Arabic and
    /// English, a deed the owner wrote by its own text.
    pub(super) fn import_deeds(&self) -> Vec<ImportDeed> {
        let texts = Texts::load();
        self.data
            .deeds
            .iter()
            .filter(|deed| deed.archived_from().is_none())
            .filter_map(|deed| {
                let names = match self.data.names.get(&deed.id)? {
                    DeedName::Key(key) => [Language::Arabic, Language::English]
                        .map(|language| texts.get(language, key, &[]))
                        .into_iter()
                        .filter(|name| name != key)
                        .collect(),
                    DeedName::Text(text) => vec![text.clone()],
                };
                let goal = deed
                    .rule_on(self.today)
                    .and_then(|rule| rule.target.as_ref())
                    .map(|target| target.amount());
                Some(ImportDeed {
                    id: deed.id,
                    names,
                    goal,
                })
            })
            .collect()
    }
}

/// Where the owner's old record lives. The prompt's source paragraph says how
/// to read that kind of file (#500).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ImportSource {
    /// Excel, Google Sheets, Numbers or a CSV file.
    #[default]
    Spreadsheet,
    /// A PDF with a table, made on a computer.
    ComputerPdf,
    /// A scan of a printed tracker.
    ScannedPdf,
    /// A photo of a paper sheet, handwritten or printed.
    Photo,
}

impl ImportSource {
    /// Every source, in the order the page lists them.
    pub const ALL: [Self; 4] = [
        Self::Spreadsheet,
        Self::ComputerPdf,
        Self::ScannedPdf,
        Self::Photo,
    ];

    /// The part of its text keys that names this source.
    pub fn key(self) -> &'static str {
        match self {
            Self::Spreadsheet => "spreadsheet",
            Self::ComputerPdf => "computer-pdf",
            Self::ScannedPdf => "scanned-pdf",
            Self::Photo => "photo",
        }
    }
}

/// `YYYY-MM-DD`, the date form the prompt asks for.
pub fn iso_day(day: WerdyDay) -> String {
    let (year, month, date) = day.date_parts();
    format!("{year:04}-{month:02}-{date:02}")
}

/// Fluent wraps each placeable in invisible direction marks. A prompt is
/// copied into another app, so it carries none.
fn strip_isolation(text: &str) -> String {
    text.chars()
        .filter(|ch| !matches!(ch, '\u{2068}' | '\u{2069}'))
        .collect()
}

/// Builds the prompt from its paragraphs, one blank line between each.
pub fn build_import_prompt(
    texts: &Texts,
    language: Language,
    source: ImportSource,
    names: &[String],
    first: WerdyDay,
    last: WerdyDay,
    decimals: bool,
) -> String {
    use fluent_bundle::FluentValue;
    let separator = texts.get(language, "import-prompt-name-separator", &[]);
    let deeds = names.join(&separator);
    let source_key = format!("import-prompt-source-{}", source.key());
    let paragraphs = [
        texts.get(language, "import-prompt-intro", &[]),
        texts.get(language, &source_key, &[]),
        texts.get(
            language,
            "import-prompt-deeds",
            &[("deeds", FluentValue::from(deeds))],
        ),
        texts.get(
            language,
            "import-prompt-days",
            &[
                ("first", FluentValue::from(iso_day(first))),
                ("last", FluentValue::from(iso_day(last))),
            ],
        ),
        texts.get(language, "import-prompt-dates", &[]),
        texts.get(
            language,
            if decimals {
                "import-prompt-lines-decimals"
            } else {
                "import-prompt-lines"
            },
            &[],
        ),
        texts.get(language, "import-prompt-wrap", &[]),
    ];
    strip_isolation(&paragraphs.join("\n\n"))
}

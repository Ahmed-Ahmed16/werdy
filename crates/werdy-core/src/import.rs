//! Reading an import of past history (#171, decision 0075). The user runs a
//! ready prompt in an AI chat of their own with their old record, and pastes
//! the answer here. This module reads that answer into a preview. It is pure:
//! the app shows the preview and saves only what the owner confirms.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use crate::{Amount, DeedId, Fraction, Mark, MarkEntry, WerdyDay};

/// The line that starts an import block, version 1.
pub const IMPORT_START: &str = "WERDY IMPORT 1";
/// The line that ends an import block.
pub const IMPORT_END: &str = "END";
/// The most text an import may hold.
pub const IMPORT_MAX_BYTES: usize = 1_000_000;
/// The most lines an import may hold.
pub const IMPORT_MAX_LINES: usize = 20_000;

/// One of the owner's deeds, as the import sees it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImportDeed {
    /// The deed.
    pub id: DeedId,
    /// Every name it goes by: Arabic, English or the text the owner typed.
    pub names: Vec<String>,
    /// The count goal, when the deed counts toward one.
    pub goal: Option<Amount>,
}

/// A value as the import writes it, before it meets a deed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImportValue {
    /// `done`, a tick.
    Done,
    /// `partial`.
    Partial,
    /// `missed`, a cross.
    Missed,
    /// A whole number.
    Number(u32),
    /// A number that is not whole, such as 20.5.
    Decimal(Amount),
    /// An empty box. It never counts.
    Blank,
}

/// Why a line could not be read.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum BadReason {
    /// The line does not have three fields split by `|`.
    NotThreeFields,
    /// The date is not a Gregorian `YYYY-MM-DD`.
    NoDate,
    /// The date is outside the days the window can fill.
    OutsideWindow,
    /// The deed name is empty.
    NoDeed,
    /// The value is not one werdy reads.
    UnknownValue,
    /// The same day and deed appear twice, under one name or two.
    Twice,
    /// `partial` on a deed with a count goal, which needs a number (0011).
    PartialOnCount,
    /// The deed is not due on that day, such as a Friday deed on a Tuesday.
    NotDue,
    /// A once a week deed already has a better mark that week, or an equal
    /// one on an earlier day.
    WeekTaken,
    /// The name belongs to two or more of the owner's deeds, so werdy can
    /// not tell which one the line means.
    SameName,
    /// A fraction for a deed whose unit takes whole numbers.
    NotWhole,
}

/// A line werdy could not read, with its number in the pasted text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BadLine {
    /// Line number in the pasted text, from 1.
    pub line: usize,
    /// The line as pasted.
    pub text: String,
    /// Why it was not read.
    pub reason: BadReason,
}

/// A mark the import would write.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImportFill {
    /// The deed.
    pub deed: DeedId,
    /// The day.
    pub day: WerdyDay,
    /// The mark.
    pub mark: Mark,
}

/// A day and deed where the import and werdy hold different marks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImportConflict {
    /// The deed.
    pub deed: DeedId,
    /// The day.
    pub day: WerdyDay,
    /// The mark already in werdy.
    pub mine: Mark,
    /// The mark the import holds.
    pub imported: Mark,
}

/// How a deed stands on a day an import line names, as `rule` tells it to
/// `read_import_daily`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ImportDay {
    /// The count goal the deed had that day, `None` for a yes or no deed.
    pub goal: Option<Amount>,
    /// Whether the deed was once a week that day. It then takes one mark a
    /// week, from the first line that reads.
    pub once_a_week: bool,
}

/// What reading an import found. Every number shown comes from here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportPreview {
    /// Whether the text held a start line at all.
    pub found_block: bool,
    /// Marks to write: matched deeds, no conflict, not blank.
    pub fills: Vec<ImportFill>,
    /// Days that get at least one mark.
    pub days: BTreeSet<WerdyDay>,
    /// Lines whose deed name matches no deed, by the name as first written,
    /// with how many lines carry it.
    pub unknown_names: BTreeMap<String, usize>,
    /// Marks that differ from one already in werdy.
    pub conflicts: Vec<ImportConflict>,
    /// Lines that could not be read.
    pub bad: Vec<BadLine>,
    /// Blank entries, which change nothing.
    pub blanks: usize,
    /// Unknown names that look like one of the owner's deeds (#501), by
    /// the name as first written.
    pub similar: BTreeMap<String, DeedId>,
    /// The largest number on an unknown name's lines, a hint for a count
    /// goal when the owner adds it as a deed (#501).
    pub unknown_numbers: BTreeMap<String, u32>,
    /// The largest number that is not whole on an unknown name's lines.
    pub unknown_decimals: BTreeMap<String, Amount>,
}

impl ImportPreview {
    /// The goal hint for an unknown name whose lines hold a fraction: its
    /// largest number. `None` when all its numbers are whole.
    pub fn fraction_goal(&self, name: &str) -> Option<Amount> {
        let largest = *self.unknown_decimals.get(name)?;
        let whole = self.unknown_numbers.get(name).copied().map(Amount::whole);
        Some(whole.map_or(largest, |whole| whole.max(largest)))
    }
}

/// Why a whole import was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImportRefused {
    /// More than `IMPORT_MAX_BYTES`.
    TooLarge,
    /// More than `IMPORT_MAX_LINES` lines.
    TooManyLines,
}

impl std::fmt::Display for ImportRefused {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::TooLarge => "the import is larger than 1 MB",
            Self::TooManyLines => "the import has more than 20,000 lines",
        })
    }
}

impl std::error::Error for ImportRefused {}

/// Reads pasted text into a preview. `first` and `end` bound the days the
/// window can fill (`end` itself is outside), and `due` says whether a deed
/// is due on a day. Each deed's count goal is its `goal`, the same on every
/// day; `read_import_daily` takes a goal for each day instead.
pub fn read_import(
    text: &str,
    deeds: &[ImportDeed],
    marks: &BTreeMap<(DeedId, WerdyDay), MarkEntry>,
    range: (WerdyDay, WerdyDay),
    due: &dyn Fn(DeedId, WerdyDay) -> bool,
) -> Result<ImportPreview, ImportRefused> {
    let goals: BTreeMap<DeedId, Option<Amount>> =
        deeds.iter().map(|deed| (deed.id, deed.goal)).collect();
    let rule = |id: DeedId, day: WerdyDay| {
        due(id, day).then(|| ImportDay {
            goal: goals.get(&id).copied().flatten(),
            once_a_week: false,
        })
    };
    read_import_daily(text, deeds, marks, range, &rule)
}

/// Reads like `read_import_daily`, but also reads amounts with up to two
/// decimal places (#530). `takes_fraction` says whether the count goal a deed
/// had on a day takes one; a fraction for a goal that does not is a bad line.
pub fn read_import_amounts(
    text: &str,
    deeds: &[ImportDeed],
    marks: &BTreeMap<(DeedId, WerdyDay), MarkEntry>,
    range: (WerdyDay, WerdyDay),
    rule: &dyn Fn(DeedId, WerdyDay) -> Option<ImportDay>,
    takes_fraction: &dyn Fn(DeedId, WerdyDay) -> bool,
) -> Result<ImportPreview, ImportRefused> {
    read_lines(text, deeds, marks, range, rule, Some(takes_fraction))
}

/// Reads pasted text into a preview, like `read_import`, but asks `rule` how
/// each deed stands on each day: `None` when the deed is not on the sheet
/// that day, otherwise its goal and schedule that day. A goal changed later never changes what an old day meant.
pub fn read_import_daily(
    text: &str,
    deeds: &[ImportDeed],
    marks: &BTreeMap<(DeedId, WerdyDay), MarkEntry>,
    range: (WerdyDay, WerdyDay),
    rule: &dyn Fn(DeedId, WerdyDay) -> Option<ImportDay>,
) -> Result<ImportPreview, ImportRefused> {
    read_lines(text, deeds, marks, range, rule, None)
}

/// The reading behind `read_import_daily` and `read_import_amounts`. Without
/// `takes_fraction` only whole numbers are read.
fn read_lines(
    text: &str,
    deeds: &[ImportDeed],
    marks: &BTreeMap<(DeedId, WerdyDay), MarkEntry>,
    (first, end): (WerdyDay, WerdyDay),
    rule: &dyn Fn(DeedId, WerdyDay) -> Option<ImportDay>,
    takes_fraction: Option<&dyn Fn(DeedId, WerdyDay) -> bool>,
) -> Result<ImportPreview, ImportRefused> {
    if text.len() > IMPORT_MAX_BYTES {
        return Err(ImportRefused::TooLarge);
    }
    if text.lines().count() > IMPORT_MAX_LINES {
        return Err(ImportRefused::TooManyLines);
    }
    let index = NameIndex::new(deeds);
    let mut preview = ImportPreview::default();
    let mut seen_names: BTreeSet<(String, WerdyDay)> = BTreeSet::new();
    let mut seen_deeds: BTreeSet<(DeedId, WerdyDay)> = BTreeSet::new();
    let mut spellings: BTreeMap<String, String> = BTreeMap::new();
    // The best mark so far for each once a week deed in each week, by the
    // Saturday that starts the week.
    let mut week_best: BTreeMap<(DeedId, i64), WeekPick> = BTreeMap::new();
    let mut inside = false;
    for (number, raw) in text.lines().enumerate() {
        // Replies from AI chats often carry invisible direction marks
        // around Arabic words. They are dropped before the line is read.
        let cleaned: String = raw.chars().filter(|ch| !is_format_mark(*ch)).collect();
        let line = cleaned.trim();
        if !inside {
            inside = line.eq_ignore_ascii_case(IMPORT_START);
            preview.found_block |= inside;
            continue;
        }
        if line.eq_ignore_ascii_case(IMPORT_END) {
            inside = false;
            continue;
        }
        if line.is_empty() || line.starts_with("```") {
            continue;
        }
        let bad = |reason| BadLine {
            line: number + 1,
            text: raw.trim().to_owned(),
            reason,
        };
        // The date comes before the first `|` and the value after the last,
        // so a deed name that holds a `|` itself still reads.
        let Some((date, name, value)) = line.split_once('|').and_then(|(date, rest)| {
            rest.rsplit_once('|')
                .map(|(name, value)| (date, name, value))
        }) else {
            preview.bad.push(bad(BadReason::NotThreeFields));
            continue;
        };
        let (date, name, value) = (date.trim(), name.trim(), value.trim());
        let Some(day) = parse_date(date) else {
            preview.bad.push(bad(BadReason::NoDate));
            continue;
        };
        if day < first || day >= end {
            preview.bad.push(bad(BadReason::OutsideWindow));
            continue;
        }
        if name.is_empty() {
            preview.bad.push(bad(BadReason::NoDeed));
            continue;
        }
        let Some(value) = parse_value(value, takes_fraction.is_some()) else {
            preview.bad.push(bad(BadReason::UnknownValue));
            continue;
        };
        // A blank changes nothing, whatever name it is under, so it is only
        // counted and never takes a name and day from a later line.
        if value == ImportValue::Blank {
            preview.blanks += 1;
            continue;
        }
        let deed = match index.find(name) {
            Found::One(deed) => deed,
            Found::Several => {
                preview.bad.push(bad(BadReason::SameName));
                continue;
            }
            Found::None => {
                let normal = normalise_name(name);
                if !seen_names.insert((normal.clone(), day)) {
                    preview.bad.push(bad(BadReason::Twice));
                } else {
                    // The spelling a name was first written with, so `Witr`
                    // and `witr` are one unknown name.
                    let key = spellings
                        .entry(normal)
                        .or_insert_with(|| (*name).to_owned())
                        .clone();
                    *preview.unknown_names.entry(key.clone()).or_default() += 1;
                    if let ImportValue::Number(number) = value {
                        let most = preview.unknown_numbers.entry(key).or_default();
                        *most = (*most).max(number);
                    } else if let ImportValue::Decimal(amount) = value {
                        let most = preview.unknown_decimals.entry(key).or_insert(amount);
                        *most = (*most).max(amount);
                    }
                }
                continue;
            }
        };
        let Some(on_day) = rule(deed.id, day) else {
            preview.bad.push(bad(BadReason::NotDue));
            continue;
        };
        if matches!(value, ImportValue::Decimal(_))
            && on_day.goal.is_some()
            && takes_fraction.is_some_and(|takes| !takes(deed.id, day))
        {
            preview.bad.push(bad(BadReason::NotWhole));
            continue;
        }
        let Some(mark) = convert(value, on_day.goal) else {
            preview.bad.push(bad(BadReason::PartialOnCount));
            continue;
        };
        // Only a line that reads takes its deed and day, so a refused or
        // blank line never keeps a later good one out.
        if !seen_deeds.insert((deed.id, day)) {
            preview.bad.push(bad(BadReason::Twice));
            continue;
        }
        if on_day.once_a_week {
            // A once a week deed takes one mark a week: the best one, in
            // whatever order the lines come, and the earlier day on a tie.
            let week = day.days_since_unix_epoch() - day.days_since_saturday();
            let worth = mark_worth(mark, on_day.goal);
            let line = bad(BadReason::WeekTaken);
            match week_best.entry((deed.id, week)) {
                Entry::Vacant(slot) => {
                    slot.insert(WeekPick {
                        day,
                        mark,
                        worth,
                        line,
                    });
                }
                Entry::Occupied(mut slot) => {
                    let best = slot.get_mut();
                    let wins = worth > best.worth || (worth == best.worth && day < best.day);
                    if wins {
                        let beaten = std::mem::replace(
                            best,
                            WeekPick {
                                day,
                                mark,
                                worth,
                                line,
                            },
                        );
                        preview.bad.push(beaten.line);
                    } else {
                        preview.bad.push(line);
                    }
                }
            }
            continue;
        }
        place(&mut preview, marks, deed.id, day, mark);
    }
    for ((deed, _), pick) in week_best {
        place(&mut preview, marks, deed, pick.day, pick.mark);
    }
    preview.bad.sort_by_key(|bad| bad.line);
    for name in preview.unknown_names.keys() {
        if let Some(id) = similar_deed(name, deeds) {
            preview.similar.insert(name.clone(), id);
        }
    }
    Ok(preview)
}

/// The mark a once a week deed keeps for a week so far, with the line it
/// came from, which becomes a bad line if a better one comes.
struct WeekPick {
    day: WerdyDay,
    mark: Mark,
    worth: Fraction,
    line: BadLine,
}

/// What a mark is worth for a deed with this goal, from 0 to 1, to pick a
/// once a week deed's best line in a week. Exact, so two close counts
/// never round to the same worth.
fn mark_worth(mark: Mark, goal: Option<Amount>) -> Fraction {
    match (mark, goal) {
        (Mark::Done, _) | (Mark::Count(_), None) => Fraction::ONE,
        (Mark::Partial(fraction), _) => fraction,
        (Mark::Missed | Mark::Count(Amount::ZERO), _) => Fraction::ZERO,
        (Mark::Count(count), Some(goal)) => Fraction::from_ratio(
            u128::from(count.min(goal).hundredths()),
            u128::from(goal.hundredths().max(1)),
        )
        .unwrap_or(Fraction::ZERO),
    }
}

/// Whether a mark is worth nothing: missed, or a count of 0.
fn is_zero(mark: Mark) -> bool {
    matches!(mark, Mark::Missed | Mark::Count(Amount::ZERO))
}

/// Adds a read mark to the preview: a fill, a conflict with the owner's
/// mark, or nothing when the two already agree.
fn place(
    preview: &mut ImportPreview,
    marks: &BTreeMap<(DeedId, WerdyDay), MarkEntry>,
    deed: DeedId,
    day: WerdyDay,
    mark: Mark,
) {
    match marks.get(&(deed, day)) {
        // A typed 0 and a missed are both worth nothing, so they agree.
        Some(entry) if entry.mark == mark || (is_zero(entry.mark) && is_zero(mark)) => {}
        Some(entry) => preview.conflicts.push(ImportConflict {
            deed,
            day,
            mine: entry.mark,
            imported: mark,
        }),
        None => {
            preview.days.insert(day);
            preview.fills.push(ImportFill { deed, day, mark });
        }
    }
}

/// The longest unknown name, in letters, that is compared with deed names.
const SIMILAR_MAX_CHARS: usize = 100;

/// The deed an unknown name most likely means (#501): the closest name after
/// [`normalise_name`], when it differs by a small typo (one letter in five,
/// at least one) or one name holds the other as whole words. `None` when
/// nothing is that close, or when two deeds are equally close.
pub fn similar_deed(name: &str, deeds: &[ImportDeed]) -> Option<DeedId> {
    let wanted = normalise_name(name);
    let length = wanted.chars().count();
    // A name this long is a note, not a deed name, and comparing it letter
    // by letter would freeze the page.
    if !(3..=SIMILAR_MAX_CHARS).contains(&length) {
        return None;
    }
    let mut best: Option<(usize, DeedId)> = None;
    let mut tie = false;
    for deed in deeds {
        let closest = deed
            .names
            .iter()
            .filter_map(|known| {
                let known = normalise_name(known);
                let known_length = known.chars().count();
                let limit = (length.max(known_length) / 5).max(1);
                // Two names that differ in length by more than the limit can
                // never be within it, so the letter by letter count is skipped.
                let close = length.abs_diff(known_length) <= limit;
                let distance = close.then(|| edit_distance(&wanted, &known));
                if let Some(distance) = distance.filter(|distance| *distance <= limit) {
                    Some(distance)
                } else if holds_words(&wanted, &known) || holds_words(&known, &wanted) {
                    Some(limit + 1)
                } else {
                    None
                }
            })
            .min();
        let Some(distance) = closest else { continue };
        match best {
            Some((current, id)) if distance == current && id != deed.id => tie = true,
            Some((current, _)) if distance >= current => {}
            _ => {
                best = Some((distance, deed.id));
                tie = false;
            }
        }
    }
    if tie { None } else { best.map(|(_, id)| id) }
}

/// Whether `outer` holds every word of `inner`, in order, as whole words,
/// and `inner` has at least three letters.
fn holds_words(outer: &str, inner: &str) -> bool {
    inner.chars().count() >= 3
        && outer != inner
        && outer
            .split(' ')
            .collect::<Vec<_>>()
            .windows(inner.split(' ').count())
            .any(|window| window.join(" ") == inner)
}

/// Letters to add, remove or change to turn one text into the other.
fn edit_distance(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (i, a) in left.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, b) in right.iter().enumerate() {
            let current = row[j + 1];
            row[j + 1] = if a == *b {
                previous
            } else {
                1 + previous.min(row[j]).min(current)
            };
            previous = current;
        }
    }
    row[right.len()]
}

/// Turns an import value into a mark for a deed with this goal (owner, Q7).
/// `None` for a blank, and for `partial` on a deed with a count goal.
pub fn convert(value: ImportValue, goal: Option<Amount>) -> Option<Mark> {
    match (value, goal) {
        (ImportValue::Blank, _) => None,
        (ImportValue::Missed | ImportValue::Number(0), _) => Some(Mark::Missed),
        (ImportValue::Done, None) | (ImportValue::Number(_), None) => Some(Mark::Done),
        (ImportValue::Partial, None) => Some(Mark::partial_without_target()),
        (ImportValue::Partial, Some(_)) => None,
        (ImportValue::Done, Some(goal)) => Some(Mark::Count(goal)),
        (ImportValue::Number(count), Some(_)) => Some(Mark::Count(Amount::whole(count))),
        // Never 0, since 0 is whole, so a yes or no deed reads it as done.
        (ImportValue::Decimal(_), None) => Some(Mark::Done),
        (ImportValue::Decimal(amount), Some(_)) => Some(Mark::Count(amount)),
    }
}

/// A name as matching compares it: trimmed, inner spaces collapsed, lower
/// case, Arabic diacritics and kashida removed, and the letter forms people
/// swap read as one.
pub fn normalise_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut space = false;
    for ch in name.trim().chars().flat_map(char::to_lowercase) {
        let ch = match ch {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            'ؤ' => 'و',
            'ئ' => 'ي',
            // Diacritics, the dagger alef and kashida.
            '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' => continue,
            ch if is_format_mark(ch) => continue,
            _ => ch,
        };
        if ch.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(ch);
    }
    out
}

/// What a name finds among the owner's deeds.
enum Found<'a> {
    /// No deed goes by it.
    None,
    /// Exactly one deed goes by it, under one name or more.
    One(&'a ImportDeed),
    /// Two or more deeds go by it, so the line is left out for review.
    Several,
}

struct NameIndex<'a> {
    by_name: BTreeMap<String, &'a ImportDeed>,
    shared: BTreeSet<String>,
}

impl<'a> NameIndex<'a> {
    fn new(deeds: &'a [ImportDeed]) -> Self {
        let mut by_name: BTreeMap<String, &'a ImportDeed> = BTreeMap::new();
        let mut shared = BTreeSet::new();
        for deed in deeds {
            for name in &deed.names {
                let key = normalise_name(name);
                match by_name.get(&key) {
                    Some(other) if other.id != deed.id => {
                        shared.insert(key);
                    }
                    Some(_) => {}
                    None => {
                        by_name.insert(key, deed);
                    }
                }
            }
        }
        Self { by_name, shared }
    }

    fn find(&self, name: &str) -> Found<'a> {
        let key = normalise_name(name);
        if self.shared.contains(&key) {
            return Found::Several;
        }
        self.by_name
            .get(&key)
            .map_or(Found::None, |deed| Found::One(deed))
    }
}

/// Reads `YYYY-MM-DD`, with Arabic or Persian digits too.
fn parse_date(text: &str) -> Option<WerdyDay> {
    let digits = western_digits(text);
    let mut parts = digits.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    WerdyDay::new(year, month, day).ok()
}

/// Invisible marks that set text direction or join letters, which a reply
/// can carry without the owner seeing them.
fn is_format_mark(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

fn parse_value(text: &str, decimals: bool) -> Option<ImportValue> {
    let value = western_digits(text).to_lowercase();
    match value.as_str() {
        "" => Some(ImportValue::Blank),
        "done" => Some(ImportValue::Done),
        "partial" => Some(ImportValue::Partial),
        "missed" => Some(ImportValue::Missed),
        // Digits only, as the sheet's count box takes them: no sign.
        number if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) => {
            number.parse().ok().map(ImportValue::Number)
        }
        number if decimals => Amount::parse(number).map(|amount| {
            let whole = amount.as_whole().map(ImportValue::Number);
            whole.unwrap_or(ImportValue::Decimal(amount))
        }),
        _ => None,
    }
}

fn western_digits(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (ch as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (ch as u32 - 0x06F0) as u8),
            _ => ch,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Amount, Fraction, Mark, mark_worth};

    #[test]
    fn a_count_of_zero_with_no_goal_is_worth_one() {
        // Today's behaviour, kept. An import never writes such a count, since
        // `convert` reads 0 as missed.
        assert_eq!(mark_worth(Mark::Count(Amount::ZERO), None), Fraction::ONE);
    }
}

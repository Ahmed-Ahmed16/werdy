//! Importing marks from a spreadsheet (issue 171).
//!
//! A person fills the werdy template, or any sheet in its shape, in Excel or
//! Google Sheets: the first column holds dates, each other column is one
//! deed, named in its header as werdy names it, and each cell says how the
//! deed went that day. werdy reads it as CSV, or as an Excel workbook
//! (`.xlsx`, first sheet), and plans the marks before anything is written.
//!
//! Rules, so nothing a person already logged moves:
//! * A square that already has a mark keeps it. The file never overwrites.
//! * A mark lands only on a day the deed is on the sheet, up to today.
//! * Every cell the file can not read is counted and named, never guessed.
//!
//! Imported marks are entered today, so a past day shows the "added later"
//! sign (decision 0021), and they score through the same functions as a tap.

use std::collections::{BTreeMap, BTreeSet};

use werdy_core::{DeedId, Fraction, Mark, WerdyDay};
use werdy_store::OwnerData;

/// The largest file read, so a wrong pick never freezes the phone.
pub const MAX_IMPORT_BYTES: usize = 2 * 1024 * 1024;

/// How many bad cells the preview names one by one.
const NAMED_PROBLEMS: usize = 5;

/// One cell as read from the file.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    Number(f64),
    /// A date cell of a workbook.
    Date(WerdyDay),
}

/// Why a file can not be read at all.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ImportError {
    /// Larger than `MAX_IMPORT_BYTES`.
    TooLarge,
    /// Not text, not a workbook, or a workbook with no sheet.
    Unreadable,
    /// No row under the header, or no column besides the dates.
    NoData,
    /// No header names a deed of this person.
    NoKnownDeeds,
}

/// A cell the plan skipped, by its place in the file: row and column count
/// from one, as a spreadsheet shows them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Problem {
    pub row: usize,
    pub column: usize,
    pub kind: ProblemKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProblemKind {
    /// The first cell of the row is not a date werdy reads.
    BadDate,
    /// The cell is not a mark werdy reads for this deed.
    BadMark,
    /// The day is after today.
    Future,
}

/// What an import would do, shown before anything is written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportPlan {
    /// New marks, in file order.
    pub marks: Vec<(DeedId, WerdyDay, Mark)>,
    /// Squares that already had a mark and keep it.
    pub kept: usize,
    /// Marks for a day the deed is not on the sheet.
    pub not_on_sheet: usize,
    /// Headers that name no deed, or more than one.
    pub unknown_columns: Vec<String>,
    /// How many cells were skipped as problems.
    pub problem_count: usize,
    /// The first few problems, for the preview.
    pub problems: Vec<Problem>,
}

/// Reads a file the person picked: a workbook when it starts like one,
/// otherwise text as CSV.
///
/// # Errors
/// `TooLarge` or `Unreadable`.
pub fn read_table(bytes: &[u8]) -> Result<Vec<Vec<Cell>>, ImportError> {
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(ImportError::TooLarge);
    }
    // A .xlsx file is a zip archive, which starts with "PK".
    if bytes.starts_with(b"PK") {
        return read_xlsx(bytes);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::Unreadable)?;
    Ok(parse_csv(text))
}

/// Parses CSV text: commas or semicolons (whichever the header uses more),
/// quoted fields with doubled quotes, and any line ending. A byte order mark,
/// which Excel writes, is dropped.
pub fn parse_csv(text: &str) -> Vec<Vec<Cell>> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let header = text.lines().next().unwrap_or_default();
    let separator = if header.matches(';').count() > header.matches(',').count() {
        ';'
    } else {
        ','
    };
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            c if c == separator => row.push(text_cell(std::mem::take(&mut field))),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(text_cell(std::mem::take(&mut field)));
                rows.push(std::mem::take(&mut row));
            }
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(text_cell(field));
        rows.push(row);
    }
    rows.retain(|row| row.iter().any(|cell| *cell != Cell::Empty));
    rows
}

fn text_cell(text: String) -> Cell {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        Cell::Empty
    } else {
        Cell::Text(trimmed.to_owned())
    }
}

/// Reads the first sheet of an Excel workbook.
fn read_xlsx(bytes: &[u8]) -> Result<Vec<Vec<Cell>>, ImportError> {
    use calamine::{Data, Reader, Xlsx};

    let mut workbook: Xlsx<_> =
        Xlsx::new(std::io::Cursor::new(bytes)).map_err(|_| ImportError::Unreadable)?;
    let range = workbook
        .worksheet_range_at(0)
        .ok_or(ImportError::Unreadable)?
        .map_err(|_| ImportError::Unreadable)?;
    let rows = range
        .rows()
        .map(|row| {
            row.iter()
                .map(|cell| match cell {
                    Data::Empty | Data::Error(_) => Cell::Empty,
                    Data::String(text) => text_cell(text.clone()),
                    Data::Float(value) => Cell::Number(*value),
                    Data::Int(value) => Cell::Number(*value as f64),
                    Data::Bool(value) => Cell::Number(f64::from(u8::from(*value))),
                    Data::DateTime(date) => {
                        excel_date(date.as_f64()).map_or(Cell::Empty, Cell::Date)
                    }
                    Data::DateTimeIso(text) | Data::DurationIso(text) => text_cell(text.clone()),
                })
                .collect::<Vec<_>>()
        })
        .filter(|row| row.iter().any(|cell| *cell != Cell::Empty))
        .collect();
    Ok(rows)
}

/// An Excel date serial (days since 1899-12-30, the 1900 date system) as a
/// werdy day. The time of day is dropped.
fn excel_date(serial: f64) -> Option<WerdyDay> {
    if !serial.is_finite() || serial < 1.0 {
        return None;
    }
    // 1899-12-30 is 25569 days before 1970-01-01.
    let days = serial.floor() as i64 - 25_569;
    WerdyDay::from_unix_days(days).ok()
}

/// Reads a day in the first column: a workbook date, `2026-12-06`, or
/// `2026/12/06`. Day first or month first dates are refused, since `6/12`
/// means June to some and December to others.
pub fn parse_day(cell: &Cell) -> Option<WerdyDay> {
    match cell {
        Cell::Date(day) => Some(*day),
        Cell::Number(serial) => excel_date(*serial),
        Cell::Text(text) => {
            let text = western_digits(text);
            let date = text.split(['T', ' ']).next()?;
            let mut parts = date.split(['-', '/']);
            let year = parts.next()?.parse::<i32>().ok()?;
            let month = parts.next()?.parse::<u8>().ok()?;
            let day = parts.next()?.parse::<u8>().ok()?;
            if parts.next().is_some() || !(1000..=9999).contains(&year) {
                return None;
            }
            WerdyDay::new(year, month, day).ok()
        }
        Cell::Empty => None,
    }
}

/// Arabic Indic and Eastern Arabic digits read as Western ones.
fn western_digits(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            _ => c,
        })
        .collect()
}

/// What a deed accepts as a mark.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MarkRules {
    /// The deed counts toward a target, so a whole number is a count.
    pub counted: bool,
    /// Congregation deeds take done or missed only.
    pub binary: bool,
}

/// Reads one cell as a mark, in English or Arabic, as a word or a glyph.
/// `None` for a cell werdy does not read.
pub fn parse_mark(cell: &Cell, rules: MarkRules) -> Option<Mark> {
    let text = match cell {
        Cell::Text(text) => western_digits(text).trim().to_lowercase(),
        Cell::Number(value) => format!("{value}"),
        Cell::Empty | Cell::Date(_) => return None,
    };
    let word = match text.as_str() {
        "done" | "yes" | "\u{2713}" | "\u{2714}" | "تم" | "نعم" => Some(Mark::Done),
        "missed" | "no" | "\u{2717}" | "\u{2718}" | "فات" | "لا" => Some(Mark::Missed),
        "partial" | "half" | "\u{00BD}" | "جزئي" | "جزئيا" | "نصف" => {
            (!rules.binary && !rules.counted).then_some(Mark::Partial(Fraction::HALF))
        }
        _ => None,
    };
    if word.is_some() {
        return word;
    }
    if rules.counted {
        let number: f64 = text.parse().ok()?;
        if number.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&number) {
            return Some(Mark::Count(number as u32));
        }
    }
    None
}

/// Folds a header or a deed name so that case and spacing do not matter.
pub fn fold_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// A deed and every name a header may call it by.
#[derive(Clone, Debug, PartialEq)]
pub struct DeedNames {
    pub id: DeedId,
    pub names: Vec<String>,
    pub rules: MarkRules,
}

/// Plans an import of `table` (header first) into `owner`'s records.
///
/// # Errors
/// `NoData` without rows or deed columns, `NoKnownDeeds` when no header
/// names a deed.
pub fn plan_import(
    table: &[Vec<Cell>],
    owner: &OwnerData,
    deeds: &[DeedNames],
    today: WerdyDay,
) -> Result<ImportPlan, ImportError> {
    let (header, rows) = table.split_first().ok_or(ImportError::NoData)?;
    if rows.is_empty() || header.len() < 2 {
        return Err(ImportError::NoData);
    }
    // Each folded name, and the deeds that carry it.
    let mut by_name: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for (index, deed) in deeds.iter().enumerate() {
        for name in &deed.names {
            by_name.entry(fold_name(name)).or_default().insert(index);
        }
    }
    let mut plan = ImportPlan::default();
    let mut columns: Vec<(usize, &DeedNames)> = Vec::new();
    let mut seen = BTreeSet::new();
    for (column, cell) in header.iter().enumerate().skip(1) {
        let title = match cell {
            Cell::Text(text) => text.clone(),
            Cell::Number(value) => format!("{value}"),
            Cell::Empty | Cell::Date(_) => continue,
        };
        match by_name.get(&fold_name(&title)) {
            Some(found) if found.len() == 1 => {
                let index = *found.first().unwrap_or(&0);
                if seen.insert(index) {
                    columns.push((column, &deeds[index]));
                } else {
                    plan.unknown_columns.push(title);
                }
            }
            _ => plan.unknown_columns.push(title),
        }
    }
    if columns.is_empty() {
        return Err(ImportError::NoKnownDeeds);
    }
    let records = owner.records();
    let mut planned = BTreeSet::new();
    for (row_index, row) in rows.iter().enumerate() {
        let row_number = row_index + 2;
        let Some(day) = row.first().and_then(parse_day) else {
            plan.problem(row_number, 1, ProblemKind::BadDate);
            continue;
        };
        for &(column, deed) in &columns {
            let cell = row.get(column).unwrap_or(&Cell::Empty);
            if *cell == Cell::Empty {
                continue;
            }
            let Some(mark) = parse_mark(cell, deed.rules) else {
                plan.problem(row_number, column + 1, ProblemKind::BadMark);
                continue;
            };
            if day > today {
                plan.problem(row_number, column + 1, ProblemKind::Future);
                continue;
            }
            if owner.marks.contains_key(&(deed.id, day)) || planned.contains(&(deed.id, day)) {
                plan.kept += 1;
                continue;
            }
            let on_sheet = owner
                .deeds
                .iter()
                .find(|candidate| candidate.id == deed.id)
                .is_some_and(|candidate| {
                    candidate
                        .status_on(day, &records.calendar, records.marks)
                        .is_on_sheet()
                });
            if !on_sheet {
                plan.not_on_sheet += 1;
                continue;
            }
            planned.insert((deed.id, day));
            plan.marks.push((deed.id, day, mark));
        }
    }
    Ok(plan)
}

impl ImportPlan {
    fn problem(&mut self, row: usize, column: usize, kind: ProblemKind) {
        self.problem_count += 1;
        if self.problems.len() < NAMED_PROBLEMS {
            self.problems.push(Problem { row, column, kind });
        }
    }
}

/// The spreadsheet letter of a column counted from one: A, B, ..., Z, AA.
pub fn column_letter(mut column: usize) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        let rest = (column - 1) % 26;
        letters.push(char::from(b'A' + rest as u8));
        column = (column - 1) / 26;
    }
    letters.iter().rev().collect()
}

/// Writes a CSV row, quoting fields that need it.
pub fn csv_row(fields: &[String]) -> String {
    fields
        .iter()
        .map(|field| {
            if field.contains([',', '"', '\n', '\r', ';']) {
                format!("\"{}\"", field.replace('"', "\"\""))
            } else {
                field.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// The word the template writes for a mark, which `parse_mark` reads back.
pub fn mark_word(mark: Mark, arabic: bool) -> String {
    match (mark, arabic) {
        (Mark::Done, false) => "done".to_owned(),
        (Mark::Done, true) => "تم".to_owned(),
        (Mark::Missed, false) => "missed".to_owned(),
        (Mark::Missed, true) => "فات".to_owned(),
        (Mark::Count(count), _) => count.to_string(),
        (Mark::Partial(_), false) => "partial".to_owned(),
        (Mark::Partial(_), true) => "جزئي".to_owned(),
    }
}

/// The template: a date column, then one column per deed named as werdy
/// shows it, and a row per day of `days` with the marks already logged.
/// Read back through `plan_import`, it adds nothing, since every square it
/// fills is already marked.
pub fn template_csv(
    owner: &OwnerData,
    deeds: &[(DeedId, String)],
    days: &[WerdyDay],
    date_title: &str,
    arabic: bool,
) -> String {
    let mut lines = Vec::with_capacity(days.len() + 1);
    let header: Vec<String> = std::iter::once(date_title.to_owned())
        .chain(deeds.iter().map(|(_, name)| name.clone()))
        .collect();
    lines.push(csv_row(&header));
    for &day in days {
        let (year, month, date) = day.date_parts();
        let row: Vec<String> = std::iter::once(format!("{year:04}-{month:02}-{date:02}"))
            .chain(deeds.iter().map(|(id, _)| {
                owner
                    .marks
                    .get(&(*id, day))
                    .map(|entry| mark_word(entry.mark, arabic))
                    .unwrap_or_default()
            }))
            .collect();
        lines.push(csv_row(&row));
    }
    // A byte order mark tells Excel the file is UTF-8, so Arabic reads right.
    format!("\u{FEFF}{}\r\n", lines.join("\r\n"))
}

#[cfg(test)]
mod tests {
    use werdy_core::{CategoryKey, Deed, DeedRule, MarkEntry, Schedule, SlotKey, Target};

    use super::*;

    fn day(d: u8) -> WerdyDay {
        WerdyDay::new(2026, 12, d).expect("valid day")
    }

    fn text(value: &str) -> Cell {
        Cell::Text(value.to_owned())
    }

    const PLAIN: MarkRules = MarkRules {
        counted: false,
        binary: false,
    };

    fn owner() -> OwnerData {
        let mut owner = OwnerData::default();
        let rule = |target: Option<Target>| DeedRule {
            schedule: Schedule::EveryDay,
            target,
            category: CategoryKey::new("worship"),
            slot: SlotKey::new("fajr"),
        };
        owner.deeds = vec![
            Deed::new(DeedId(1), day(1), rule(None)),
            Deed::new(
                DeedId(2),
                day(1),
                rule(Some(Target::new(10, "pages").expect("target"))),
            ),
        ];
        owner
    }

    fn names() -> Vec<DeedNames> {
        vec![
            DeedNames {
                id: DeedId(1),
                names: vec!["Fajr on time".into(), "الفجر في وقتها".into()],
                rules: PLAIN,
            },
            DeedNames {
                id: DeedId(2),
                names: vec!["Quran pages".into()],
                rules: MarkRules {
                    counted: true,
                    binary: false,
                },
            },
        ]
    }

    #[test]
    fn csv_reads_quotes_separators_and_line_endings() {
        let rows = parse_csv(
            "\u{FEFF}date,\"Fajr, on time\",x\r\n2026-12-01,done,\"say \"\"hi\"\"\"\n\n2026-12-02,,\r\n",
        );
        assert_eq!(
            rows,
            vec![
                vec![text("date"), text("Fajr, on time"), text("x")],
                vec![text("2026-12-01"), text("done"), text("say \"hi\"")],
                vec![text("2026-12-02"), Cell::Empty, Cell::Empty],
            ]
        );
        let semicolons = parse_csv("date;a\n2026-12-01;done");
        assert_eq!(semicolons[1], vec![text("2026-12-01"), text("done")]);
    }

    #[test]
    fn days_are_iso_or_workbook_dates_only() {
        assert_eq!(parse_day(&text("2026-12-06")), Some(day(6)));
        assert_eq!(parse_day(&text("2026/12/06")), Some(day(6)));
        assert_eq!(parse_day(&text("٢٠٢٦-١٢-٠٦")), Some(day(6)));
        assert_eq!(parse_day(&text("2026-12-06T10:00")), Some(day(6)));
        assert_eq!(parse_day(&Cell::Date(day(6))), Some(day(6)));
        // 46362 is 2026-12-06 in Excel's 1900 date system.
        assert_eq!(parse_day(&Cell::Number(46_362.0)), Some(day(6)));
        assert_eq!(parse_day(&text("06/12/2026")), None);
        assert_eq!(parse_day(&text("2026-13-01")), None);
        assert_eq!(parse_day(&text("tomorrow")), None);
    }

    #[test]
    fn marks_read_in_both_languages_and_follow_the_deed() {
        assert_eq!(parse_mark(&text("Done"), PLAIN), Some(Mark::Done));
        assert_eq!(parse_mark(&text("تم"), PLAIN), Some(Mark::Done));
        assert_eq!(parse_mark(&text("✓"), PLAIN), Some(Mark::Done));
        assert_eq!(parse_mark(&text("فات"), PLAIN), Some(Mark::Missed));
        assert_eq!(
            parse_mark(&text("½"), PLAIN),
            Some(Mark::Partial(Fraction::HALF))
        );
        let binary = MarkRules {
            counted: false,
            binary: true,
        };
        assert_eq!(parse_mark(&text("partial"), binary), None);
        assert_eq!(parse_mark(&text("done"), binary), Some(Mark::Done));
        let counted = MarkRules {
            counted: true,
            binary: false,
        };
        assert_eq!(parse_mark(&text("7"), counted), Some(Mark::Count(7)));
        assert_eq!(parse_mark(&text("٧"), counted), Some(Mark::Count(7)));
        assert_eq!(
            parse_mark(&Cell::Number(12.0), counted),
            Some(Mark::Count(12))
        );
        assert_eq!(parse_mark(&text("2.5"), counted), None);
        assert_eq!(parse_mark(&text("-1"), counted), None);
        assert_eq!(parse_mark(&text("partial"), counted), None);
        assert_eq!(parse_mark(&text("7"), PLAIN), None);
        assert_eq!(parse_mark(&text("maybe"), PLAIN), None);
    }

    #[test]
    fn a_plan_adds_new_marks_and_never_overwrites() -> Result<(), ImportError> {
        let mut owner = owner();
        owner
            .marks
            .insert((DeedId(1), day(2)), MarkEntry::new(Mark::Missed, day(2)));
        let table = parse_csv(
            "Date,  fajr ON time ,Quran pages\n2026-12-01,done,10\n2026-12-02,done,3\n2026-12-03,,\n",
        );
        let plan = plan_import(&table, &owner, &names(), day(12))?;
        assert_eq!(
            plan.marks,
            vec![
                (DeedId(1), day(1), Mark::Done),
                (DeedId(2), day(1), Mark::Count(10)),
                (DeedId(2), day(2), Mark::Count(3)),
            ]
        );
        assert_eq!(plan.kept, 1);
        assert_eq!(plan.problem_count, 0);
        Ok(())
    }

    #[test]
    fn a_plan_names_what_it_skips() -> Result<(), ImportError> {
        let table = parse_csv(
            "date,Fajr on time,Tahajjud,الفجر في وقتها\n\
             yesterday,done\n\
             2026-11-20,done\n\
             2026-12-20,done\n\
             2026-12-04,maybe\n\
             2026-12-05,done\n\
             2026-12-05,missed\n",
        );
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(plan.marks, vec![(DeedId(1), day(5), Mark::Done)]);
        // Tahajjud is no deed; the Arabic header repeats a deed already read.
        assert_eq!(plan.unknown_columns, ["Tahajjud", "الفجر في وقتها"]);
        // Before the deed existed.
        assert_eq!(plan.not_on_sheet, 1);
        // The same square twice in the file keeps the first.
        assert_eq!(plan.kept, 1);
        assert_eq!(plan.problem_count, 3);
        assert_eq!(
            plan.problems,
            vec![
                Problem {
                    row: 2,
                    column: 1,
                    kind: ProblemKind::BadDate
                },
                Problem {
                    row: 4,
                    column: 2,
                    kind: ProblemKind::Future
                },
                Problem {
                    row: 5,
                    column: 2,
                    kind: ProblemKind::BadMark
                },
            ]
        );
        Ok(())
    }

    #[test]
    fn a_plan_needs_rows_and_a_known_deed() {
        let owner = owner();
        assert_eq!(
            plan_import(&parse_csv("date,Fajr on time\n"), &owner, &names(), day(12)),
            Err(ImportError::NoData)
        );
        assert_eq!(
            plan_import(
                &parse_csv("date,Walk\n2026-12-01,done"),
                &owner,
                &names(),
                day(12)
            ),
            Err(ImportError::NoKnownDeeds)
        );
        assert_eq!(
            plan_import(&[], &owner, &names(), day(12)),
            Err(ImportError::NoData)
        );
    }

    #[test]
    fn a_name_two_deeds_share_is_not_guessed() -> Result<(), ImportError> {
        let mut deeds = names();
        deeds[1].names.push("Fajr on time".into());
        let table = parse_csv("date,Fajr on time,Quran pages\n2026-12-01,done,4");
        let plan = plan_import(&table, &owner(), &deeds, day(12))?;
        assert_eq!(plan.unknown_columns, ["Fajr on time"]);
        assert_eq!(plan.marks, vec![(DeedId(2), day(1), Mark::Count(4))]);
        Ok(())
    }

    #[test]
    fn an_excel_workbook_reads_dates_words_and_numbers() -> Result<(), ImportError> {
        // Made with openpyxl: a real date cell, a text date, Arabic words and
        // number cells, then an empty row.
        let bytes = include_bytes!("../tests/fixtures/import-sample.xlsx");
        let table = read_table(bytes)?;
        assert_eq!(table.len(), 4);
        assert_eq!(table[0][1], text("Fajr on time"));
        assert_eq!(table[1][0], Cell::Date(day(1)));
        assert_eq!(table[1][2], Cell::Number(10.0));
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(
            plan.marks,
            vec![
                (DeedId(1), day(1), Mark::Done),
                (DeedId(2), day(1), Mark::Count(10)),
                (DeedId(1), day(2), Mark::Done),
                (DeedId(2), day(2), Mark::Count(3)),
            ]
        );
        assert_eq!(plan.problem_count, 0);
        Ok(())
    }

    #[test]
    fn large_or_binary_files_are_refused() {
        assert_eq!(
            read_table(&vec![b'a'; MAX_IMPORT_BYTES + 1]),
            Err(ImportError::TooLarge)
        );
        assert_eq!(
            read_table(&[0xFF, 0xFE, 0x00]),
            Err(ImportError::Unreadable)
        );
        assert_eq!(
            read_table(b"PK\x03\x04broken"),
            Err(ImportError::Unreadable)
        );
    }

    #[test]
    fn the_template_reads_back_without_adding_anything() -> Result<(), ImportError> {
        let mut owner = owner();
        owner
            .marks
            .insert((DeedId(1), day(2)), MarkEntry::new(Mark::Done, day(2)));
        owner
            .marks
            .insert((DeedId(2), day(2)), MarkEntry::new(Mark::Count(4), day(2)));
        for arabic in [false, true] {
            let deeds = [
                (DeedId(1), "Fajr on time".to_owned()),
                (DeedId(2), "Quran pages".to_owned()),
            ];
            let csv = template_csv(&owner, &deeds, &[day(1), day(2)], "date", arabic);
            assert!(csv.starts_with('\u{FEFF}'));
            let table = parse_csv(&csv);
            assert_eq!(table.len(), 3);
            assert_eq!(table[2][1], text(if arabic { "تم" } else { "done" }));
            assert_eq!(table[2][2], text("4"));
            let plan = plan_import(&table, &owner, &names(), day(12))?;
            assert!(plan.marks.is_empty());
            assert_eq!(plan.kept, 2);
            assert_eq!(plan.problem_count, 0);
        }
        Ok(())
    }

    #[test]
    fn every_template_word_reads_back_as_its_mark() {
        for arabic in [false, true] {
            for (mark, rules) in [
                (Mark::Done, PLAIN),
                (Mark::Missed, PLAIN),
                (Mark::Partial(Fraction::HALF), PLAIN),
                (
                    Mark::Count(5),
                    MarkRules {
                        counted: true,
                        binary: false,
                    },
                ),
            ] {
                assert_eq!(
                    parse_mark(&text(&mark_word(mark, arabic)), rules),
                    Some(mark)
                );
            }
        }
    }

    #[test]
    fn letters_and_rows_round_trip_the_spreadsheet_way() {
        assert_eq!(column_letter(1), "A");
        assert_eq!(column_letter(26), "Z");
        assert_eq!(column_letter(27), "AA");
        let row = csv_row(&["2026-12-01".into(), "a, b".into(), "say \"hi\"".into()]);
        assert_eq!(row, "2026-12-01,\"a, b\",\"say \"\"hi\"\"\"");
        assert_eq!(parse_csv(&row)[0][1], text("a, b"));
    }
}

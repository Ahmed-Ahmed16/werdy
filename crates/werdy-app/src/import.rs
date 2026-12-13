//! Importing marks from a spreadsheet (issue 171, decision 0074).
//!
//! A person fills the werdy template, or any sheet in its shape, in Excel or
//! Google Sheets: the first column holds dates, each other column is one
//! deed, named in its header as werdy names it, and each cell says how the
//! deed went that day. werdy reads it as CSV, or as an Excel workbook
//! (`.xlsx`, first sheet), and plans the marks before anything is written.
//!
//! Rules, so nothing a person already logged moves:
//! * A square that already has a mark keeps it. The file never overwrites.
//! * A mark lands only on a day the deed is on the sheet, up to today, read
//!   with the marks already planned, so a once a week deed gets one per week.
//! * A mark follows the deed's rule on that day: done on a deed with a target
//!   is a count of the target, as a tap stores it (0040).
//! * Every cell the file can not read is counted and named by its place in
//!   the sheet, never guessed.
//!
//! Imported marks are entered today, so a past day shows the "added later"
//! sign (decision 0021), and they score through the same functions as a tap.

use std::collections::{BTreeMap, BTreeSet};

use werdy_core::{DeedId, Fraction, Mark, WerdyDay};
use werdy_store::OwnerData;

/// The largest file read, so a wrong pick never freezes the phone.
pub const MAX_IMPORT_BYTES: usize = 2 * 1024 * 1024;

/// How many rows under the header show which column holds the dates.
const DATE_SAMPLE_ROWS: usize = 20;

/// How many top rows may hold a title before the header.
const HEADER_SEARCH_ROWS: usize = 10;

/// The most bytes a workbook may hold once unzipped.
const MAX_UNZIPPED_BYTES: u64 = 40 * 1024 * 1024;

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

/// One row of the file with its number in the sheet, counted from one.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub number: usize,
    pub cells: Vec<Cell>,
}

/// The rows of the file that hold anything, header first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub rows: Vec<Row>,
    /// The sheet column of each row's first cell, counted from one (A is 1).
    pub first_column: usize,
    /// Reading stopped at the cell or column cap.
    pub too_complex: bool,
}

/// Why a file can not be read at all.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ImportError {
    /// Larger than `MAX_IMPORT_BYTES`.
    TooLarge,
    /// A workbook with too many cells, or too much inside its zip, to read
    /// on a phone.
    TooComplex,
    /// Not text, not a workbook, or a workbook with no sheet.
    Unreadable,
    /// No row under the header, or no column besides the dates.
    NoData,
    /// No header names a deed of this person.
    NoKnownDeeds,
    /// The confirm wrote nothing: the save failed, or the records changed
    /// owner.
    NotSaved,
    /// This view can not change the records.
    ReadOnly,
}

/// A cell the plan skipped, by its place in the sheet: row and column count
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
    /// The cell is not a mark werdy reads for this deed on that day.
    BadMark,
    /// The day is after today.
    Future,
    /// An earlier row of the file already has this deed on this day.
    Repeated,
}

/// What an import would do, shown before anything is written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportPlan {
    /// New marks, in date order: confirm writes them in this order, which
    /// keeps the first mark of a week for a once a week deed.
    pub marks: Vec<(DeedId, WerdyDay, Mark)>,
    /// Squares that already had a mark and keep it.
    pub kept: usize,
    /// Marks for a day the deed is not on the sheet, a second mark in the
    /// same week for a once a week deed included.
    pub not_on_sheet: usize,
    /// Missed marks for a once a week deed in a week the file says it was
    /// done later.
    pub done_later: usize,
    /// Missed marks for a once a week deed in the week that holds today,
    /// left open so the deed can still be done this week.
    pub left_open: usize,
    /// Headers that name no deed, or more than one.
    pub unknown_columns: Vec<String>,
    /// Headers for a deed an earlier column already names.
    pub repeated_columns: Vec<String>,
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
pub fn read_table(bytes: &[u8]) -> Result<Table, ImportError> {
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(ImportError::TooLarge);
    }
    // A .xlsx file is a zip archive, which starts with a zip signature.
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        return read_xlsx(bytes);
    }
    let table = match std::str::from_utf8(bytes) {
        Ok(text) => parse_csv(text),
        Err(_) => parse_csv(&legacy_text(bytes)?),
    };
    if table.too_complex {
        return Err(ImportError::TooComplex);
    }
    Ok(table)
}

/// Excel's plain "CSV (Comma delimited)" writes the Windows code page, which
/// is Windows-1256 on an Arabic system. Its ASCII letters are the same as in
/// every code page, so English names read too. Windows-1256 maps every byte,
/// so only a NUL, which no text file holds, refuses the file; any other
/// wrong file reads as headers that match no deed.
fn legacy_text(bytes: &[u8]) -> Result<String, ImportError> {
    let (text, _, had_errors) = encoding_rs::WINDOWS_1256.decode(bytes);
    if had_errors || text.contains('\0') {
        return Err(ImportError::Unreadable);
    }
    Ok(text.into_owned())
}

/// Parses CSV text: commas or semicolons (whichever the header uses more),
/// quoted fields with doubled quotes, and any line ending. A byte order mark,
/// which Excel writes, is dropped. Rows keep their number in the file.
pub fn parse_csv(text: &str) -> Table {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let separator = guess_separator(text);
    let mut records = Vec::new();
    let mut row: Vec<Cell> = Vec::new();
    // Counted as read, so a file of separators stops early instead of
    // filling memory; `read_table` refuses a table marked too complex.
    let mut cells = 0_usize;
    let mut too_complex = false;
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
            '"' if field.trim().is_empty() => {
                field.clear();
                quoted = true;
            }
            c if c == separator => {
                row.push(text_cell(std::mem::take(&mut field)));
                // Fields past the column cap are dropped, as in a workbook.
                if row.len() > MAX_XLSX_COLUMN as usize {
                    row.pop();
                }
                cells += 1;
                if cells > MAX_XLSX_CELLS {
                    too_complex = true;
                    break;
                }
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(text_cell(std::mem::take(&mut field)));
                records.push(std::mem::take(&mut row));
                // Every line counts, blank ones too.
                cells += 1;
                if cells > MAX_XLSX_CELLS {
                    too_complex = true;
                    break;
                }
            }
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(text_cell(field));
        records.push(row);
    }
    Table {
        rows: numbered(
            records
                .into_iter()
                .enumerate()
                .map(|(index, cells)| (index + 1, cells)),
        ),
        first_column: 1,
        too_complex,
    }
}

/// Semicolon when the busiest of the first lines has more semicolons than
/// commas outside quotes (Excel writes semicolons where the comma is the
/// decimal mark), otherwise comma.
fn guess_separator(text: &str) -> char {
    // Each of the first lines votes for the separator it uses more, so one
    // title line does not decide; the busiest line breaks a tie.
    let (mut commas, mut semicolons, mut quoted, mut lines) = (0_usize, 0_usize, false, 0_usize);
    let (mut comma_votes, mut semicolon_votes, mut busiest) =
        (0_usize, 0_usize, (0_usize, 0_usize));
    let mut at_field_start = true;
    let mut vote = |commas: usize, semicolons: usize| {
        if semicolons > commas {
            semicolon_votes += 1;
        } else if commas > semicolons {
            comma_votes += 1;
        }
        if commas + semicolons > busiest.0 + busiest.1 {
            busiest = (commas, semicolons);
        }
    };
    for c in text.chars() {
        match c {
            // A quote opens only at the start of a field, as in `parse_csv`.
            '"' if quoted || at_field_start => quoted = !quoted,
            ',' if !quoted => commas += 1,
            ';' if !quoted => semicolons += 1,
            '\r' if !quoted => {}
            '\n' if !quoted => {
                vote(commas, semicolons);
                (commas, semicolons) = (0, 0);
                lines += 1;
                if lines > HEADER_SEARCH_ROWS {
                    break;
                }
            }
            _ => {}
        }
        at_field_start = !quoted && matches!(c, ',' | ';' | '\n' | '\r');
    }
    vote(commas, semicolons);
    let semicolon = if semicolon_votes == comma_votes {
        busiest.1 > busiest.0
    } else {
        semicolon_votes > comma_votes
    };
    if semicolon { ';' } else { ',' }
}

/// Keeps the rows that hold anything, with their numbers.
fn numbered(rows: impl Iterator<Item = (usize, Vec<Cell>)>) -> Vec<Row> {
    rows.filter(|(_, cells)| cells.iter().any(|cell| *cell != Cell::Empty))
        .map(|(number, cells)| Row { number, cells })
        .collect()
}

fn text_cell(text: String) -> Cell {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        Cell::Empty
    } else {
        Cell::Text(trimmed.to_owned())
    }
}

/// The most cells read from a workbook, and the widest column kept. A
/// workbook can name a cell far away in a small file; werdy reads cells one
/// by one instead of building the whole grid, so such a file can not use up
/// the phone's memory.
const MAX_XLSX_CELLS: usize = 200_000;
const MAX_XLSX_COLUMN: u32 = 256;

/// Reads the first sheet of an Excel workbook, keeping each cell's place.
fn read_xlsx(bytes: &[u8]) -> Result<Table, ImportError> {
    use calamine::{DataRef, Reader, Xlsx};

    match unzipped_size(bytes, MAX_UNZIPPED_BYTES) {
        None => return Err(ImportError::Unreadable),
        Some(size) if size > MAX_UNZIPPED_BYTES => return Err(ImportError::TooComplex),
        Some(_) => {}
    }
    let mut workbook: Xlsx<_> =
        Xlsx::new(std::io::Cursor::new(bytes)).map_err(|_| ImportError::Unreadable)?;
    let name = workbook
        .sheet_names()
        .first()
        .cloned()
        .ok_or(ImportError::Unreadable)?;
    let mut reader = workbook
        .worksheet_cells_reader(&name)
        .map_err(|_| ImportError::Unreadable)?;
    let mut found: BTreeMap<u32, BTreeMap<u32, Cell>> = BTreeMap::new();
    let mut count = 0_usize;
    while let Some(cell) = reader.next_cell().map_err(|_| ImportError::Unreadable)? {
        // Every cell the reader returns counts, kept or not.
        count += 1;
        if count > MAX_XLSX_CELLS {
            return Err(ImportError::TooComplex);
        }
        let (row, column) = cell.get_position();
        if column >= MAX_XLSX_COLUMN {
            continue;
        }
        let value = match cell.get_value() {
            DataRef::Empty => continue,
            // An error value is named as a cell werdy can not read.
            DataRef::Error(error) => Cell::Text(error.to_string()),
            DataRef::String(text) | DataRef::DateTimeIso(text) | DataRef::DurationIso(text) => {
                text_cell(text.clone())
            }
            DataRef::SharedString(text) => text_cell((*text).to_owned()),
            DataRef::Float(value) => Cell::Number(*value),
            DataRef::Int(value) => Cell::Number(*value as f64),
            // A ticked checkbox is done. An empty box is no mark: in a once
            // a week column it must not take the week from a later tick.
            DataRef::Bool(true) => Cell::Text("done".to_owned()),
            DataRef::Bool(false) => continue,
            // The workbook knows its own date system (1900 or 1904).
            DataRef::DateTime(date) => {
                let (year, month, day, ..) = date.to_ymd_hms_milli();
                match WerdyDay::new(i32::from(year), month, day) {
                    Ok(day) => Cell::Date(day),
                    Err(_) => continue,
                }
            }
        };
        if value == Cell::Empty {
            continue;
        }
        found.entry(row).or_default().insert(column, value);
    }
    // Rows start at column A, so every cell keeps its sheet column; the plan
    // finds the date column from the header. The grid this makes is capped
    // too, since one cell far right in each row widens every row.
    let slots: usize = found
        .values()
        .map(|cells| {
            cells
                .keys()
                .next_back()
                .map_or(0, |last| *last as usize + 1)
        })
        .sum();
    if slots > MAX_XLSX_CELLS {
        return Err(ImportError::TooComplex);
    }
    let rows = found
        .into_iter()
        .map(|(row, cells)| {
            let width = cells
                .keys()
                .next_back()
                .map_or(0, |last| *last as usize + 1);
            let mut dense = vec![Cell::Empty; width];
            for (column, value) in cells {
                dense[column as usize] = value;
            }
            Row {
                number: row as usize + 1,
                cells: dense,
            }
        })
        .collect();
    Ok(Table {
        rows,
        first_column: 1,
        too_complex: false,
    })
}

/// Unzips every entry of `bytes` into nothing, counting the real bytes and
/// stopping past `limit`. A zip can announce small sizes and hold gigabytes,
/// so the announced sizes are not trusted. `None` when the zip can not be
/// read; otherwise the bytes counted, at most `limit + 1`.
fn unzipped_size(bytes: &[u8], limit: u64) -> Option<u64> {
    use std::io::Read;

    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut total = 0_u64;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).ok()?;
        let room = limit.saturating_sub(total).saturating_add(1);
        total += std::io::copy(&mut entry.take(room), &mut std::io::sink()).ok()?;
        if total > limit {
            break;
        }
    }
    Some(total)
}

/// A plain number in the date column, read as an Excel date serial in the
/// 1900 date system (days since 1899-12-30). The time of day is dropped.
fn excel_date(serial: f64) -> Option<WerdyDay> {
    // Before 2000 is no werdy day: a small number is a row count, not a date.
    if !serial.is_finite() || serial < 36_526.0 {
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
        // A time of day or a duration cell reads as 1899; no werdy day is
        // before 2000.
        Cell::Date(day) => (day.date_parts().0 >= 2000).then_some(*day),
        Cell::Number(serial) => excel_date(*serial),
        Cell::Text(text) => {
            let text = western_digits(text);
            // A date column formatted as numbers in Excel, saved as CSV.
            if let Ok(serial) = text.trim().parse::<f64>() {
                return excel_date(serial);
            }
            // Only a time of day may follow the date, as Excel and ISO write it.
            let (date, rest) = match text.find(['T', ' ']) {
                Some(at) => (&text[..at], text[at + 1..].trim()),
                None => (text.as_str(), ""),
            };
            if !rest.is_empty()
                && !rest
                    .chars()
                    .all(|c| c.is_ascii_digit() || ":.Z+-".contains(c))
            {
                return None;
            }
            let separator = if date.contains('-') { '-' } else { '/' };
            let mut parts = date.split(separator);
            let year = parts.next()?.parse::<i32>().ok()?;
            let month = parts.next()?.parse::<u8>().ok()?;
            let day = parts.next()?.parse::<u8>().ok()?;
            // Before 2000 is no werdy day, and keeps a Hijri date such as
            // 1448-06-15 from passing for one.
            if parts.next().is_some() || !(2000..=9999).contains(&year) {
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

/// Reads one cell as a mark, in English or Arabic, as a word or a glyph,
/// under the deed's rule on that day: `target` is its target amount, if it
/// counts. Done on a counted deed is a count of the target, as a tap stores
/// it; a counted deed takes no partial word, its count is its partial.
/// Congregation deeds (`binary`) take done or missed only. `None` for a cell
/// werdy does not read.
pub fn parse_mark(cell: &Cell, binary: bool, target: Option<u32>) -> Option<Mark> {
    let text = match cell {
        Cell::Text(text) => fold_name(&western_digits(text)),
        Cell::Number(value) => format!("{value}"),
        Cell::Empty | Cell::Date(_) => return None,
    };
    match text.as_str() {
        // Done stays Done in the plan; confirm turns it into the target
        // count of the rule in force then (`fit_mark`), as a tap would.
        "done" | "yes" | "true" | "\u{2713}" | "\u{2714}" | "\u{2705}" | "تم" | "نعم" => {
            return Some(Mark::Done);
        }
        "missed" | "no" | "\u{2717}" | "\u{2718}" | "\u{274C}" | "فات" | "لا" => {
            return Some(Mark::Missed);
        }
        "partial" | "half" | "\u{00BD}" | "جزئي" | "جزئيا" | "نصف" => {
            return (!binary && target.is_none()).then_some(Mark::Partial(Fraction::HALF));
        }
        _ => {}
    }
    target?;
    // Plain digits only: no sign, no exponent such as 1e3.
    if !text.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let number: f64 = text.parse().ok()?;
    let whole = number.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&number);
    // The range check above makes the cast exact.
    whole.then_some(Mark::Count(number as u32))
}

/// Fits a planned mark to the deed's rule on its day, as `parse_mark` would
/// have read it: done becomes the target count on a counted deed, and a
/// mark that no longer fits (a count without a target, a partial on a
/// counted or congregation deed) is `None`.
pub fn fit_mark(mark: Mark, binary: bool, target: Option<u32>) -> Option<Mark> {
    match (mark, target) {
        (Mark::Done, Some(amount)) => Some(Mark::Count(amount)),
        (Mark::Count(_), None) => None,
        (Mark::Partial(_), Some(_)) => None,
        (Mark::Partial(_), None) if binary => None,
        (mark, _) => Some(mark),
    }
}

/// An empty checkbox from Google Sheets (`FALSE`) is no mark, so in a once a
/// week column it does not take the week from a later tick. A finished day
/// with no mark still counts as missed in the scores.
fn is_unticked(cell: &Cell) -> bool {
    matches!(cell, Cell::Text(text) if text.eq_ignore_ascii_case("false"))
}

/// The Saturday that starts the werdy week of `day` (decision 0047).
fn week_start(day: WerdyDay) -> WerdyDay {
    let mut start = day;
    for _ in 0..6 {
        if start.weekday() == werdy_core::Weekday::Saturday {
            break;
        }
        match start.previous() {
            Ok(previous) => start = previous,
            Err(_) => break,
        }
    }
    start
}

/// Folds a header or a deed name so that case, spacing and common Arabic
/// spelling variants do not matter: harakat, tatweel and direction marks are
/// dropped, the alef forms read as plain alef, and alef maqsura as ya.
pub fn fold_name(name: &str) -> String {
    let plain: String = name
        .chars()
        .filter(|c| {
            !matches!(c,
                '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}'
                | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
                | '\u{FE0E}' | '\u{FE0F}')
        })
        .map(|c| match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            _ => c,
        })
        .collect();
    plain
        .trim_start_matches(['\'', '\u{2019}'])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// A deed and every name a header may call it by.
#[derive(Clone, Debug, PartialEq)]
pub struct DeedNames {
    pub id: DeedId,
    pub names: Vec<String>,
    /// A congregation deed: done or missed only.
    pub binary: bool,
    /// Not archived today. When an old archived deed shares a name with a
    /// current one, the header means the current one.
    pub active: bool,
}

/// Plans an import of `table` (header first) into `owner`'s records.
///
/// # Errors
/// `NoData` without rows or deed columns, `NoKnownDeeds` when no header
/// names a deed.
pub fn plan_import(
    table: &Table,
    owner: &OwnerData,
    deeds: &[DeedNames],
    today: WerdyDay,
) -> Result<ImportPlan, ImportError> {
    // The header is the first of the top rows that names a deed with a
    // column left of it for the dates. Title rows above it, and notes left
    // of the date column, are not part of the table.
    let mut plan = ImportPlan::default();
    let mut found = None;
    for (position, row) in table.rows.iter().enumerate().take(HEADER_SEARCH_ROWS) {
        // The date column is the one left of the first deed whose rows read
        // as days most often, nearest the deeds on a tie, so a "Day" or "#"
        // column beside the dates is not taken for them.
        let mut scratch = ImportPlan::default();
        let Some(&(first_deed, _)) = match_columns(&row.cells, 0, 0, deeds, &mut scratch).first()
        else {
            continue;
        };
        if first_deed == 0 {
            continue;
        }
        let below = &table.rows[position + 1..];
        let date_column = (0..first_deed)
            .max_by_key(|&column| {
                let days = below
                    .iter()
                    .take(DATE_SAMPLE_ROWS)
                    .filter(|row| row.cells.get(column).and_then(parse_day).is_some())
                    .count();
                (days, column)
            })
            .unwrap_or(first_deed - 1);
        let mut scratch = ImportPlan::default();
        let columns = match_columns(&row.cells, date_column + 1, first_deed, deeds, &mut scratch);
        if !columns.is_empty() {
            plan.unknown_columns = scratch.unknown_columns;
            plan.repeated_columns = scratch.repeated_columns;
            found = Some((position, date_column, columns));
            break;
        }
    }
    let Some((position, date_column, columns)) = found else {
        let any_table = table.rows.len() > 1
            && table.rows.iter().any(|row| {
                row.cells
                    .iter()
                    .filter(|cell| **cell != Cell::Empty)
                    .count()
                    > 1
            });
        return Err(if any_table {
            ImportError::NoKnownDeeds
        } else {
            ImportError::NoData
        });
    };
    let rows = &table.rows[position + 1..];
    if rows.is_empty() {
        return Err(ImportError::NoData);
    }
    let calendar = &owner.settings.calendar;
    let sheet_column = |index: usize| table.first_column + index;
    // Days in date order, so a once a week deed keeps the first mark of its
    // week as a tap would, whatever order the file lists the days in.
    let mut dated = Vec::with_capacity(rows.len());
    for row in rows {
        // A row with nothing under any deed (a note, a total) is no day.
        let has_values = columns.iter().any(|&(index, _)| {
            row.cells
                .get(index)
                .is_some_and(|cell| *cell != Cell::Empty && !is_unticked(cell))
        });
        if !has_values {
            continue;
        }
        match row.cells.get(date_column).and_then(parse_day) {
            Some(day) => dated.push((day, row)),
            None => plan.problem(row.number, sheet_column(date_column), ProblemKind::BadDate),
        }
    }
    dated.sort_by_key(|(day, row)| (*day, row.number));
    // For a once a week deed filled day by day, "missed" until the day it
    // was done: the last day of each week with a mark better than missed.
    let mut best_day: BTreeMap<(DeedId, WerdyDay), WerdyDay> = BTreeMap::new();
    let mut first_values = BTreeSet::new();
    for (day, row) in &dated {
        for &(index, names) in &columns {
            let cell = row.cells.get(index).unwrap_or(&Cell::Empty);
            // Only values the plan will read: up to today, the first for
            // their square, on a square not logged yet.
            if *day > today
                || *cell == Cell::Empty
                || is_unticked(cell)
                || !first_values.insert((names.id, *day))
                || owner.marks.contains_key(&(names.id, *day))
            {
                continue;
            }
            let Some(deed) = owner.deeds.iter().find(|deed| deed.id == names.id) else {
                continue;
            };
            let Some(rule) = deed.rule_on(*day) else {
                continue;
            };
            if rule.schedule != werdy_core::Schedule::OnceAWeek
                || !deed.status_on(*day, calendar, &owner.marks).is_on_sheet()
            {
                continue;
            }
            let target = rule.target.as_ref().map(werdy_core::Target::amount);
            let worth = parse_mark(cell, names.binary, target)
                .is_some_and(|mark| !matches!(mark, Mark::Missed | Mark::Count(0)));
            if worth {
                best_day.insert((names.id, week_start(*day)), *day);
            }
        }
    }
    // Stored marks plus the planned ones, so the sheet rules see both.
    let mut working = owner.marks.clone();
    let mut seen = BTreeSet::new();
    for (day, row) in dated {
        for &(index, names) in &columns {
            let cell = row.cells.get(index).unwrap_or(&Cell::Empty);
            if *cell == Cell::Empty || is_unticked(cell) {
                continue;
            }
            let Some(deed) = owner.deeds.iter().find(|deed| deed.id == names.id) else {
                continue;
            };
            let place = (row.number, sheet_column(index));
            if day > today {
                plan.problem(place.0, place.1, ProblemKind::Future);
                continue;
            }
            // Every square counts once, whatever happened to its first value.
            if !seen.insert((deed.id, day)) {
                plan.problem(place.0, place.1, ProblemKind::Repeated);
                continue;
            }
            if owner.marks.contains_key(&(deed.id, day)) {
                plan.kept += 1;
                continue;
            }
            if !deed.status_on(day, calendar, &working).is_on_sheet() {
                plan.not_on_sheet += 1;
                continue;
            }
            let target = deed
                .rule_on(day)
                .and_then(|rule| rule.target.as_ref())
                .map(werdy_core::Target::amount);
            let Some(mark) = parse_mark(cell, names.binary, target) else {
                plan.problem(place.0, place.1, ProblemKind::BadMark);
                continue;
            };
            // A missed earlier in the week does not take the week from the
            // day the deed was done.
            let weekly = deed
                .rule_on(day)
                .is_some_and(|rule| rule.schedule == werdy_core::Schedule::OnceAWeek);
            let missed = matches!(mark, Mark::Missed | Mark::Count(0));
            if weekly
                && missed
                && best_day
                    .get(&(deed.id, week_start(day)))
                    .is_some_and(|best| *best > day)
            {
                plan.done_later += 1;
                continue;
            }
            // The week that holds today is still open: a missed there would
            // take the week, and the deed could not be done later in it.
            if weekly && missed && week_start(day) == week_start(today) {
                plan.left_open += 1;
                continue;
            }
            working.insert((deed.id, day), werdy_core::MarkEntry::new(mark, today));
            plan.marks.push((deed.id, day, mark));
        }
    }
    // The preview names the first few in sheet order.
    plan.problems
        .sort_by_key(|problem| (problem.row, problem.column));
    plan.problems.truncate(NAMED_PROBLEMS);
    Ok(plan)
}

/// Matches each header after the first to one deed. A header that names no
/// deed or more than one is unknown; one for a deed already matched is
/// repeated.
fn match_columns<'a>(
    header: &[Cell],
    from: usize,
    quiet_before: usize,
    deeds: &'a [DeedNames],
    plan: &mut ImportPlan,
) -> Vec<(usize, &'a DeedNames)> {
    let mut by_name: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for (index, deed) in deeds.iter().enumerate() {
        for name in &deed.names {
            by_name.entry(fold_name(name)).or_default().insert(index);
        }
    }
    let mut columns = Vec::new();
    let mut seen = BTreeSet::new();
    for (column, cell) in header.iter().enumerate().skip(from) {
        let title = match cell {
            Cell::Text(text) => text.clone(),
            Cell::Number(value) => format!("{value}"),
            Cell::Empty | Cell::Date(_) => continue,
        };
        let named = by_name.get(&fold_name(&title));
        let only = named.and_then(|found| {
            let mut found: Vec<usize> = found.iter().copied().collect();
            if found.len() > 1 {
                found.retain(|&index| deeds[index].active);
            }
            (found.len() == 1).then(|| found[0])
        });
        match only {
            Some(index) if seen.insert(index) => columns.push((column, &deeds[index])),
            Some(_) => plan.repeated_columns.push(title),
            // A helper column such as "Day" between the dates and the deeds
            // names no deed and is not part of the import, so it is not
            // reported. A name that fits several deeds always is.
            None if named.is_none() && column < quiet_before => {}
            None => plan.unknown_columns.push(title),
        }
    }
    columns
}

impl ImportPlan {
    fn problem(&mut self, row: usize, column: usize, kind: ProblemKind) {
        self.problem_count += 1;
        self.problems.push(Problem { row, column, kind });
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

/// Writes a CSV row, quoting fields that need it. A field that starts like
/// a formula (`=`, `+`, `-`, `@`) gets a leading apostrophe, so a
/// spreadsheet keeps it as text; `fold_name` drops that apostrophe again.
pub fn csv_row(fields: &[String]) -> String {
    fields
        .iter()
        .map(|field| {
            let field = if field.starts_with(['=', '+', '-', '@']) {
                format!("'{field}")
            } else {
                field.clone()
            };
            if field.contains([',', '"', '\n', '\r', ';']) {
                format!("\"{}\"", field.replace('"', "\"\""))
            } else {
                field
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
    use werdy_core::{CategoryKey, Deed, DeedRule, MarkEntry, Schedule, SlotKey, Target, Weekday};

    use super::*;

    fn day(d: u8) -> WerdyDay {
        WerdyDay::new(2026, 12, d).expect("valid day")
    }

    fn text(value: &str) -> Cell {
        Cell::Text(value.to_owned())
    }

    fn cells(table: &Table) -> Vec<Vec<Cell>> {
        table.rows.iter().map(|row| row.cells.clone()).collect()
    }

    fn rule(schedule: Schedule, target: Option<u32>) -> DeedRule {
        DeedRule {
            schedule,
            target: target.map(|amount| Target::new(amount, "pages").expect("target")),
            category: CategoryKey::new("worship"),
            slot: SlotKey::new("fajr"),
        }
    }

    /// Deed 1 is plain, deed 2 counts toward 10 pages, deed 3 is once a week.
    fn owner() -> OwnerData {
        OwnerData {
            deeds: vec![
                Deed::new(DeedId(1), day(1), rule(Schedule::EveryDay, None)),
                Deed::new(DeedId(2), day(1), rule(Schedule::EveryDay, Some(10))),
                Deed::new(DeedId(3), day(1), rule(Schedule::OnceAWeek, None)),
            ],
            ..OwnerData::default()
        }
    }

    fn names() -> Vec<DeedNames> {
        vec![
            DeedNames {
                id: DeedId(1),
                names: vec!["Fajr on time".into(), "الفجر في وقتها".into()],
                binary: false,
                active: true,
            },
            DeedNames {
                id: DeedId(2),
                names: vec!["Quran pages".into()],
                binary: false,
                active: true,
            },
            DeedNames {
                id: DeedId(3),
                names: vec!["Visit family".into()],
                binary: false,
                active: true,
            },
        ]
    }

    /// Lets a test use `?` on both core and import errors.
    #[derive(Debug)]
    struct Failed;

    impl From<werdy_core::Error> for Failed {
        fn from(_: werdy_core::Error) -> Self {
            Self
        }
    }

    impl From<()> for Failed {
        fn from((): ()) -> Self {
            Self
        }
    }

    impl From<ImportError> for Failed {
        fn from(_: ImportError) -> Self {
            Self
        }
    }

    #[test]
    fn csv_reads_quotes_separators_and_line_endings() {
        let table = parse_csv(
            "\u{FEFF}date,\"Fajr, on time\",x\r\n2026-12-01,done,\"say \"\"hi\"\"\"\n\n2026-12-02,,\r\n",
        );
        assert_eq!(
            cells(&table),
            vec![
                vec![text("date"), text("Fajr, on time"), text("x")],
                vec![text("2026-12-01"), text("done"), text("say \"hi\"")],
                vec![text("2026-12-02"), Cell::Empty, Cell::Empty],
            ]
        );
        // The blank line keeps its place: the last row is row 4.
        let numbers: Vec<usize> = table.rows.iter().map(|row| row.number).collect();
        assert_eq!(numbers, [1, 2, 4]);
        // A space before an opening quote still opens it.
        let spaced = parse_csv("date, \"Fajr, on time\"\n2026-12-01,done");
        assert_eq!(spaced.rows[0].cells[1], text("Fajr, on time"));
        // Separators inside quotes do not count toward the guess.
        let quoted = parse_csv("date,\"Adhkar; morning; evening\"\n2026-12-01,done");
        assert_eq!(quoted.rows[0].cells[1], text("Adhkar; morning; evening"));
        assert_eq!(quoted.rows[1].cells[1], text("done"));
        let semicolons = parse_csv("date;a\n2026-12-01;done");
        assert_eq!(
            semicolons.rows[1].cells,
            vec![text("2026-12-01"), text("done")]
        );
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
        assert_eq!(parse_day(&text("2026-12-06 (sick)")), None);
        assert_eq!(parse_day(&text("2026/12-06")), None);
        assert_eq!(parse_day(&text("2026-12-06 10:30:00")), Some(day(6)));
    }

    #[test]
    fn marks_read_in_both_languages_and_follow_the_deed() {
        assert_eq!(parse_mark(&text("Done"), false, None), Some(Mark::Done));
        assert_eq!(parse_mark(&text("تم"), false, None), Some(Mark::Done));
        assert_eq!(parse_mark(&text("✓"), false, None), Some(Mark::Done));
        assert_eq!(parse_mark(&text("فات"), false, None), Some(Mark::Missed));
        assert_eq!(
            parse_mark(&text("½"), false, None),
            Some(Mark::Partial(Fraction::HALF))
        );
        // Congregation: done or missed only.
        assert_eq!(parse_mark(&text("partial"), true, None), None);
        assert_eq!(parse_mark(&text("done"), true, None), Some(Mark::Done));
        // A counted deed: done stays done until confirm fits it to the rule.
        assert_eq!(parse_mark(&text("done"), false, Some(10)), Some(Mark::Done));
        assert_eq!(fit_mark(Mark::Done, false, Some(10)), Some(Mark::Count(10)));
        assert_eq!(
            parse_mark(&text("missed"), false, Some(10)),
            Some(Mark::Missed)
        );
        assert_eq!(
            parse_mark(&text("7"), false, Some(10)),
            Some(Mark::Count(7))
        );
        assert_eq!(
            parse_mark(&text("٧"), false, Some(10)),
            Some(Mark::Count(7))
        );
        assert_eq!(
            parse_mark(&Cell::Number(12.0), false, Some(10)),
            Some(Mark::Count(12))
        );
        assert_eq!(parse_mark(&text("2.5"), false, Some(10)), None);
        assert_eq!(parse_mark(&text("-1"), false, Some(10)), None);
        assert_eq!(parse_mark(&text("partial"), false, Some(10)), None);
        assert_eq!(parse_mark(&text("7"), false, None), None);
        assert_eq!(parse_mark(&text("maybe"), false, None), None);
    }

    #[test]
    fn a_plan_adds_new_marks_and_never_overwrites() -> Result<(), Failed> {
        let mut owner = owner();
        owner
            .marks
            .insert((DeedId(1), day(2)), MarkEntry::new(Mark::Missed, day(2)));
        let table = parse_csv(
            "Date,  fajr ON time ,Quran pages\n2026-12-01,done,done\n2026-12-02,done,3\n2026-12-03,,\n",
        );
        let plan = plan_import(&table, &owner, &names(), day(12))?;
        assert_eq!(
            plan.marks,
            vec![
                (DeedId(1), day(1), Mark::Done),
                (DeedId(2), day(1), Mark::Done),
                (DeedId(2), day(2), Mark::Count(3)),
            ]
        );
        assert_eq!(plan.kept, 1);
        assert_eq!(plan.problem_count, 0);
        Ok(())
    }

    #[test]
    fn a_target_is_read_from_the_rule_on_that_day() -> Result<(), Failed> {
        let mut owner = owner();
        // Deed 1 gets a target of 5 from 2026-12-03.
        owner.deeds[0].change_rule(day(3), rule(Schedule::EveryDay, Some(5)))?;
        let table =
            parse_csv("date,Fajr on time\n2026-12-02,half\n2026-12-03,done\n2026-12-04,half\n");
        let plan = plan_import(&table, &owner, &names(), day(12))?;
        assert_eq!(
            plan.marks,
            vec![
                (DeedId(1), day(2), Mark::Partial(Fraction::HALF)),
                (DeedId(1), day(3), Mark::Done),
            ]
        );
        assert_eq!(
            plan.problems,
            vec![Problem {
                row: 4,
                column: 2,
                kind: ProblemKind::BadMark
            }]
        );
        Ok(())
    }

    #[test]
    fn a_once_a_week_deed_gets_one_mark_per_week() -> Result<(), Failed> {
        // Saturday 2026-12-05 to Friday 2026-12-11.
        assert_eq!(day(5).weekday(), Weekday::Saturday);
        let table = parse_csv(
            "date,Visit family\n2026-12-05,done\n2026-12-09,done\n2026-12-12,done\n2026-12-12,missed\n",
        );
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        // The first mark of the week counts; a second one would be dropped by
        // every score, so it is skipped. Saturday 12 starts a new week; its
        // second value is a repeat.
        assert_eq!(
            plan.marks,
            vec![
                (DeedId(3), day(5), Mark::Done),
                (DeedId(3), day(12), Mark::Done),
            ]
        );
        assert_eq!(plan.not_on_sheet, 1);
        Ok(())
    }

    #[test]
    fn a_plan_names_what_it_skips_by_its_place_in_the_sheet() -> Result<(), Failed> {
        let table = parse_csv(
            "date,Fajr on time,Tahajjud,الفجر في وقتها\n\
             yesterday,done\n\
             2026-11-20,done\n\
             \n\
             2026-12-20,done\n\
             2026-12-04,maybe\n\
             2026-12-05,done\n\
             2026-12-05,missed\n",
        );
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(plan.marks, vec![(DeedId(1), day(5), Mark::Done)]);
        // Tahajjud is no deed; the Arabic header repeats a deed already read.
        assert_eq!(plan.unknown_columns, ["Tahajjud"]);
        assert_eq!(plan.repeated_columns, ["الفجر في وقتها"]);
        // Before the deed existed.
        assert_eq!(plan.not_on_sheet, 1);
        // The same square twice in the file keeps the first and names the
        // second.
        assert_eq!(plan.kept, 0);
        assert_eq!(plan.problem_count, 4);
        // The blank line 4 still counts, so the later rows are 5 and 6.
        assert_eq!(
            plan.problems,
            vec![
                Problem {
                    row: 2,
                    column: 1,
                    kind: ProblemKind::BadDate
                },
                Problem {
                    row: 5,
                    column: 2,
                    kind: ProblemKind::Future
                },
                Problem {
                    row: 6,
                    column: 2,
                    kind: ProblemKind::BadMark
                },
                Problem {
                    row: 8,
                    column: 2,
                    kind: ProblemKind::Repeated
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
            plan_import(&Table::default(), &owner, &names(), day(12)),
            Err(ImportError::NoData)
        );
    }

    #[test]
    fn a_name_two_deeds_share_is_not_guessed() -> Result<(), Failed> {
        let mut deeds = names();
        deeds[1].names.push("Fajr on time".into());
        let table = parse_csv("date,Fajr on time,Quran pages\n2026-12-01,done,4");
        let plan = plan_import(&table, &owner(), &deeds, day(12))?;
        assert_eq!(plan.unknown_columns, ["Fajr on time"]);
        assert_eq!(plan.marks, vec![(DeedId(2), day(1), Mark::Count(4))]);
        Ok(())
    }

    #[test]
    fn an_excel_workbook_reads_dates_words_numbers_and_places() -> Result<(), Failed> {
        // Made with openpyxl: a header at B2, a real date cell, a text date,
        // an Arabic word, numbers, a ticked checkbox, an empty row 6, then a
        // bad mark in C7.
        let bytes = include_bytes!("../tests/fixtures/import-sample.xlsx");
        let table = read_table(bytes)?;
        assert_eq!(table.rows[0].number, 2);
        // Rows start at column A: the header sits in B2 to D2.
        assert_eq!(table.rows[0].cells[0], Cell::Empty);
        assert_eq!(table.rows[0].cells[2], text("Fajr on time"));
        assert_eq!(table.rows[1].cells[1], Cell::Date(day(1)));
        assert_eq!(table.rows[1].cells[3], Cell::Number(10.0));
        assert!(
            unzipped_size(bytes, MAX_UNZIPPED_BYTES).is_some_and(|size| size < MAX_UNZIPPED_BYTES)
        );
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(
            plan.marks,
            vec![
                (DeedId(1), day(1), Mark::Done),
                (DeedId(2), day(1), Mark::Count(10)),
                (DeedId(1), day(2), Mark::Done),
                (DeedId(2), day(2), Mark::Count(3)),
                (DeedId(1), day(3), Mark::Done),
            ]
        );
        assert_eq!(
            plan.problems,
            vec![Problem {
                row: 7,
                column: 3,
                kind: ProblemKind::BadMark
            }]
        );
        Ok(())
    }

    #[test]
    fn a_stray_cell_far_away_reads_without_building_the_grid() -> Result<(), Failed> {
        // Made with openpyxl: a header and one row, and "stray" in CV1000000.
        // Building the full grid would need about 100 million cells.
        let bytes = include_bytes!("../tests/fixtures/import-stray-cell.xlsx");
        let table = read_table(bytes)?;
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.rows[2].number, 1_000_000);
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(plan.marks, vec![(DeedId(1), day(1), Mark::Done)]);
        // The stray row has nothing under a deed, so it is a note, not a day.
        assert_eq!(plan.problem_count, 0);
        Ok(())
    }

    #[test]
    fn a_title_above_and_a_note_left_of_the_table_are_not_part_of_it() -> Result<(), Failed> {
        let table = parse_csv(
            "My werd 2026\n\n,date,Fajr on time\n,2026-12-01,done\nRamadan,2026-12-02,done\n",
        );
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(
            plan.marks,
            vec![
                (DeedId(1), day(1), Mark::Done),
                (DeedId(1), day(2), Mark::Done)
            ]
        );
        assert_eq!(plan.problem_count, 0);
        Ok(())
    }

    #[test]
    fn a_day_name_column_beside_the_dates_is_not_the_date_column() -> Result<(), Failed> {
        let table =
            parse_csv("Day,Date,Fajr on time\nMonday,2026-12-07,done\nTuesday,2026-12-08,done\n");
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(
            plan.marks,
            vec![
                (DeedId(1), day(7), Mark::Done),
                (DeedId(1), day(8), Mark::Done)
            ]
        );
        assert_eq!(plan.problem_count, 0);
        assert_eq!(parse_day(&Cell::Number(12.0)), None);
        Ok(())
    }

    #[test]
    fn a_blank_top_left_header_still_heads_the_dates() -> Result<(), Failed> {
        let table = parse_csv(",Fajr on time\n2026-12-01,done\n");
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(plan.marks, vec![(DeedId(1), day(1), Mark::Done)]);
        Ok(())
    }

    #[test]
    fn a_title_line_does_not_decide_the_separator() {
        let table = parse_csv("My werd log\ndate;Fajr on time\n2026-12-01;done\n");
        assert_eq!(
            table.rows[1].cells,
            vec![text("date"), text("Fajr on time")]
        );
    }

    #[test]
    fn a_broken_zip_is_unreadable_without_a_panic() {
        let mut zip = b"PK\x05\x06".to_vec();
        zip.extend_from_slice(&[0; 6]);
        zip.extend_from_slice(&1_u16.to_le_bytes());
        zip.extend_from_slice(&[0; 4]);
        zip.extend_from_slice(&0xFFFF_FFFE_u32.to_le_bytes());
        zip.extend_from_slice(&[0; 2]);
        assert_eq!(unzipped_size(&zip, MAX_UNZIPPED_BYTES), None);
        assert_eq!(read_table(&zip), Err(ImportError::Unreadable));
    }

    #[test]
    fn a_zip_that_unzips_past_the_limit_is_refused_by_its_real_size() -> Result<(), Failed> {
        use std::io::Write;

        // 48 MB of zeros, a few kilobytes zipped.
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        writer
            .start_file("xl/sharedStrings.xml", options)
            .map_err(|_| Failed)?;
        let block = vec![0_u8; 1024 * 1024];
        for _ in 0..48 {
            writer.write_all(&block).map_err(|_| Failed)?;
        }
        let bytes = writer.finish().map_err(|_| Failed)?.into_inner();
        assert!(bytes.len() < MAX_IMPORT_BYTES);
        assert_eq!(unzipped_size(&bytes, 1024), Some(1025));
        assert_eq!(read_table(&bytes), Err(ImportError::TooComplex));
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
    fn the_template_reads_back_without_adding_anything() -> Result<(), Failed> {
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
            assert_eq!(table.rows.len(), 3);
            assert_eq!(
                table.rows[2].cells[1],
                text(if arabic { "تم" } else { "done" })
            );
            assert_eq!(table.rows[2].cells[2], text("4"));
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
            for (mark, target) in [
                (Mark::Done, None),
                (Mark::Missed, None),
                (Mark::Partial(Fraction::HALF), None),
                (Mark::Count(5), Some(10)),
                (Mark::Missed, Some(10)),
            ] {
                assert_eq!(
                    parse_mark(&text(&mark_word(mark, arabic)), false, target),
                    Some(mark)
                );
            }
        }
    }

    #[test]
    fn a_once_a_week_deed_filled_day_by_day_keeps_the_done() -> Result<(), Failed> {
        let table = parse_csv(
            "date,Visit family\n2026-12-05,missed\n2026-12-06,missed\n2026-12-09,done\n2026-12-10,missed\n",
        );
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(plan.marks, vec![(DeedId(3), day(9), Mark::Done)]);
        // Two misses before the done; the one after is off the sheet.
        assert_eq!(plan.done_later, 2);
        assert_eq!(plan.not_on_sheet, 1);
        assert_eq!(week_start(day(11)), day(5));
        assert_eq!(week_start(day(5)), day(5));
        Ok(())
    }

    #[test]
    fn a_missed_on_a_day_the_deed_was_daily_is_kept() -> Result<(), Failed> {
        let mut owner = owner();
        // Deed 1 is every day until Wednesday 9, then once a week.
        owner.deeds[0].change_rule(day(9), rule(Schedule::OnceAWeek, None))?;
        let table = parse_csv("date,Fajr on time\n2026-12-07,missed\n2026-12-10,done\n");
        let plan = plan_import(&table, &owner, &names(), day(12))?;
        assert_eq!(
            plan.marks,
            vec![
                (DeedId(1), day(7), Mark::Missed),
                (DeedId(1), day(10), Mark::Done)
            ]
        );
        Ok(())
    }

    #[test]
    fn a_missed_in_the_open_week_of_a_weekly_deed_is_left_open() -> Result<(), Failed> {
        // Today is Monday 7; its week began on Saturday 5.
        let table = parse_csv("date,Visit family\n2026-12-05,missed\n2026-12-06,missed\n");
        let plan = plan_import(&table, &owner(), &names(), day(7))?;
        assert!(plan.marks.is_empty());
        assert_eq!(plan.left_open, 2);
        Ok(())
    }

    #[test]
    fn arabic_mark_words_read_with_shadda_tatweel_or_marks() {
        for word in ["تمّ", "تـم", "\u{200F}تم"] {
            assert_eq!(
                parse_mark(&text(word), false, None),
                Some(Mark::Done),
                "{word}"
            );
        }
        assert_eq!(parse_day(&text("46362")), Some(day(6)));
    }

    #[test]
    fn a_hijri_column_beside_the_dates_is_not_a_date() -> Result<(), Failed> {
        let table = parse_csv("date,hijri,Fajr on time\n2026-12-01,1448-06-10,done\n");
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(plan.marks, vec![(DeedId(1), day(1), Mark::Done)]);
        Ok(())
    }

    #[test]
    fn the_lines_of_the_table_outvote_a_title() {
        let table = parse_csv("Notes; fajr; quran; family\ndate,Fajr on time\n2026-12-01,done\n");
        assert_eq!(
            table.rows[1].cells,
            vec![text("date"), text("Fajr on time")]
        );
    }

    #[test]
    fn a_count_is_plain_digits() {
        assert_eq!(parse_mark(&text("1e3"), false, Some(10)), None);
        assert_eq!(parse_mark(&text("+5"), false, Some(10)), None);
        assert_eq!(
            parse_mark(&text("5"), false, Some(10)),
            Some(Mark::Count(5))
        );
    }

    #[test]
    fn a_time_cell_is_no_day_and_note_rows_are_not_problems() -> Result<(), Failed> {
        let time = WerdyDay::new(1899, 12, 31)?;
        assert_eq!(parse_day(&Cell::Date(time)), None);
        let table = parse_csv("date,Fajr on time\n2026-12-01,done\nRamadan starts\nTotal,\n");
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(plan.marks, vec![(DeedId(1), day(1), Mark::Done)]);
        assert_eq!(plan.problem_count, 0);
        Ok(())
    }

    #[test]
    fn emoji_marks_read() {
        for word in ["\u{2714}\u{FE0F}", "\u{2705}"] {
            assert_eq!(
                parse_mark(&text(word), false, None),
                Some(Mark::Done),
                "{word}"
            );
        }
        assert_eq!(
            parse_mark(&text("\u{274C}"), false, None),
            Some(Mark::Missed)
        );
    }

    #[test]
    fn a_wide_csv_drops_columns_past_the_cap() {
        let mut line = "date,Fajr on time".to_owned();
        line.push_str(&",".repeat(300));
        let table = parse_csv(&format!("{line}\n2026-12-01,done\n"));
        assert!(!table.too_complex);
        assert!(table.rows[0].cells.len() <= MAX_XLSX_COLUMN as usize + 1);
    }

    #[test]
    fn a_file_of_blank_lines_stops_early() {
        let lines = "\n".repeat(MAX_XLSX_CELLS + 10);
        assert_eq!(read_table(lines.as_bytes()), Err(ImportError::TooComplex));
    }

    #[test]
    fn a_file_of_separators_stops_early() {
        let commas = ",".repeat(MAX_XLSX_CELLS + 10);
        assert_eq!(read_table(commas.as_bytes()), Err(ImportError::TooComplex));
    }

    #[test]
    fn a_future_done_does_not_drop_a_past_missed_of_its_week() -> Result<(), Failed> {
        // Today is Monday 7; Thursday 10 has not come.
        let table = parse_csv("date,Visit family\n2026-12-05,missed\n2026-12-10,done\n");
        let plan = plan_import(&table, &owner(), &names(), day(7))?;
        // Saturday 5 is in the open week, so its missed is left open, not
        // dropped for the future Thursday.
        assert!(plan.marks.is_empty());
        assert_eq!(plan.left_open, 1);
        assert_eq!(plan.problems[0].kind, ProblemKind::Future);
        Ok(())
    }

    #[test]
    fn a_once_a_week_deed_keeps_its_first_mark_whatever_the_row_order() -> Result<(), Failed> {
        // Newest first: Wednesday 9, then Monday 7, of the same week.
        let table = parse_csv("date,Visit family\n2026-12-09,missed\n2026-12-07,done\n");
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(plan.marks, vec![(DeedId(3), day(7), Mark::Done)]);
        assert_eq!(plan.not_on_sheet, 1);
        Ok(())
    }

    #[test]
    fn a_name_an_archived_deed_shares_means_the_current_deed() -> Result<(), Failed> {
        let mut deeds = names();
        deeds.push(DeedNames {
            id: DeedId(9),
            names: vec!["Quran pages".into()],
            binary: false,
            active: false,
        });
        let table = parse_csv("date,Quran pages\n2026-12-01,4");
        let plan = plan_import(&table, &owner(), &deeds, day(12))?;
        assert_eq!(plan.marks, vec![(DeedId(2), day(1), Mark::Count(4))]);
        Ok(())
    }

    #[test]
    fn a_number_before_the_deed_existed_is_off_the_sheet_not_unreadable() -> Result<(), Failed> {
        let table = parse_csv("date,Quran pages\n2026-11-20,5");
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(plan.not_on_sheet, 1);
        assert_eq!(plan.problem_count, 0);
        Ok(())
    }

    #[test]
    fn google_sheets_checkboxes_and_windows_csv_read() -> Result<(), Failed> {
        assert_eq!(parse_mark(&text("TRUE"), false, None), Some(Mark::Done));
        assert_eq!(parse_mark(&text("FALSE"), false, Some(10)), None);
        assert!(is_unticked(&text("FALSE")));
        // A week of checkboxes: empty Saturday and Sunday, ticked Monday.
        let week =
            parse_csv("date,Visit family\n2026-12-05,FALSE\n2026-12-06,FALSE\n2026-12-07,TRUE\n");
        let plan = plan_import(&week, &owner(), &names(), day(12))?;
        assert_eq!(plan.marks, vec![(DeedId(3), day(7), Mark::Done)]);
        assert_eq!(plan.problem_count, 0);
        // "date,الفجر في وقتها" then a row, in Windows-1256 as Excel saves it.
        let (bytes, _, _) =
            encoding_rs::WINDOWS_1256.encode("date,الفجر في وقتها\r\n2026-12-01,تم\r\n");
        let table = read_table(&bytes)?;
        let plan = plan_import(&table, &owner(), &names(), day(12))?;
        assert_eq!(plan.marks, vec![(DeedId(1), day(1), Mark::Done)]);
        Ok(())
    }

    #[test]
    fn arabic_spelling_variants_match_the_same_deed() {
        assert_eq!(fold_name("الفجر فى وقتها"), fold_name("الفجر في وقتها"));
        assert_eq!(
            fold_name("\u{200F}الفجـر في وقتِها"),
            fold_name("الفجر في وقتها")
        );
        assert_eq!(fold_name("إحسان"), fold_name("احسان"));
    }

    #[test]
    fn a_square_repeated_after_a_kept_one_is_named_once() -> Result<(), Failed> {
        let mut owner = owner();
        owner
            .marks
            .insert((DeedId(1), day(2)), MarkEntry::new(Mark::Done, day(2)));
        let table = parse_csv("date,Fajr on time\n2026-12-02,done\n2026-12-02,missed\n");
        let plan = plan_import(&table, &owner, &names(), day(12))?;
        assert_eq!(plan.kept, 1);
        assert_eq!(plan.problem_count, 1);
        assert_eq!(plan.problems[0].kind, ProblemKind::Repeated);
        Ok(())
    }

    #[test]
    fn a_mark_is_fitted_to_a_rule_changed_since_the_preview() {
        assert_eq!(fit_mark(Mark::Done, false, Some(5)), Some(Mark::Count(5)));
        assert_eq!(fit_mark(Mark::Count(3), false, None), None);
        assert_eq!(
            fit_mark(Mark::Partial(Fraction::HALF), false, Some(5)),
            None
        );
        assert_eq!(fit_mark(Mark::Partial(Fraction::HALF), true, None), None);
        assert_eq!(fit_mark(Mark::Missed, true, Some(5)), Some(Mark::Missed));
        assert_eq!(
            fit_mark(Mark::Count(3), false, Some(5)),
            Some(Mark::Count(3))
        );
        assert_eq!(fit_mark(Mark::Done, false, None), Some(Mark::Done));
    }

    #[test]
    fn a_name_that_looks_like_a_formula_stays_text_and_reads_back() {
        let row = csv_row(&["date".into(), "- no backbiting".into(), "+1 juz".into()]);
        assert_eq!(row, "date,'- no backbiting,'+1 juz");
        assert_eq!(fold_name("'- no backbiting"), fold_name("- no backbiting"));
    }

    #[test]
    fn letters_and_rows_round_trip_the_spreadsheet_way() {
        assert_eq!(column_letter(1), "A");
        assert_eq!(column_letter(26), "Z");
        assert_eq!(column_letter(27), "AA");
        let row = csv_row(&["2026-12-01".into(), "a, b".into(), "say \"hi\"".into()]);
        assert_eq!(row, "2026-12-01,\"a, b\",\"say \"\"hi\"\"\"");
        assert_eq!(parse_csv(&row).rows[0].cells[1], text("a, b"));
    }
}

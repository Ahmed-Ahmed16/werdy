//! The adhkar screen (issue #528): the card on Today, a list, and the
//! counter where a tap anywhere counts. Rules and the day check live in
//! `crate::adhkar`; this module draws them and passes taps on.

mod card;
mod counter;
mod finished;
mod head;
mod list;
#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::time::Duration;

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{DeedId, ListDhikr, ListProgress, WerdyDay, without_tashkil};
use werdy_data::adhkar::{Adhkar, Dhikr, List};
use werdy_store::AdhkarPhone;

use super::context::{Actions, I18n, use_i18n};
use crate::adhkar::{self, Listing, Part, Reading, Said};
use crate::state::{AppState, SaveStatus, Screen};
use crate::{platform, ui::js_string};

pub use card::{AdhkarCard, DeedLink, forget_hidden_opener, list_opened_from};

const PAGE_JS: &str = include_str!("adhkar/page.js");

/// Which list the screen shows and which dhikr the counter holds. The back
/// button reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AdhkarUi {
    pub list: String,
    pub open: Option<String>,
    /// The id of the control that opened the screen, which gets the focus
    /// again on the way back.
    pub opener: Option<String>,
    /// Open the list at the hundreds.
    pub at_hundreds: bool,
}

impl AdhkarUi {
    /// The screen on one list, opened by the control with id `opener`.
    pub fn open_list(list: &str, opener: String, at_hundreds: bool) -> Self {
        Self {
            list: list.to_owned(),
            open: None,
            opener: Some(opener),
            at_hundreds,
        }
    }
}

/// The one record of counts on this phone, shared by the card, the screen
/// and the demo's Reset.
#[derive(Clone)]
pub struct AdhkarHandle(pub Rc<AdhkarPhone>);

/// What one dhikr shows.
struct Words {
    /// The name, as a heading above the words of a named dhikr.
    name: Option<String>,
    text: String,
    /// `text` is only the name.
    name_only: bool,
}

fn words(dhikr: &Dhikr, tashkil: bool) -> Words {
    let text = || {
        if tashkil {
            dhikr.text.clone()
        } else {
            without_tashkil(&dhikr.text)
        }
    };
    match &dhikr.full_text {
        // Approved wording is shown as its source writes each form.
        Some(full) => Words {
            name: Some(text()),
            text: match &dhikr.plain_text {
                Some(plain) if !tashkil => plain.clone(),
                _ => full.clone(),
            },
            name_only: false,
        },
        None => Words {
            name: None,
            text: text(),
            name_only: dhikr.name_only,
        },
    }
}

/// How many times to say a dhikr, in words.
fn times(i18n: &I18n, count: u32) -> String {
    i18n.t_with("adhkar-times", &[("count", FluentValue::from(count))])
}

/// Read over total, such as "3 of 21".
fn of(i18n: &I18n, done: usize, total: usize) -> String {
    i18n.t_with(
        "adhkar-of",
        &[
            ("done", FluentValue::from(done)),
            ("total", FluentValue::from(total)),
        ],
    )
}

/// How many of the dhikr of one part are read, and how many there are.
fn part_count(data: &Adhkar, list: &List, progress: &ListProgress, part: Part) -> (usize, usize) {
    let order = adhkar::in_order(&data.hundreds, list);
    let mine = order
        .iter()
        .filter(|dhikr| adhkar::part_of(&data.hundreds, list, &dhikr.key) == part);
    let read = mine.clone().filter(|dhikr| progress.is_read(dhikr)).count();
    (read, mine.count())
}

/// The name of a part: its group's name, or the hundreds. The hundreds carry
/// no "optional" label, so nobody reads them as less worth doing; they still
/// stay out of the count that finishes the deed.
fn part_name(i18n: &I18n, list: &List, part: Part) -> String {
    match part {
        Part::Group(at) => adhkar::groups(list).get(at).map_or_else(
            || i18n.t("adhkar-main"),
            |group| i18n.t(&format!("adhkar-group-{group}")),
        ),
        Part::Hundreds => i18n.t("adhkar-hundreds"),
    }
}

/// Brings one element of the list to the top of it, and can give another the
/// focus without moving the page.
#[derive(Clone, Debug, Default, PartialEq)]
struct Jump {
    to: String,
    focus: Option<String>,
}

/// Vibrates once, briefly, where the Vibration API exists.
const BUZZ_JS: &str = "if (navigator.vibrate) { navigator.vibrate(40); }";

/// The first thing in the list.
const TOP_ID: &str = "adhkar-hint";
const PANEL_ID: &str = "adhkar-finished";
const HUNDREDS_ID: &str = "adhkar-part-hundreds";
/// The Undo of the list's bottom bar.
const UNDO_ID: &str = "adhkar-undo";

fn row_id(key: &str) -> String {
    format!("adhkar-row-{key}")
}

/// The heading of a part: a group's own, or the hundreds'.
fn part_id(part: Part) -> String {
    match part {
        Part::Group(at) => format!("adhkar-group-{at}"),
        Part::Hundreds => HUNDREDS_ID.to_owned(),
    }
}

fn line_id(key: &str) -> String {
    format!("adhkar-text-{key}")
}

/// What every part of the screen reads and calls.
#[derive(Clone, Copy)]
struct Reader {
    data: &'static Adhkar,
    list: &'static List,
    state: Signal<AppState>,
    ui: Signal<AdhkarUi>,
    reading: Signal<Reading>,
    phone: Signal<Rc<AdhkarPhone>>,
    jump: Signal<Jump>,
    /// The part the person chose, until a dhikr's count changes.
    chosen: Signal<Option<Part>>,
    /// A part button already chose where the list opens.
    placed: Signal<bool>,
    /// The last needed dhikr was just reached, so the list opens on the panel.
    to_panel: Signal<bool>,
    /// The deeds the panel's button marked since the day began.
    marked_here: Signal<Vec<DeedId>>,
}

impl Reader {
    fn order(self) -> Vec<ListDhikr> {
        adhkar::in_order(&self.data.hundreds, self.list)
    }

    fn progress(self) -> ListProgress {
        self.reading.read().progress(&self.list.key)
    }

    /// Today, read again for each action. Without a date the action is
    /// ignored and the banner says so.
    fn today(mut self) -> Option<WerdyDay> {
        let settings = self.state.peek().data.settings.clone();
        match platform::today_with_settings(&settings) {
            Ok(today) => {
                if self.state.peek().today != today {
                    self.state.write().update_today(today);
                    platform::reschedule_reminders(&self.state.peek().data);
                }
                Some(today)
            }
            Err(_) => {
                self.state.write().save_status = SaveStatus::DateFailed;
                None
            }
        }
    }

    /// Runs one action on the list with today's date. `None` when it was
    /// dropped, for want of a date or because the day turned.
    fn act<T>(
        mut self,
        action: impl FnOnce(&mut Reading, &AdhkarPhone, WerdyDay, Listing<'_>) -> T,
    ) -> Option<T> {
        let today = self.today()?;
        let order = self.order();
        let listing = Listing {
            key: &self.list.key,
            dhikr: &order,
        };
        let phone = self.phone.peek().clone();
        let said = self.reading.peek().said.0;
        let result = action(&mut self.reading.write(), &phone, today, listing);
        let reading = self.reading.peek();
        if reading.new_day {
            return None;
        }
        // Only a count is told, and after one the part follows the reading.
        if reading.said.0 != said {
            self.chosen.set(None);
        }
        Some(result)
    }

    fn finished(self) -> bool {
        self.progress().is_finished(&self.order())
    }

    fn tap(self, key: &str) {
        let ticket = self.act(|reading, phone, today, list| reading.tap(phone, today, list, key));
        if ticket.is_some() {
            self.buzz_at_a_hundred(key);
        }
        if let Some(Some(ticket)) = ticket {
            self.move_on_after_a_pause(ticket);
        }
    }

    /// A short buzz when an open dhikr reaches each hundred, where the
    /// browser lets a page vibrate. iPhone Safari does not, so there the
    /// number's pulse is the only sign.
    fn buzz_at_a_hundred(self, key: &str) {
        let Some(line) = self.order().into_iter().find(|line| line.key == key) else {
            return;
        };
        let total = self.progress().total(&line);
        if line.open && total > 0 && total.is_multiple_of(100) {
            document::eval(BUZZ_JS);
        }
    }

    /// Opens the dhikr after `key`, or the list when none is left. An open
    /// dhikr does not move on by itself, so its counter offers this.
    fn next_after(mut self, key: &str) {
        let next = self
            .progress()
            .next_after(&self.order(), key)
            .map(str::to_owned);
        self.reading.write().stop_move();
        if next.is_none() {
            let finished = self.finished();
            self.to_panel.set(finished);
        }
        self.ui.write().open = next;
    }

    fn move_on_after_a_pause(mut self, ticket: u64) {
        let pause = Duration::from_millis(u64::from(self.data.move_on_ms));
        spawn(async move {
            crate::account::runtime::sleep(pause).await;
            let order = self.order();
            let listing = Listing {
                key: &self.list.key,
                dhikr: &order,
            };
            let open = self.ui.peek().open.clone();
            let next = self
                .reading
                .write()
                .move_on(listing, ticket, open.as_deref());
            if let Some(next) = next {
                if next.is_none() {
                    let finished = self.finished();
                    self.to_panel.set(finished);
                }
                self.ui.write().open = next;
            }
        });
    }

    /// The part on screen: the open dhikr's, else the one last asked for,
    /// else the one Continue would open.
    fn here(self) -> Part {
        let part = |key: &str| self.part_of(key);
        self.ui
            .read()
            .open
            .as_deref()
            .map(part)
            .or((self.chosen)())
            .or_else(|| self.progress().resume(&self.order()).map(part))
            .unwrap_or(Part::Group(0))
    }

    /// The part a key belongs to in this list.
    fn part_of(self, key: &str) -> Part {
        adhkar::part_of(&self.data.hundreds, self.list, key)
    }

    /// What Check all marks with this part on screen: the hundreds, or else
    /// every needed dhikr of the groups, as before the groups had tabs. An
    /// optional passage is left for the reader to mark by its own circle.
    fn check_all_lines(self, part: Part) -> Vec<ListDhikr> {
        let mut order = self.order();
        let hundreds = part == Part::Hundreds;
        order.retain(|dhikr| {
            let in_hundreds = self.part_of(&dhikr.key) == Part::Hundreds;
            in_hundreds == hundreds && (hundreds || dhikr.required)
        });
        order
    }

    /// Marks every dhikr of one part read, and stays on that part. The focus
    /// leaves the button, which goes away.
    fn check_all(mut self, part: Part) {
        let lines = self.check_all_lines(part);
        let applied =
            self.act(|reading, phone, today, list| reading.check_all(phone, today, list, &lines));
        if applied.is_none() {
            return;
        }
        self.chosen.set(Some(part));
        let (to, focus) = if self.finished() {
            (PANEL_ID, PANEL_ID)
        } else {
            ("", UNDO_ID)
        };
        self.jump.set(Jump {
            to: to.to_owned(),
            focus: Some(focus.to_owned()),
        });
    }

    /// The circle of one line. The list stays on the part of that line.
    fn check(mut self, key: &str) {
        let was_finished = self.finished();
        let applied =
            self.act(|reading, phone, today, list| reading.check(phone, today, list, key));
        if applied.is_some() {
            let part = self.part_of(key);
            self.chosen.set(Some(part));
        }
        if !was_finished && self.finished() {
            self.jump.set(Jump {
                to: PANEL_ID.to_owned(),
                focus: None,
            });
        }
    }

    /// Takes back a step and goes to its dhikr.
    fn undo(mut self) {
        let undone = self.act(|reading, phone, today, list| reading.undo(phone, today, list));
        let Some(Some(key)) = undone else {
            return;
        };
        if self.ui.peek().open.is_some() {
            self.ui.write().open = Some(key);
        } else {
            self.jump.set(Jump {
                to: row_id(&key),
                focus: None,
            });
        }
    }

    /// Opens the counter of the dhikr next to `key`, read or not, and drops
    /// any move the last tap set up.
    fn step(self, key: &str, forward: bool) {
        let order = self.order();
        if let Some(next) = adhkar::neighbour(&order, key, forward) {
            self.open_counter(next);
        }
    }

    fn open_counter(mut self, key: &str) {
        self.reading.write().open_counter();
        self.placed.set(false);
        self.ui.write().open = Some(key.to_owned());
    }

    /// Marks the open deeds of the list done, then keeps the focus on the
    /// panel, whose button goes away.
    fn mark_deeds(mut self, actions: Actions) {
        let open: Vec<DeedId> = self
            .state
            .peek()
            .adhkar_offer(self.list)
            .iter()
            .filter(|row| !row.is_done())
            .map(|row| row.deed)
            .collect();
        let (list, day) = (self.list, self.reading.peek().day);
        actions.change(move |app| app.mark_adhkar_done(list, day));
        self.marked_here.set(open);
        self.jump.set(Jump {
            to: PANEL_ID.to_owned(),
            focus: Some(PANEL_ID.to_owned()),
        });
    }

    /// From the counter back to the list.
    fn close_counter(mut self) {
        self.reading.write().stop_move();
        self.ui.write().open = None;
    }

    /// From the counter to the list, and from the list to Today.
    fn close(self, actions: Actions) {
        if self.ui.peek().open.is_some() {
            self.close_counter();
        } else {
            actions.view(|app| app.show_screen(Screen::Sheet));
        }
    }

    /// Shows one part of the list, at its first unread dhikr.
    fn show_part(mut self, part: Part) {
        self.close_counter();
        self.chosen.set(Some(part));
        self.placed.set(true);
        let progress = self.progress();
        let order = self.order();
        let mut mine = order
            .iter()
            .filter(|dhikr| self.part_of(&dhikr.key) == part);
        let first = mine.clone().next().map(|dhikr| dhikr.key.as_str());
        let unread = mine.find(|dhikr| !progress.is_read(dhikr));
        let to = match unread {
            Some(dhikr) if Some(dhikr.key.as_str()) != first => row_id(&dhikr.key),
            None if part != Part::Hundreds && progress.is_finished(&order) => PANEL_ID.to_owned(),
            _ => part_id(part),
        };
        self.jump.set(Jump { to, focus: None });
    }

    /// The part of the first needed dhikr still unread, else the first group.
    fn needed_part(self) -> Part {
        let progress = self.progress();
        self.order()
            .iter()
            .find(|dhikr| dhikr.required && !progress.is_read(dhikr))
            .map_or(Part::Group(0), |dhikr| self.part_of(&dhikr.key))
    }

    fn set_tashkil(self, on: bool) {
        self.act(|reading, phone, today, _| {
            reading.choose(phone, today, |prefs| prefs.tashkil = Some(on));
        });
    }

    fn set_text_step(self, step: u8) {
        self.act(|reading, phone, today, _| {
            reading.choose(phone, today, |prefs| prefs.text_step = Some(step));
        });
    }

    /// Where the list opens when it is first shown.
    fn first_jump(self, progress: &ListProgress) -> Jump {
        let order = self.order();
        let to = if self.ui.peek().at_hundreds {
            HUNDREDS_ID.to_owned()
        } else if progress.is_finished(&order) {
            PANEL_ID.to_owned()
        } else if progress.can_undo() {
            progress.resume(&order).map(row_id).unwrap_or_default()
        } else {
            String::new()
        };
        Jump { to, focus: None }
    }
}

/// Runs the page script for as long as the screen is open.
fn use_page(mut reading: Signal<Reading>, phone: Signal<Rc<AdhkarPhone>>) {
    let mut page = use_hook(|| {
        let page = document::eval(PAGE_JS);
        let _ = page.send(platform::data_mode().adhkar_key());
        page
    });
    use_drop(move || {
        let _ = page.send(true);
    });
    use_hook(move || {
        spawn(async move {
            // Another tab saved a count.
            while page.recv::<bool>().await.is_ok() {
                let day = reading.peek().day;
                let record = phone.peek().load(day);
                reading.write().record = record;
            }
        })
    });
}

/// The whole screen: a list, or the counter of one of its dhikr.
#[component]
pub fn AdhkarScreen() -> Element {
    let i18n = use_i18n();
    let mut state = use_context::<Signal<AppState>>();
    let ui = use_context::<Signal<AdhkarUi>>();
    let handle = use_context::<AdhkarHandle>();
    let phone = use_signal(|| handle.0.clone());
    let mut reading = use_signal(|| Reading::open(&handle.0, state.peek().today));
    let mut jump = use_signal(Jump::default);
    let mut chosen = use_signal(|| ui.peek().at_hundreds.then_some(Part::Hundreds));
    let placed = use_signal(|| false);
    let mut to_panel = use_signal(|| false);
    let mut marked_here = use_signal(Vec::new);
    use_page(reading, phone);

    let data = adhkar::data();
    let list_key = ui.read().list.clone();
    let list = data.and_then(|data| data.lists.iter().find(|list| list.key == list_key));
    let reader = data.zip(list).map(|(data, list)| Reader {
        data,
        list,
        state,
        ui,
        reading,
        phone,
        jump,
        chosen,
        placed,
        to_panel,
        marked_here,
    });

    // The first view of the list, once.
    use_hook(move || {
        if let Some(reader) = reader {
            let first = reader.first_jump(&reader.reading.peek().progress(&reader.list.key));
            jump.set(first);
        }
    });
    // Fajr passed while the screen was open: start the list again.
    use_effect(move || {
        let today = state.read().today;
        if reading.peek().day != today {
            let phone = phone.peek().clone();
            reading.write().turn_to(&phone, today);
        }
    });
    let mut shown_day = use_signal(|| reading.peek().day);
    use_effect(move || {
        let day = reading.read().day;
        if *shown_day.peek() != day {
            shown_day.set(day);
            marked_here.set(Vec::new());
            chosen.set(None);
            let mut ui = ui;
            ui.write().open = None;
            jump.set(Jump {
                to: TOP_ID.to_owned(),
                focus: None,
            });
        }
    });
    // Back on the list, by any way, the focus returns to the line.
    let mut was_open = use_signal(|| None::<String>);
    use_effect(move || {
        let open = ui.read().open.clone();
        if *was_open.peek() == open {
            return;
        }
        // A part button or a new day already chose where the list opens.
        let placed = *placed.peek() || reading.peek().new_day;
        if let (None, Some(left), false) = (&open, was_open.peek().clone(), placed) {
            let panel = std::mem::replace(&mut *to_panel.write(), false);
            jump.set(if panel {
                Jump {
                    to: PANEL_ID.to_owned(),
                    focus: None,
                }
            } else {
                Jump {
                    to: row_id(&left),
                    focus: Some(line_id(&left)),
                }
            });
        }
        was_open.set(open);
    });

    // A list this version does not have goes back to Today.
    let known = reader.is_some();
    use_effect(move || {
        if !known {
            state.write().show_screen(Screen::Sheet);
        }
    });
    let Some(reader) = reader else {
        return rsx! {};
    };

    let order = reader.order();
    let open = ui
        .read()
        .open
        .clone()
        .filter(|key| order.iter().any(|dhikr| dhikr.key == *key));
    let (step, new_day, unsaved, said) = {
        let reading = reading.read();
        (
            reading.text_step(reader.data),
            reading.new_day,
            reading.unsaved,
            reading.said,
        )
    };
    let said_text = said.1.map(|said| match said {
        Said::Count { count, target } => of(&i18n, count as usize, target as usize),
        Said::Finished => {
            let name = i18n.t(&reader.list.name_key());
            i18n.t_with("adhkar-finished", &[("name", FluentValue::from(name))])
        }
        Said::NewDay => i18n.t("adhkar-new-day"),
    });

    rsx! {
        div {
            class: "adhkar-screen",
            "data-step": "{step}",
            onkeydown: move |event: KeyboardEvent| {
                if event.key() == Key::Escape && ui.peek().open.is_some() {
                    reader.close_counter();
                }
            },
            head::Head { reader: ReaderProp(reader) }
            if new_day {
                p { class: "adhkar-notice", {i18n.t("adhkar-new-day")} }
            }
            if unsaved {
                p { class: "adhkar-notice adhkar-warning", {i18n.t("adhkar-unsaved")} }
            }
            p { class: "sr-only", role: "status", aria_live: "polite",
                // A new element each time, so the same words are said again.
                for number in said_text.iter().map(|_| said.0) {
                    span { key: "{number}", {said_text.clone()} }
                }
            }
            if let Some(key) = open {
                counter::Counter { reader: ReaderProp(reader), dhikr: key }
            } else {
                list::DhikrList { reader: ReaderProp(reader) }
            }
        }
    }
}

/// The reader as a component property. Its signals carry every change, so two
/// readers of one list are the same property.
#[derive(Clone, Copy)]
struct ReaderProp(Reader);

impl PartialEq for ReaderProp {
    fn eq(&self, other: &Self) -> bool {
        self.0.list.key == other.0.list.key && self.0.reading == other.0.reading
    }
}

/// Scrolls the list to `jump`, then gives the focus.
/// A jump to a dhikr that opens a group or the hundreds shows its heading too.
fn jump_script(jump: &Jump) -> String {
    format!(
        "const box = document.querySelector('.adhkar-scroll');\
         let at = document.getElementById({to});\
         const above = at?.previousElementSibling;\
         if (above?.classList.contains('adhkar-section')) at = above;\
         if (box && at) box.scrollTop += at.getBoundingClientRect().top - box.getBoundingClientRect().top;\
         const focus = {focus};\
         if (focus) document.getElementById(focus)?.focus({{ preventScroll: true }});",
        to = js_string(&jump.to),
        focus = js_string(jump.focus.as_deref().unwrap_or_default()),
    )
}

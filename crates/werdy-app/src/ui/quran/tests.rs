//! The Quran page as the shell draws it (issue #530).

// A set of one range is meant, not the numbers in it.
#![allow(clippy::single_range_in_vec_init, clippy::unwrap_used)]

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use dioxus::core::{AttributeValue, ElementId, Template, WriteMutations};
use dioxus::html::{PlatformEventData, SerializedMouseData};
use dioxus::prelude::*;
use werdy_core::{
    Deed, DeedId, Direction, HalfAyahs, QuranLog, QuranLogEntry, QuranLogId, QuranLogKind,
};
use werdy_store::{Digits, MemoryStore, Store};

use super::before::BeforeQuestion;
use super::log::{Confirmed, Saved};
use super::plan::PlanDialog;
use super::{QuranScreen, QuranUi};
use crate::account::AccountStore;
use crate::account::storage::MemoryVault;
use crate::platform::DataMode;
use crate::state::{AppState, NewLog, SaveStatus, Screen, Tap};
use crate::ui::context::Actions;
use crate::ui::sharing::{ReadOnly, ReadOnlyRecords};
use crate::ui::{Shell, StoreHandle, start_app_state};

#[derive(Clone)]
struct Given {
    screen: Screen,
    language: &'static str,
    /// The "memorised before" log, when the question was answered.
    before: Option<HalfAyahs>,
}

thread_local! {
    static GIVEN: RefCell<Option<Given>> = const { RefCell::new(None) };
}

#[component]
fn Harness(mode: DataMode) -> Element {
    let texts = use_hook(|| Rc::new(crate::i18n::Texts::load()));
    use_context_provider(|| texts);
    let account = use_hook(|| {
        Rc::new(AccountStore::open(
            Rc::new(MemoryStore::default()),
            Rc::new(MemoryVault::default()),
            false,
        ))
    });
    use_context_provider(|| crate::account::runtime::AccountHandle(account.clone()));
    let initial = use_hook(|| {
        let given = GIVEN.with(|given| given.borrow().clone()).unwrap();
        let mut state = start_app_state(mode, &account).unwrap();
        state.data.setup.first_run_complete = true;
        state.data.settings.language = given.language.into();
        if given.language == "ar" {
            state.data.settings.digits = Digits::ArabicIndic;
        }
        state.screen = given.screen;
        // The demo's sample logs are left out: each test says what was logged.
        state.data.quran_logs.clear();
        state.data.quran_log_revisions.clear();
        state.data.settings.quran_plan = Default::default();
        // The demo keeps this deed; an empty account gets it here.
        if !state
            .data
            .setup
            .starter_keys
            .values()
            .any(|key| key == "quran_reading")
        {
            let catalog = crate::editor_data::catalog().unwrap();
            let starter = catalog.deed("quran_reading").unwrap();
            let rule = crate::starter::rule(starter).unwrap();
            let id = state.data.next_deed_id();
            state.data.last_deed_id = id.0;
            state.data.deeds.push(Deed::new(id, state.today, rule));
            state
                .data
                .setup
                .starter_keys
                .insert(id, "quran_reading".into());
        }
        if let Some(ranges) = given.before {
            let log = QuranLog {
                kind: QuranLogKind::Before,
                day: None,
                ranges,
            };
            let entry = QuranLogEntry::new(QuranLogId::BEFORE, log, Vec::new(), state.today);
            state
                .data
                .set_quran_log(QuranLogId::BEFORE, Some(entry.unwrap()), 1)
                .unwrap();
        }
        state
    });
    let store: Rc<dyn Store> = account;
    rsx! { Shell { initial, store: StoreHandle(store), mode } }
}

fn shell(
    mode: DataMode,
    screen: Screen,
    language: &'static str,
    before: Option<HalfAyahs>,
) -> String {
    GIVEN.with(|given| {
        *given.borrow_mut() = Some(Given {
            screen,
            language,
            before,
        });
    });
    let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { mode });
    dom.rebuild_in_place();
    drawn(&dom)
}

/// The page's HTML, without what a reader does not see.
fn drawn(dom: &VirtualDom) -> String {
    dioxus_ssr::render(dom)
        .replace(['\u{2068}', '\u{2069}'], "")
        .replace("&#39;", "'")
}

/// The demo's page, with these half ayahs memorised before.
fn page(language: &'static str, before: Option<HalfAyahs>) -> String {
    shell(DataMode::Demo, Screen::Quran, language, before)
}

/// All of the last juz: An Naba to An Naas.
fn last_juz() -> HalfAyahs {
    let data = crate::quran::data().unwrap();
    HalfAyahs::new(data.mushaf.juz(30))
}

#[test]
fn the_quran_page_shows_outside_the_demo_too() {
    for mode in [DataMode::Normal, DataMode::Demo] {
        let today = shell(mode, Screen::Sheet, "en", Some(last_juz()));
        assert!(today.contains("class=\"quran-open\""), "{mode:?}: {today}");
        assert!(today.contains("class=\"quran-card\""), "{mode:?}");

        let screen = shell(mode, Screen::Quran, "en", None);
        assert!(screen.contains("quran-screen"), "{mode:?}");
        assert!(screen.contains("quran-before"), "{mode:?}");
    }
}

#[test]
fn today_has_a_card_only_after_the_page_was_used() {
    let fresh = shell(DataMode::Demo, Screen::Sheet, "en", None);
    assert!(!fresh.contains("class=\"quran-card\""), "{fresh}");
    let used = shell(DataMode::Demo, Screen::Sheet, "en", Some(last_juz()));
    assert!(used.contains("23 of 604 pages memorised"), "{used}");
    // A skip saved nothing memorised, and counts as use.
    let skipped = shell(
        DataMode::Demo,
        Screen::Sheet,
        "en",
        Some(HalfAyahs::default()),
    );
    assert!(skipped.contains("0 of 604 pages memorised"), "{skipped}");
}

#[test]
fn only_quran_deeds_open_the_page() {
    let today = shell(DataMode::Demo, Screen::Sheet, "en", None);
    // Reading, memorising and revising.
    assert_eq!(today.matches("class=\"quran-open\"").count(), 3, "{today}");
    assert!(today.contains("Open Quran tracking"), "{today}");
}

#[test]
fn the_page_shows_progress_and_speaks_every_cell() {
    let html = page("en", Some(last_juz()));
    assert!(html.contains("quran-amount\">23</"), "{html}");
    assert!(html.contains("of 604 pages memorised"), "{html}");
    // The thirty juz, and the one that is open, which is the first one not
    // wholly memorised going from An Naas.
    assert!(
        html.contains("aria-label=\"Juz 30, memorised, some pages have no date\""),
        "{html}"
    );
    assert!(
        html.contains("aria-label=\"Juz 1, not memorised\""),
        "{html}"
    );
    assert!(html.contains("Juz 29: 0 of 20 pages memorised"), "{html}");
    assert!(
        html.contains("aria-label=\"Page 562, not memorised\""),
        "{html}"
    );
    assert!(html.contains("Seen in the last 7 days"), "{html}");
    assert!(html.contains("Seen 8 to 30 days ago"), "{html}");
    assert!(html.contains("Over 30 days ago, or no date"), "{html}");
    // One tab stop in each grid.
    assert_eq!(html.matches("tabindex=\"0\"").count(), 2, "{html}");
    assert_eq!(html.matches("aria-label=\"Juz ").count(), 30, "{html}");
    assert!(html.contains("tanzil.net"), "{html}");
}

#[test]
fn the_page_reads_in_arabic_with_its_plurals() {
    let html = page("ar", Some(last_juz()));
    assert!(html.contains("من ٦٠٤ صفحات محفوظة"), "{html}");
    assert!(html.contains("aria-label=\"الجزء ١، غير محفوظ\""), "{html}");
    assert!(html.contains("محفوظ ٠ من ٢٠ صفحةً"), "{html}");
}

#[test]
fn the_first_visit_asks_what_was_memorised_before() {
    for language in ["en", "ar"] {
        let html = page(language, None);
        assert!(html.contains("<dialog"), "{html}");
        assert!(html.contains("id=\"quran-question\""), "{html}");
    }
    let html = page("en", None);
    for text in [
        "What had you already memorised?",
        "From An Naas back",
        "From Al Faatiha",
        "I will choose myself",
        "I reached surah (all of it)",
        "An-Naas",
        "Skip",
        "Marked as memorised: 0 pages",
    ] {
        assert!(html.contains(text), "{text}: {html}");
    }
    assert!(!html.contains(">Cancel<"), "{html}");
    // One way is chosen, the usual end, and only its field shows.
    assert_eq!(
        html.matches("name=\"quran-before-way\"").count(),
        3,
        "{html}"
    );
    assert_eq!(chosen_way(&html), "From An Naas back", "{html}");
    assert_eq!(html.matches("<select").count(), 1, "{html}");
    assert!(!html.contains("class=\"quran-surah\""), "{html}");
    assert!(!html.contains("class=\"quran-pick\""), "{html}");

    // Asked once: a skip is an answer too.
    for before in [HalfAyahs::default(), last_juz()] {
        let html = page("en", Some(before));
        assert!(!html.contains("<dialog"), "{html}");
    }
}

/// The text of the way that is checked.
fn chosen_way(html: &str) -> &str {
    let ways = html.split("name=\"quran-before-way\"").skip(1);
    let mut checked = ways.filter(|way| way.split('>').next().unwrap().contains("checked=true"));
    let way = checked.next().unwrap_or_default();
    assert!(checked.next().is_none(), "{html}");
    let text = way.split_once('>').map_or("", |(_, rest)| rest);
    text.split('<').find(|part| !part.is_empty()).unwrap_or("")
}

/// A sheet of the page on its own.
#[derive(Clone, PartialEq)]
enum Sheet {
    /// The question opened again over this answer.
    Question(HalfAyahs),
    /// The plan of someone with this answer and no plan yet.
    Plan(HalfAyahs),
}

#[component]
fn OneSheet(sheet: Sheet) -> Element {
    use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
    let store = use_hook(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
    let state = use_signal(|| {
        let mut app = AppState::start(store.as_ref(), day(), crate::starter::slot_order());
        app.data.settings.language = "en".into();
        let (Sheet::Question(ranges) | Sheet::Plan(ranges)) = &sheet;
        let log = QuranLog {
            kind: QuranLogKind::Before,
            day: None,
            ranges: ranges.clone(),
        };
        let entry = QuranLogEntry::new(QuranLogId::BEFORE, log, Vec::new(), app.today);
        app.data
            .set_quran_log(QuranLogId::BEFORE, Some(entry.unwrap()), 1)
            .unwrap();
        app
    });
    let store = use_signal(|| store);
    use_context_provider(|| state);
    use_context_provider(|| Actions::new(state, store));
    match sheet {
        Sheet::Question(_) => rsx! { BeforeQuestion { first: false, on_close: |_| {} } },
        Sheet::Plan(_) => rsx! { PlanDialog { first: true, on_close: |()| {} } },
    }
}

fn sheet(sheet: Sheet) -> String {
    let mut dom = VirtualDom::new_with_props(OneSheet, OneSheetProps { sheet });
    dom.rebuild_in_place();
    drawn(&dom)
}

// Opening and saving an old answer never loses anything, and the total above
// Save is what will be saved.
#[test]
fn a_saved_answer_opens_on_the_way_that_holds_all_of_it() {
    let one_run = sheet(Sheet::Question(last_juz()));
    assert_eq!(chosen_way(&one_run), "From An Naas back", "{one_run}");
    assert!(one_run.contains("selected=true>78. An-Naba<"), "{one_run}");
    assert!(
        one_run.contains("Marked as memorised: 23 pages"),
        "{one_run}"
    );

    let data = crate::quran::data().unwrap();
    let juz_one = data.mushaf.juz(1);
    let both_ends = HalfAyahs::new(last_juz().ranges().iter().cloned().chain(juz_one));
    let mixed = sheet(Sheet::Question(both_ends));
    assert_eq!(chosen_way(&mixed), "I will choose myself", "{mixed}");
    assert!(mixed.contains("Marked as memorised: 44 pages"), "{mixed}");
    assert_eq!(
        mixed.matches("class=\"quran-surah\"").count(),
        114,
        "{mixed}"
    );
    assert_eq!(mixed.matches("class=\"quran-pick\"").count(), 30, "{mixed}");
    assert!(!mixed.contains("<select"), "{mixed}");
}

/// The whole surahs from Al Faatiha to the end of Al Baqarah.
fn first_two_surahs() -> HalfAyahs {
    let data = crate::quran::data().unwrap();
    data.mushaf.surah_run(Direction::FromStart, 2)
}

#[test]
fn the_plan_starts_where_the_saved_answer_does() {
    let checked = |html: String| {
        let radios = html.split("name=\"quran-direction\"").skip(1);
        let on: Vec<bool> = radios
            .map(|radio| radio.split('>').next().unwrap().contains("checked=true"))
            .collect();
        on
    };
    assert_eq!(checked(sheet(Sheet::Plan(last_juz()))), [true, false]);
    assert_eq!(
        checked(sheet(Sheet::Plan(first_two_surahs()))),
        [false, true]
    );
}

// The surah named is counted to its end, or all of it, and the label says so.
#[test]
fn the_surah_field_says_the_surah_is_counted_whole() {
    let from_end = sheet(Sheet::Question(last_juz()));
    assert!(
        from_end.contains(">I reached surah (all of it)<"),
        "{from_end}"
    );
    let from_start = sheet(Sheet::Question(first_two_surahs()));
    assert!(
        from_start.contains(">I reached the end of surah<"),
        "{from_start}"
    );
}

// Save would write "nothing" over the answer, so it waits for a surah.
#[test]
fn an_end_with_no_surah_has_nothing_to_save() {
    let save = |html: &str| {
        let before = html.split(">Save<").next().unwrap();
        before.rsplit('<').next().unwrap().contains("disabled=true")
    };
    let none = sheet(Sheet::Question(HalfAyahs::default()));
    assert!(save(&none), "{none}");
    let named = sheet(Sheet::Question(last_juz()));
    assert!(!save(&named), "{named}");
}

/// The elements of a drawn page by their id, so that a test can click them as
/// a person would.
#[derive(Default)]
struct Clicks(HashMap<String, ElementId>);

impl WriteMutations for Clicks {
    fn set_attribute(
        &mut self,
        name: &'static str,
        _: Option<&'static str>,
        value: &AttributeValue,
        id: ElementId,
    ) {
        if let ("id", AttributeValue::Text(text)) = (name, value) {
            self.0.insert(text.clone(), id);
        }
    }

    fn append_children(&mut self, _: ElementId, _: usize) {}
    fn assign_node_id(&mut self, _: &'static [u8], _: ElementId) {}
    fn create_placeholder(&mut self, _: ElementId) {}
    fn create_text_node(&mut self, _: &str, _: ElementId) {}
    fn load_template(&mut self, _: Template, _: usize, _: ElementId) {}
    fn replace_node_with(&mut self, _: ElementId, _: usize) {}
    fn replace_placeholder_with_nodes(&mut self, _: &'static [u8], _: usize) {}
    fn insert_nodes_after(&mut self, _: ElementId, _: usize) {}
    fn insert_nodes_before(&mut self, _: ElementId, _: usize) {}
    fn set_node_text(&mut self, _: &str, _: ElementId) {}
    fn create_event_listener(&mut self, _: &'static str, _: ElementId) {}
    fn remove_event_listener(&mut self, _: &'static str, _: ElementId) {}
    fn remove_node(&mut self, _: ElementId) {}
    fn push_root(&mut self, _: ElementId) {}
}

/// The demo's page, to click through.
struct Clicked {
    dom: VirtualDom,
    ids: Clicks,
}

impl Clicked {
    fn demo() -> Self {
        dioxus::html::set_event_converter(Box::new(dioxus::html::SerializedHtmlEventConverter));
        // A change reads the phone's date, so a log made here is of that day.
        let today = crate::platform::today_with_settings(&Default::default()).unwrap();
        let props = DemoProps {
            read_only: false,
            today,
        };
        let mut dom = VirtualDom::new_with_props(Demo, props);
        let mut ids = Clicks::default();
        dom.rebuild(&mut ids);
        Self { dom, ids }
    }

    fn click(&mut self, id: &str) {
        let element = *self.ids.0.get(id).unwrap_or_else(|| panic!("no {id}"));
        let data = PlatformEventData::new(Box::new(SerializedMouseData::default()));
        let event = Event::new(Rc::new(data) as Rc<dyn Any>, true);
        self.dom.runtime().handle_event("click", event, element);
        self.dom.render_immediate(&mut self.ids);
    }

    fn html(&self) -> String {
        drawn(&self.dom)
    }

    /// The line about the open juz.
    fn juz_line(&self) -> String {
        let html = self.html();
        let line = html.split("class=\"quran-juz-line\">").nth(1).unwrap();
        line.split('<').next().unwrap().to_owned()
    }

    /// The first page square of the open juz that is not wholly memorised.
    fn page_to_memorise(&self) -> u32 {
        let html = self.html();
        let squares = html.split("id=\"quran-page-").skip(1);
        let mut open = squares.filter(|square| {
            !square
                .split('>')
                .next()
                .unwrap()
                .contains("data-held=\"all\"")
        });
        let number = open.next().unwrap().split('"').next().unwrap();
        number.parse().unwrap()
    }
}

// Tap, choose, confirm, and Undo is beside the grid.
#[test]
fn a_tapped_page_goes_straight_to_the_confirm() {
    let mut page = Clicked::demo();
    let square = page.page_to_memorise();
    page.click(&format!("quran-page-{square}"));
    let html = page.html();
    assert!(!html.contains("id=\"quran-pick\""), "{html}");
    let sheet = html
        .split("id=\"quran-confirm\"")
        .nth(1)
        .expect("a confirm");
    let sheet = sheet.split("</dialog>").next().unwrap();
    // What was done, then how much of the page, then what it changes.
    let kind = sheet.find("name=\"quran-kind\"").expect(sheet);
    let part = sheet.find("value=\"first\"").expect(sheet);
    let lines = sheet.find("class=\"quran-lines\"").expect(sheet);
    assert!(kind < part && part < lines, "{sheet}");

    page.click("quran-confirm-save");
    let html = page.html();
    assert!(!html.contains("id=\"quran-confirm\""), "{html}");
    // One undo, under the juz line and above the page squares.
    assert_eq!(html.matches("id=\"quran-undo\"").count(), 1, "{html}");
    let at = |mark: &str| html.find(mark).unwrap_or_else(|| panic!("{mark}: {html}"));
    assert!(at("class=\"quran-juz-line\"") < at("id=\"quran-undo\""));
    assert!(at("id=\"quran-undo\"") < at("id=\"quran-page-"));
}

// Finishing a juz would otherwise open the next one under the person's hand.
#[test]
fn a_juz_logged_from_the_grid_stays_open() {
    let mut page = Clicked::demo();
    let open = page.juz_line();
    let name = open.split(':').next().unwrap().to_owned();
    page.click("quran-log-juz");
    assert!(page.html().contains("id=\"quran-confirm\""), "{open}");
    page.click("quran-confirm-save");
    assert!(
        page.juz_line().starts_with(&format!("{name}:")),
        "{name}: {}",
        page.juz_line()
    );
}

// A save from a card still offers Undo at the top.
#[test]
fn a_log_from_a_card_is_undone_at_the_top() {
    let mut page = Clicked::demo();
    page.click("quran-memorise");
    page.click("quran-confirm-save");
    let html = page.html();
    assert_eq!(html.matches("id=\"quran-undo\"").count(), 1, "{html}");
    let at = |mark: &str| html.find(mark).unwrap_or_else(|| panic!("{mark}: {html}"));
    assert!(at("id=\"quran-undo\"") < at("class=\"quran-juz-line\""));
    // Both places are in the page before there is anything to say.
    assert_eq!(
        Clicked::demo()
            .html()
            .matches("class=\"quran-status\"")
            .count(),
        2
    );
}

#[test]
fn the_answer_can_be_opened_again() {
    let empty = page("en", Some(HalfAyahs::default()));
    assert!(empty.contains("Add what I had memorised before"), "{empty}");
    let held = page("en", Some(last_juz()));
    assert!(
        held.contains("Change what I had memorised before"),
        "{held}"
    );
}

#[test]
fn the_page_sits_under_today_in_the_navigation() {
    let html = page("en", Some(last_juz()));
    // The rail and the tab bar, both on Today.
    let current: Vec<&str> = html
        .split("aria-current=\"page\"")
        .skip(1)
        .filter_map(|rest| rest.split("</button>").next())
        .collect();
    assert_eq!(current.len(), 2, "{html}");
    assert!(
        current.iter().all(|item| item.contains(">Today<")),
        "{current:?}"
    );
}

#[test]
fn the_memorising_direction_comes_from_the_plan_or_else_the_data() {
    let today = werdy_core::WerdyDay::new(2026, 12, 24).unwrap();
    let store = MemoryStore::default();
    let mut app = AppState::start(&store, today, crate::starter::slot_order());
    assert_eq!(app.quran_direction(), Direction::FromEnd);
    for (planned, expected) in [
        ("from_faatiha", Direction::FromStart),
        // A key this version does not know.
        ("from_the_middle", Direction::FromEnd),
    ] {
        app.data.settings.quran_plan.direction = Some(planned.into());
        assert_eq!(app.quran_direction(), expected, "{planned}");
    }
}

// Answered and then skipped the plan: what comes next goes on from the answer.
#[test]
fn with_no_plan_the_saved_answer_says_the_direction() {
    let data = crate::quran::data().unwrap();
    let store = MemoryStore::default();
    let juz_one = data.mushaf.juz(1);
    let mixed = HalfAyahs::new(last_juz().ranges().iter().cloned().chain(juz_one));
    for (answer, expected) in [
        (first_two_surahs(), Direction::FromStart),
        (last_juz(), Direction::FromEnd),
        (mixed, Direction::FromEnd),
    ] {
        let mut app = AppState::start(&store, day(), crate::starter::slot_order());
        app.save_memorised_before(&store, None, answer);
        assert_eq!(app.quran_direction(), expected);
        // A saved plan says it itself.
        app.data.settings.quran_plan.direction = Some("from_naas".into());
        assert_eq!(app.quran_direction(), Direction::FromEnd);
    }
}

thread_local! {
    static HELD: Cell<Option<(Signal<AppState>, Signal<QuranUi>)>> = const { Cell::new(None) };
}

fn day() -> werdy_core::WerdyDay {
    werdy_core::WerdyDay::new(2026, 12, 1).unwrap()
}

/// The page on its own, with a hold on its state so that a test can change it
/// while the page is open.
#[component]
fn Alone() -> Element {
    use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
    let store = use_hook(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
    let state = use_signal(|| {
        let mut app = AppState::start(store.as_ref(), day(), crate::starter::slot_order());
        app.data.settings.language = "en".into();
        app.screen = Screen::Quran;
        app
    });
    let store = use_signal(|| store);
    use_context_provider(|| state);
    use_context_provider(|| Actions::new(state, store));
    let ui = use_context_provider(|| {
        Signal::new(QuranUi {
            opener: Some("quran-open-1".into()),
        })
    });
    HELD.set(Some((state, ui)));
    let screen = state.read().screen;
    rsx! {
        if screen == Screen::Quran {
            QuranScreen {}
        }
    }
}

/// The page, drawn once, and its state and opener.
fn alone() -> (VirtualDom, Signal<AppState>, Signal<QuranUi>) {
    let mut dom = VirtualDom::new(Alone);
    dom.rebuild_in_place();
    let (state, ui) = HELD.get().unwrap();
    (dom, state, ui)
}

/// Changes the state, then draws what changed.
fn change(dom: &mut VirtualDom, mut state: Signal<AppState>, edit: impl FnOnce(&mut AppState)) {
    dom.in_runtime(|| edit(&mut state.write()));
    dom.render_immediate(&mut dioxus::core::NoOpMutations);
}

#[test]
fn an_answer_that_arrives_does_not_turn_the_open_question_into_another() {
    let (mut dom, state, _) = alone();
    let asked = drawn(&dom);
    assert!(asked.contains(">Skip<"), "{asked}");

    change(&mut dom, state, |app| {
        let log = QuranLog {
            kind: QuranLogKind::Before,
            day: None,
            ranges: last_juz(),
        };
        let entry = QuranLogEntry::new(QuranLogId::BEFORE, log, Vec::new(), app.today);
        app.data
            .set_quran_log(QuranLogId::BEFORE, Some(entry.unwrap()), 1)
            .unwrap();
    });

    let after = drawn(&dom);
    assert!(after.contains("quran-amount\">23<"), "it arrived: {after}");
    assert!(after.contains(">Skip<"), "{after}");
    assert!(!after.contains(">Cancel<"), "{after}");
    assert!(after.contains("disabled=true>Save<"), "{after}");
}

// Otherwise the focus would jump to the deed or the card much later.
#[test]
fn only_leaving_for_today_keeps_what_gets_the_focus_back() {
    for (to, kept) in [
        (Screen::Sheet, true),
        (Screen::Reports, false),
        (Screen::Settings, false),
    ] {
        let (mut dom, state, ui) = alone();

        change(&mut dom, state, |app| app.show_screen(to));

        assert_eq!(
            dom.in_runtime(|| ui.peek().opener.is_some()),
            kept,
            "{to:?}"
        );
    }
}

#[test]
fn back_returns_to_settings_when_the_page_was_opened_there() {
    use crate::state::SettingsPage;

    let from_settings = Screen::SettingsPage(SettingsPage::Quran);
    assert_eq!(super::back_to(from_settings), Screen::Settings);
    assert_eq!(super::back_to(Screen::Quran), Screen::Sheet);
}

/// A watched person's sheet, inside the app.
#[component]
fn Watched() -> Element {
    use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
    use_context_provider(|| Signal::new("morning"));
    use_context_provider(|| Signal::new(QuranUi::default()));
    let records = use_hook(|| {
        let catalog = crate::editor_data::catalog().unwrap();
        let rule = crate::starter::rule(catalog.deed("quran_reading").unwrap()).unwrap();
        let mut records = werdy_store::OwnerData {
            setup: werdy_store::SetupState {
                first_run_complete: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let id = records.next_deed_id();
        records.last_deed_id = id.0;
        records.deeds.push(Deed::new(id, day(), rule));
        records
            .setup
            .starter_keys
            .insert(id, "quran_reading".into());
        let log = QuranLog {
            kind: QuranLogKind::Before,
            day: None,
            ranges: last_juz(),
        };
        let entry = QuranLogEntry::new(QuranLogId::BEFORE, log, Vec::new(), day());
        records
            .set_quran_log(QuranLogId::BEFORE, Some(entry.unwrap()), 1)
            .unwrap();
        records
    });
    rsx! {
        ReadOnlyRecords { records, language: "en", today: day() }
    }
}

#[test]
fn a_watched_persons_sheet_has_no_way_into_the_page() {
    let mut dom = VirtualDom::new(Watched);
    dom.rebuild_in_place();
    // The watched records land after the first draw.
    dom.render_immediate(&mut dioxus::core::NoOpMutations);
    let sheet = drawn(&dom);

    assert!(sheet.contains("deed-name-1"), "{sheet}");
    // The page itself can be opened, from its own button.
    assert!(sheet.contains(">Quran tracking</button>"), "{sheet}");
    assert!(!sheet.contains("class=\"quran-open\""), "{sheet}");
    assert!(!sheet.contains("class=\"quran-card\""), "{sheet}");
}

/// The demo's records as someone else sees them: the page with its sample
/// logs, read only or not.
#[component]
fn Demo(read_only: bool, today: werdy_core::WerdyDay) -> Element {
    use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
    let store = use_hook(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
    let state = use_signal(|| {
        let mut app = AppState::start(store.as_ref(), today, crate::starter::slot_order());
        app.data = crate::demo::demo_records(today).unwrap().into();
        app.data.settings.language = "en".into();
        app.screen = Screen::Quran;
        app.save_to(store.as_ref());
        app
    });
    let store = use_signal(|| store);
    use_context_provider(|| state);
    use_context_provider(|| {
        if read_only {
            Actions::read_only(state, store)
        } else {
            Actions::new(state, store)
        }
    });
    use_context_provider(|| ReadOnly(read_only));
    use_context_provider(|| Signal::new(QuranUi::default()));
    rsx! {
        QuranScreen {}
    }
}

fn demo_page(read_only: bool) -> String {
    let today = day();
    let mut dom = VirtualDom::new_with_props(Demo, DemoProps { read_only, today });
    dom.rebuild_in_place();
    drawn(&dom)
}

#[test]
fn a_watched_page_shows_progress_and_logs_and_no_controls() {
    let own = demo_page(false);
    for shown in [
        "id=\"quran-memorise\"",
        "id=\"quran-revise\"",
        "id=\"quran-log-other\"",
        "id=\"quran-plan-open\"",
        ">Delete<",
        "id=\"quran-log-juz\"",
        "Tap a page to log that you memorised or revised it",
    ] {
        assert!(own.contains(shown), "{shown}: {own}");
    }
    // A page is a button to its owner.
    assert!(page_cell_tags(&own).all(|tag| tag == "button"), "{own}");
    // And its name is followed by what a tap does.
    assert!(own.contains("id=\"quran-tap-page\""), "{own}");
    let described = own.matches("aria-describedby=\"quran-tap-page\"").count();
    assert_eq!(described, own.matches("id=\"quran-page-").count(), "{own}");

    let watched = demo_page(true);
    assert!(watched.contains("of 604 pages memorised"), "{watched}");
    assert!(watched.contains("class=\"quran-lines\""), "{watched}");
    for control in [
        "quran-memorise",
        "quran-revise",
        "quran-log-other",
        "quran-plan-open",
        "quran-before",
        ">Delete<",
        "<dialog",
        "<input",
        "<select",
        "quran-log-juz",
        "Tap a page",
    ] {
        assert!(!watched.contains(control), "{control}: {watched}");
    }
    assert!(
        page_cell_tags(&watched).all(|tag| tag == "span"),
        "{watched}"
    );
}

/// The element each page square of the grid is drawn as.
fn page_cell_tags(html: &str) -> impl Iterator<Item = &str> {
    let mut before = html.split("id=\"quran-page-").peekable();
    assert!(html.matches("id=\"quran-page-").count() > 1, "{html}");
    std::iter::from_fn(move || {
        let part = before.next()?;
        before.peek()?;
        let open = &part[part.rfind('<')? + 1..];
        open.split(' ').next()
    })
}

// The surah to finish comes first, and pages not in the portion are not named.
#[test]
fn the_memorise_card_says_exactly_what_to_read() {
    let html = demo_page(false);
    assert!(
        html.contains("Al-Qiyaama 37 to 40 · Al-Muddaththir 1 to 7 · pages 575, 578 · 0.5 pages"),
        "{html}"
    );
}

/// The line after a confirm, when the last write worked or not.
#[component]
fn AfterConfirm(failed: bool) -> Element {
    use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
    let store = use_hook(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
    let logged = use_hook(|| {
        let mut app = AppState::start(store.as_ref(), day(), crate::starter::slot_order());
        app.data.settings.language = "en".into();
        let data = &crate::quran::data().unwrap().mushaf;
        let log = NewLog {
            kind: QuranLogKind::Memorised,
            ranges: HalfAyahs::new(data.page(2)),
            day: day(),
            reading: false,
        };
        let undo = app.log_quran(store.as_ref(), &log).unwrap();
        app.save_status = if failed {
            SaveStatus::SaveFailed
        } else {
            SaveStatus::Saved
        };
        (app, undo)
    });
    let state = use_signal(|| logged.0.clone());
    let undo = use_signal(|| {
        Some(Confirmed {
            undo: logged.1.clone(),
            tapped: None,
        })
    });
    let store = use_signal(|| store);
    use_context_provider(|| state);
    use_context_provider(|| Actions::new(state, store));
    rsx! {
        Saved { undo, by_grid: false }
    }
}

#[test]
fn saved_is_not_said_when_the_write_failed() {
    for failed in [false, true] {
        let mut dom = VirtualDom::new_with_props(AfterConfirm, AfterConfirmProps { failed });
        dom.rebuild_in_place();
        let html = drawn(&dom);
        assert_eq!(!html.contains(">Saved.<"), failed, "{html}");
        assert_eq!(html.contains("role=\"alert\""), failed, "{html}");
        // Undo is offered either way.
        assert!(html.contains("id=\"quran-undo\""), "{html}");
    }
}

// Without a mark of its own the list of pages reads from the left, and
// 575, 578 shows as 578, 575.
#[test]
fn the_arabic_list_of_pages_reads_from_the_right() {
    let joined = crate::i18n::Texts::load().get(
        crate::i18n::Language::Arabic,
        "quran-pages-join",
        &[("list", "a".into()), ("next", "b".into())],
    );
    assert!(joined.contains("\u{200F}،"), "{joined:?}");
}

// Otherwise opening the section later would move the focus to the name.
#[test]
fn a_folded_section_forgets_the_name_that_opened_the_page() {
    fn app() -> Element {
        use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
        let today = day();
        let state = use_signal(|| {
            let catalog = crate::editor_data::catalog().unwrap();
            let rule = crate::starter::rule(catalog.deed("quran_reading").unwrap()).unwrap();
            let slot = rule.slot.clone();
            let mut app = AppState::start(&MemoryStore::default(), today, vec![slot]);
            app.data.setup.first_run_complete = true;
            app.data.deeds.push(Deed::new(DeedId(1), today, rule));
            app.data
                .setup
                .starter_keys
                .insert(DeedId(1), "quran_reading".into());
            app.tap(DeedId(1), Tap::Done);
            app
        });
        let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
        use_context_provider(|| state);
        use_context_provider(|| Actions::new(state, store));
        use_context_provider(|| Signal::new("morning"));
        use_context_provider(|| {
            Signal::new(QuranUi {
                opener: Some("quran-open-1".into()),
            })
        });
        crate::ui::sheet::provide_fold_choices(today);
        rsx! { crate::ui::sheet::Sheet {} }
    }

    let mut dom = VirtualDom::new(app);
    dom.rebuild_in_place();
    assert!(!drawn(&dom).contains("quran-open-1"));
    let ui = dom.in_scope(ScopeId::APP, consume_context::<Signal<QuranUi>>);
    assert_eq!(
        dom.in_scope(ScopeId::APP, || ui.peek().opener.clone()),
        None
    );
}

/// The card on Today can be hidden from the Quran page (Ahmed, 2026-12-25).
/// Hiding it keeps the page, its switch and its history. The start value
/// can only be set outside the browser build, which reads real storage.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_hidden_card_leaves_today_and_the_page_stays() {
    use crate::ui::today_quran::{START_FOR_TESTS, TodayQuran};
    let with = |choice| {
        START_FOR_TESTS.with(|start| start.set(choice));
        let today = shell(DataMode::Demo, Screen::Sheet, "en", Some(last_juz()));
        let page = shell(DataMode::Demo, Screen::Quran, "en", Some(last_juz()));
        START_FOR_TESTS.with(|start| start.set(TodayQuran::Shown));
        (today, page)
    };
    let (today, page) = with(TodayQuran::Shown);
    assert!(today.contains("class=\"quran-card\""), "{today}");
    assert!(page.contains("id=\"quran-today-switch\""), "{page}");
    assert!(switch_on(&page), "{page}");

    let (today, page) = with(TodayQuran::Hidden);
    assert!(!today.contains("class=\"quran-card\""), "{today}");
    assert!(page.contains("quran-screen"), "{page}");
    assert!(page.contains("Show on Today"), "{page}");
    assert!(!switch_on(&page), "{page}");
}

/// Whether the Today switch on the Quran page is on.
#[cfg(not(target_arch = "wasm32"))]
fn switch_on(page: &str) -> bool {
    let start = page.find("id=\"quran-today-switch\"").unwrap();
    let tag_start = page[..start].rfind('<').unwrap();
    let tag_end = start + page[start..].find('>').unwrap();
    page[tag_start..tag_end].contains("checked=true")
}

#[test]
fn the_today_switch_reads_in_arabic_too() {
    let page = page("ar", Some(last_juz()));
    assert!(page.contains("أظهر بطاقتها في صفحة اليوم"), "{page}");
    assert!(page.contains("متابعة القرآن اختيارية"), "{page}");
}

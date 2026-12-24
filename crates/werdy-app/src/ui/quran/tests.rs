//! The Quran page as the shell draws it (issue #530).

// A set of one range is meant, not the numbers in it.
#![allow(clippy::single_range_in_vec_init, clippy::unwrap_used)]

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use werdy_core::{Deed, Direction, HalfAyahs, QuranLog, QuranLogEntry, QuranLogId, QuranLogKind};
use werdy_store::{Digits, MemoryStore, Store};

use super::direction;
use crate::account::AccountStore;
use crate::account::storage::MemoryVault;
use crate::platform::DataMode;
use crate::state::{AppState, Screen};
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
        state.data.first_run_complete = true;
        state.data.settings.language = given.language.into();
        if given.language == "ar" {
            state.data.settings.digits = Digits::ArabicIndic;
        }
        state.screen = given.screen;
        // The demo keeps this deed; an empty account gets it here.
        if !state
            .data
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
            state.data.starter_keys.insert(id, "quran_reading".into());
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
    dioxus_ssr::render(&dom)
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

// Until 0.9.5 ships, nothing of the page shows outside the demo.
#[test]
fn the_quran_page_shows_in_the_demo_only() {
    for (mode, shown) in [(DataMode::Normal, false), (DataMode::Demo, true)] {
        // Even someone whose records hold a log, as a sync could leave them.
        let today = shell(mode, Screen::Sheet, "en", Some(last_juz()));
        assert!(today.contains("today-card"), "{mode:?}: {today}");
        assert_eq!(today.contains("class=\"quran-open\""), shown, "{mode:?}");
        assert_eq!(today.contains("class=\"quran-card\""), shown, "{mode:?}");

        let screen = shell(mode, Screen::Quran, "en", None);
        assert_eq!(screen.contains("quran-screen"), shown, "{mode:?}");
        assert_eq!(screen.contains("quran-before"), shown, "{mode:?}");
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
    assert_eq!(today.matches("class=\"quran-open\"").count(), 1, "{today}");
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
        "From An Naas back to surah",
        "From Al Faatiha to the end of surah",
        "An-Naas",
        "Find a surah",
        "Skip",
        "Marked as memorised: 0 pages",
    ] {
        assert!(html.contains(text), "{text}: {html}");
    }
    assert!(!html.contains(">Cancel<"), "{html}");
    // Every data direction has its own field, and every surah a toggle.
    assert_eq!(html.matches("<select").count(), 2, "{html}");
    assert_eq!(html.matches("class=\"quran-surah\"").count(), 114, "{html}");

    // Asked once: a skip is an answer too.
    for before in [HalfAyahs::default(), last_juz()] {
        let html = page("en", Some(before));
        assert!(!html.contains("<dialog"), "{html}");
    }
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
    let data = crate::quran::data().unwrap();
    let today = werdy_core::WerdyDay::new(2026, 12, 24).unwrap();
    let store = MemoryStore::default();
    let mut app = AppState::start(&store, today, crate::starter::slot_order());
    assert_eq!(direction(data, &app), Direction::FromEnd);
    for (planned, expected) in [
        ("from_faatiha", Direction::FromStart),
        // A key this version does not know.
        ("from_the_middle", Direction::FromEnd),
    ] {
        app.data.settings.quran_plan.direction = Some(planned.into());
        assert_eq!(direction(data, &app), expected, "{planned}");
    }
}

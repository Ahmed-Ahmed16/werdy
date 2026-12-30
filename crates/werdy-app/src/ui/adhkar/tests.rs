//! What the card and the screen show, as rendered pages.

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use werdy_core::{Deed, WerdyDay};
use werdy_store::{AdhkarPhone, DeedName, MemoryStore, MemoryText, Store};

use super::*;
use crate::state::Tap;
use crate::ui::context::Actions;
use crate::ui::sharing::ReadOnly;

/// One page to render.
#[derive(Clone, Default)]
struct Case {
    english: bool,
    card: bool,
    list: &'static str,
    open: Option<&'static str>,
    /// Look at yesterday on Today.
    past: bool,
    read_only: bool,
    /// Lines of the list already read.
    read: Vec<String>,
    tashkil_off: bool,
    at_hundreds: bool,
    /// Starter deeds on the sheet, each with its mark today.
    deeds: Vec<(&'static str, Option<Tap>)>,
    /// Render what the name of the first deed opens, not a page.
    link: bool,
    /// Lines tapped this many times, after `read`.
    taps: Vec<(&'static str, u32)>,
}

thread_local! {
    static CASE: RefCell<Case> = RefCell::default();
}

fn today() -> Result<WerdyDay, werdy_core::Error> {
    WerdyDay::new(2026, 12, 24)
}

/// The dhikr of a list, in shown order.
fn lines(list: &str) -> Vec<werdy_core::ListDhikr> {
    let data = crate::adhkar::data().expect("adhkar");
    let list = data
        .lists
        .iter()
        .find(|entry| entry.key == list)
        .expect("list");
    crate::adhkar::in_order(&data.hundreds, list)
}

/// Every needed line of a list but the last `left`.
fn needed_but(list: &str, left: usize) -> Vec<String> {
    let needed: Vec<String> = lines(list)
        .into_iter()
        .filter(|dhikr| dhikr.required)
        .map(|dhikr| dhikr.key)
        .collect();
    needed[..needed.len() - left].to_vec()
}

#[allow(clippy::unwrap_used)]
fn add_deed(app: &mut AppState, key: &str, tap: Option<Tap>) {
    let starter = crate::editor_data::catalog().unwrap().deed(key).unwrap();
    let id = app.data.next_deed_id();
    app.data.last_deed_id = id.0;
    let rule = crate::starter::rule(starter).unwrap();
    app.data.deeds.push(Deed::new(id, today().unwrap(), rule));
    app.data.setup.starter_keys.insert(id, key.to_owned());
    let name = DeedName::Key(starter.name.clone());
    app.data.names.insert(id, name);
    if let Some(tap) = tap {
        app.tap(id, tap);
    }
}

#[allow(clippy::unwrap_used)]
fn harness() -> Element {
    let case = CASE.with(|case| case.borrow().clone());
    use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
    let state = use_signal(|| {
        let mut app = AppState::start(&MemoryStore::default(), today().unwrap(), Vec::new());
        app.data.settings.language = if case.english { "en" } else { "ar" }.to_owned();
        app.data.settings.digits = werdy_store::Digits::Western;
        app.data.setup.first_run_complete = true;
        for &(key, tap) in &case.deeds {
            add_deed(&mut app, key, tap);
        }
        if case.past {
            app.show_previous_day();
        }
        app
    });
    use_context_provider(|| state);
    let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
    use_context_provider(|| Actions::new(state, store));
    if case.read_only {
        use_context_provider(|| ReadOnly(true));
    }
    use_context_provider(|| {
        Signal::new(AdhkarUi {
            list: case.list.to_owned(),
            open: case.open.map(str::to_owned),
            at_hundreds: case.at_hundreds,
            ..AdhkarUi::default()
        })
    });
    use_context_provider(|| {
        let phone = AdhkarPhone::new(Rc::new(MemoryText::default()));
        let (_, saved) = phone.update(today().unwrap(), |record| {
            record.prefs.tashkil = case.tashkil_off.then_some(false);
            if !case.list.is_empty() {
                let all = lines(case.list);
                let progress = record.lists.entry(case.list.to_owned()).or_default();
                for key in &case.read {
                    progress.toggle_read(&all, key);
                }
                for &(key, times) in &case.taps {
                    for _ in 0..times {
                        progress.tap(&all, key);
                    }
                }
            }
        });
        saved.unwrap();
        AdhkarHandle(Rc::new(phone))
    });
    if case.link {
        let opens = list_opened_from(&state.read(), state.read().data.deeds[0].id);
        rsx! { "{opens:?}" }
    } else if case.card {
        rsx! { AdhkarCard {} }
    } else {
        rsx! { AdhkarScreen {} }
    }
}

fn rendered(case: Case) -> String {
    CASE.with(|slot| *slot.borrow_mut() = case);
    let mut dom = VirtualDom::new(harness);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
}

/// The card, in English unless `arabic`, after some lines of the morning list.
fn card(arabic: bool, read: Vec<String>) -> String {
    rendered(Case {
        english: !arabic,
        card: true,
        list: "morning",
        read,
        ..Case::default()
    })
}

#[test]
fn the_card_names_both_lists_in_both_languages_and_counts_the_needed_dhikr() {
    let english = card(false, Vec::new());
    for words in [
        "Morning adhkar",
        "Evening adhkar",
        "0 of 21",
        "0 of 19",
        "The hundreds",
        "0 of 3",
        "Start",
    ] {
        assert!(english.contains(words), "missing {words}: {english}");
    }
    let arabic = card(true, Vec::new());
    for words in ["أذكار الصباح", "أذكار المساء", "0 من 21", "المئات", "ابدأ"]
    {
        assert!(arabic.contains(words), "missing {words}: {arabic}");
    }
}

#[test]
fn a_card_line_says_start_continue_or_read() {
    let started = card(false, vec!["m03".into()]);
    assert!(started.contains("1 of 21"));
    assert!(started.contains("Continue"));
    let finished = card(false, needed_but("morning", 0));
    assert!(finished.contains("21 of 21"));
    assert!(finished.contains(">Read<"), "{finished}");
}

#[test]
fn a_deed_name_opens_its_list_only_on_the_own_sheet_today() {
    let own = Case {
        link: true,
        deeds: vec![("morning_adhkar", None)],
        ..Case::default()
    };
    assert_eq!(rendered(own.clone()), "Some(&#34;morning&#34;)");
    let past = Case {
        past: true,
        ..own.clone()
    };
    assert_eq!(rendered(past), "None");
    let watched = Case {
        read_only: true,
        ..own
    };
    assert_eq!(rendered(watched), "None");
}

#[test]
fn the_card_is_only_on_today_and_never_on_followed_records() {
    for case in [
        Case {
            past: true,
            ..Case::default()
        },
        Case {
            read_only: true,
            ..Case::default()
        },
    ] {
        let html = rendered(Case {
            card: true,
            english: true,
            ..case
        });
        assert!(!html.contains("adhkar"), "{html}");
    }
}

fn list_page(read: Vec<String>) -> Case {
    Case {
        english: true,
        list: "morning",
        read,
        ..Case::default()
    }
}

/// The opening tag of the button labelled `label`.
fn button(html: &str, label: &str) -> String {
    let marked = format!("aria-label=\"{label}\"");
    let at = html.find(&marked).unwrap_or_else(|| panic!("no {label}"));
    let open = html[..at].rfind("<button").expect("a button");
    let close = at + html[at..].find('>').expect("a tag end");
    html[open..close].to_owned()
}

/// A button with what is inside it, for a button that holds no other.
fn whole_button(html: &str, label: &str) -> String {
    let start = button(html, label);
    let at = html.find(&start).expect("the button");
    let end = at + html[at..].find("</button>").expect("its end");
    html[at..end].to_owned()
}

#[test]
fn every_dhikr_has_a_named_circle_that_says_whether_it_is_read() {
    let html = rendered(list_page(vec!["m_muawwidhat".into()]));
    let unread = button(&html, "Dhikr 20: آيَةُ الْكُرْسِيِّ");
    assert!(unread.contains("aria-pressed=\"false\""), "{unread}");
    let read = button(&html, "Dhikr 21: الْمُعَوِّذَاتُ");
    assert!(read.contains("aria-pressed=\"true\""), "{read}");
    // 21 in the list and 3 hundreds, whose numbers start again.
    let circles: Vec<_> = html
        .split("<button")
        .filter(|tag| tag.contains("class=\"adhkar-circle\""))
        .collect();
    assert_eq!(circles.len(), 24);
    let pressed = circles
        .iter()
        .filter(|tag| tag.contains("aria-pressed=\"true\""));
    assert_eq!(pressed.count(), 1);
    assert!(html.contains("lang=\"ar\""));
}

/// The text of every section heading, in order.
fn headings(html: &str) -> Vec<String> {
    html.split("<h2 class=\"adhkar-section\"")
        .skip(1)
        .filter_map(|rest| {
            let start = rest.find('>')? + 1;
            let end = rest.find("</h2>")?;
            Some(rest[start..end].to_owned())
        })
        .collect()
}

#[test]
fn each_group_has_its_heading_above_its_first_dhikr_in_both_languages() {
    for (english, list, expected) in [
        (
            true,
            "morning",
            [
                "Asbahna",
                "Said a number of times",
                "Duas",
                "Quran",
                "The hundreds",
            ],
        ),
        (
            false,
            "evening",
            ["أمسينا", "أذكار بعدد", "أدعية", "القرآن", "المئات"],
        ),
    ] {
        let html = rendered(Case {
            english,
            list,
            ..list_page(Vec::new())
        });
        assert_eq!(headings(&html), expected, "{list}");
        // Each heading sits right above the first dhikr of its group.
        let data = crate::adhkar::data().expect("adhkar");
        let items = &data
            .lists
            .iter()
            .find(|l| l.key == list)
            .expect("list")
            .items;
        let mut firsts: Vec<&str> = items
            .iter()
            .enumerate()
            .filter(|(at, item)| *at == 0 || items[at - 1].group != item.group)
            .map(|(_, item)| item.key.as_str())
            .collect();
        firsts.push(&data.hundreds.items[0].key);
        let after: Vec<String> = html
            .split("</h2>")
            .skip(1)
            .take(firsts.len())
            .map(|rest| {
                let row = rest.split('>').next().unwrap_or_default();
                row.split("id=\"")
                    .nth(1)
                    .and_then(|id| id.split('"').next())
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect();
        let expected: Vec<String> = firsts.iter().map(|key| row_id(key)).collect();
        assert_eq!(after, expected, "{list}");
    }
}

#[test]
fn a_jump_to_the_first_dhikr_of_a_group_shows_its_heading() {
    let script = jump_script(&Jump {
        to: row_id("m08"),
        focus: Some(UNDO_ID.to_owned()),
    });
    assert!(script.contains("previousElementSibling"), "{script}");
    assert!(
        script.contains("classList.contains('adhkar-section')"),
        "{script}"
    );
    assert!(
        script.contains(UNDO_ID),
        "the focus still goes where it was asked"
    );
}

#[test]
fn a_line_shows_its_count_and_says_when_it_is_only_a_name() {
    let html = rendered(list_page(Vec::new()));
    assert!(html.contains("7 times"));
    assert!(html.contains("0/7"), "the circle of a counted dhikr");
    assert!(html.contains("Once"));
    assert_eq!(
        html.matches("The name of the dhikr, not its wording")
            .count(),
        1,
        "only the one in the hundreds is still a name"
    );
    assert!(!html.contains("Morning adhkar finished"));
    assert!(html.contains("0 of 21"));
    assert!(html.contains("Start · Left: 21"), "{html}");
    assert!(!dock(&html)[0].1, "nothing to undo");
    assert!(html.contains("role=\"status\""));
}

#[test]
fn the_tashkil_button_carries_its_marks_only_while_they_show() {
    for (tashkil_off, label) in [(false, ">تَشْكِيل<"), (true, ">تشكيل<")] {
        let html = rendered(Case {
            english: false,
            tashkil_off,
            ..list_page(Vec::new())
        });
        assert!(html.contains(label), "missing {label}: {html}");
    }
}

#[test]
fn hiding_the_tashkil_hides_it_in_every_line() {
    let html = rendered(Case {
        tashkil_off: true,
        ..list_page(Vec::new())
    });
    assert!(html.contains("آية الكرسي"));
    assert!(!html.contains('\u{064E}'), "a fatha is still shown");
}

#[test]
fn the_quran_shows_its_words_under_the_name_and_its_source() {
    let data = crate::adhkar::data().expect("adhkar");
    let kursi = data.lists[0]
        .items
        .iter()
        .find(|item| item.key == "m_kursi")
        .expect("Ayat al Kursi");
    for tashkil_off in [false, true] {
        let html = rendered(Case {
            tashkil_off,
            ..list_page(Vec::new())
        });
        let words = if tashkil_off {
            &kursi.plain_text
        } else {
            &kursi.full_text
        };
        assert!(html.contains(words.as_deref().expect("words")), "{html}");
        assert!(html.contains("adhkar-name\""), "{html}");
        // The credit is on About, not under the list.
        assert!(!html.contains("href=\"https://tanzil.net\""), "{html}");
    }
}

#[test]
fn words_with_no_form_without_tashkil_show_as_written_either_way() {
    let data = crate::adhkar::data().expect("adhkar");
    // Al Imran on waking and the end of Al Baqara at sleep, as pasted.
    for (at, list, key) in [(3, "waking", "w_imran"), (2, "sleep", "s_baqara")] {
        let passage = data.lists[at]
            .items
            .iter()
            .find(|item| item.key == key)
            .expect(key);
        assert!(passage.plain_text.is_none(), "{key}");
        let words = passage.full_text.as_deref().expect("words");
        for tashkil_off in [false, true] {
            let html = rendered(Case {
                tashkil_off,
                list,
                ..list_page(Vec::new())
            });
            assert!(html.contains(words), "{key}: {html}");
            assert!(
                !html.contains("The name of the dhikr, not its wording"),
                "{key}: {html}"
            );
        }
    }
}

#[test]
fn check_all_is_offered_while_the_part_on_screen_has_something_unread() {
    let offered = |case: Case| dock(&rendered(case))[1].1;
    assert!(offered(list_page(Vec::new())));
    assert!(!offered(list_page(needed_but("morning", 0))));
    assert!(offered(Case {
        at_hundreds: true,
        ..list_page(needed_but("morning", 0))
    }));
}

thread_local! {
    static READER: std::cell::Cell<Option<Reader>> = const { std::cell::Cell::new(None) };
    /// The list the probe reads, by its place in the data: morning unless set.
    static PROBE_LIST: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A reader of the morning list (or the one `PROBE_LIST` names) with nothing
/// drawn, so a test can call what the buttons call.
#[allow(clippy::unwrap_used)]
fn probe() -> Element {
    let data = crate::adhkar::data().unwrap();
    let day = crate::platform::today_with_settings(&Default::default()).unwrap();
    let phone = use_signal(|| Rc::new(AdhkarPhone::new(Rc::new(MemoryText::default()))));
    READER.set(Some(Reader {
        data,
        list: &data.lists[PROBE_LIST.get()],
        state: use_signal(|| AppState::start(&MemoryStore::default(), day, Vec::new())),
        ui: use_signal(AdhkarUi::default),
        reading: use_signal(|| Reading::open(&phone.peek(), day)),
        phone,
        jump: use_signal(Jump::default),
        chosen: use_signal(|| None),
        placed: use_signal(|| false),
        to_panel: use_signal(|| false),
        marked_here: use_signal(Vec::new),
    }));
    rsx! {}
}

/// Runs `steps` on a new reader, then presses Check all. Returns how many
/// main dhikr and hundreds are read.
fn check_all_after(steps: impl FnOnce(Reader)) -> (usize, usize) {
    let mut dom = VirtualDom::new(probe);
    dom.rebuild_in_place();
    let reader = READER.get().expect("a reader");
    dom.in_scope(ScopeId::APP, || {
        steps(reader);
        reader.check_all(reader.here());
        let progress = reader.progress();
        let read = |hundreds: bool| {
            let lines = reader.order();
            lines
                .iter()
                .filter(|line| (reader.part_of(&line.key) == Part::Hundreds) == hundreds)
                .filter(|line| progress.is_read(line))
                .count()
        };
        (read(false), read(true))
    })
}

#[test]
fn check_all_stays_on_the_chosen_part_after_the_text_size_changes() {
    let read = check_all_after(|reader| {
        reader.show_part(Part::Hundreds);
        reader.set_text_step(3);
    });
    assert_eq!(read, (0, 3));
}

#[test]
fn check_all_stays_on_the_part_of_the_circle_that_was_pressed_last() {
    let hundreds = check_all_after(|reader| {
        for line in reader.check_all_lines(Part::Hundreds) {
            reader.check(&line.key);
        }
    });
    assert_eq!(hundreds, (0, 3));

    let main = check_all_after(|reader| {
        for line in reader.order() {
            if reader.part_of(&line.key) != Part::Hundreds {
                reader.check(&line.key);
            }
        }
    });
    assert_eq!(main, (21, 0));
}

#[test]
fn check_all_takes_the_part_chosen_after_counting_one_of_the_hundreds() {
    let read = check_all_after(|reader| {
        reader.open_counter("h_tasbih");
        reader.tap("h_tasbih");
        reader.close_counter();
        reader.show_part(Part::Group(0));
        reader.set_text_step(3);
    });
    // Check all marks every group of the list, whichever tab was pressed.
    assert_eq!(read, (21, 0));
}

/// The buttons of the bottom bar, each with whether it can be pressed.
fn dock(html: &str) -> Vec<(&'static str, bool)> {
    let dock = html.split("class=\"adhkar-dock\"").nth(1).expect("a dock");
    dock.split("<button")
        .skip(1)
        .map(|button| {
            let tag = &button[..button.find('>').expect("a tag end")];
            let name = ["adhkar-undo", "adhkar-all", "adhkar-go"]
                .into_iter()
                .find(|class| tag.contains(class))
                .expect("a known button");
            (name, !tag.contains("disabled"))
        })
        .collect()
}

#[test]
fn the_bottom_bar_keeps_every_button_in_its_place() {
    let at_start = dock(&rendered(list_page(Vec::new())));
    let all_checked = dock(&rendered(list_page(needed_but("morning", 0))));
    // Disabled buttons are unseen but keep their room, so a second tap never
    // lands on another button.
    assert_eq!(
        at_start,
        [
            ("adhkar-undo", false),
            ("adhkar-all", true),
            ("adhkar-go", true)
        ]
    );
    assert_eq!(
        all_checked,
        [
            ("adhkar-undo", true),
            ("adhkar-all", false),
            ("adhkar-go", false)
        ]
    );
}

#[test]
fn a_finished_list_shows_the_panel_and_the_way_back() {
    let html = rendered(list_page(needed_but("morning", 0)));
    assert!(html.contains("Morning adhkar finished"), "{html}");
    assert!(html.contains("Back to Today"));
    // It sits between the list and the optional hundreds.
    let panel = html.find("adhkar-finished").expect("panel");
    let hundreds = html.find("adhkar-part-hundreds").expect("hundreds");
    let last = html.find("adhkar-row-m21").expect("last line");
    assert!(last < panel && panel < hundreds);
}

#[test]
fn the_counter_names_its_ring_and_offers_to_skip_only_the_optional_hundreds() {
    let counted = rendered(Case {
        open: Some("m10"),
        ..list_page(Vec::new())
    });
    let ring = button(&counted, "Count, 0 of 7");
    assert!(ring.contains("id=\"adhkar-ring\""), "{ring}");
    assert_eq!(counted.matches("adhkar-bead").count(), 7);
    assert!(counted.contains("Tap anywhere to count"));
    assert!(!counted.contains("Skip the hundreds"));

    let hundred = rendered(Case {
        open: Some("h_tasbih"),
        ..list_page(Vec::new())
    });
    assert!(hundred.contains("Skip the hundreds"));
    assert_eq!(hundred.matches("adhkar-bead").count(), 10, "ten to a bead");
}

#[test]
fn the_hundreds_never_say_optional_in_either_language() {
    // The owner asked for the word to go (2026-12-25), so nobody reads the
    // hundreds as less worth doing. They still do not finish the deed.
    for english in [true, false] {
        let pages = [
            card(!english, Vec::new()),
            rendered(Case {
                english,
                ..list_page(Vec::new())
            }),
            rendered(Case {
                english,
                at_hundreds: true,
                ..list_page(Vec::new())
            }),
            rendered(Case {
                english,
                open: Some("h_tasbih"),
                ..list_page(Vec::new())
            }),
        ];
        for html in pages {
            assert!(!html.contains("Optional"), "{html}");
            assert!(!html.contains("optional"), "{html}");
            assert!(!html.contains("اختياري"), "{html}");
        }
    }
}

#[test]
fn a_hundred_said_past_its_target_shows_gold_with_two_checks_and_its_total() {
    let html = rendered(Case {
        taps: vec![("h_tasbih", 137)],
        ..list_page(Vec::new())
    });
    let row = html
        .split("id=\"adhkar-row-h_tasbih\"")
        .nth(1)
        .expect("row");
    let row = &row[..row.find("adhkar-row-").unwrap_or(row.len())];
    assert!(html.contains("data-beyond=\"true\""), "{html}");
    assert!(row.contains("beyond-check"), "{row}");
    assert!(row.contains("Said 137 times"), "{row}");
}

#[test]
fn the_counter_of_a_hundred_counts_on_past_its_target() {
    let html = rendered(Case {
        open: Some("h_tasbih"),
        taps: vec![("h_tasbih", 137)],
        ..list_page(Vec::new())
    });
    let ring = whole_button(&html, "Count, 137 of 100");
    assert!(ring.contains("data-beyond=\"true\""), "{ring}");
    assert!(ring.contains(">137<"), "{ring}");
    assert!(ring.contains("adhkar-badge beyond"), "{ring}");
    assert!(
        html.contains("adhkar-next"),
        "a hundred does not move on by itself"
    );
}

#[test]
fn a_hundred_at_its_target_pulses_and_gets_a_green_check() {
    let html = rendered(Case {
        open: Some("h_tasbih"),
        taps: vec![("h_tasbih", 100)],
        ..list_page(Vec::new())
    });
    let ring = whole_button(&html, "Count, 100 of 100");
    assert!(ring.contains("adhkar-pulse"), "{ring}");
    assert!(!ring.contains("adhkar-tick"), "{ring}");
    assert!(ring.contains("data-beyond=\"false\""), "{ring}");
    assert!(ring.contains("class=\"adhkar-badge\""), "{ring}");
    assert!(html.contains("adhkar-next"));
}

#[test]
fn a_needed_dhikr_stops_at_its_target_without_gold() {
    let html = rendered(Case {
        open: Some("m10"),
        taps: vec![("m10", 9)],
        ..list_page(Vec::new())
    });
    assert!(!html.contains("data-beyond=\"true\""), "{html}");
    assert!(!html.contains("adhkar-next"), "{html}");
    assert!(!html.contains("adhkar-pulse"), "{html}");
}

/// The label of the part button that is pressed.
fn pressed_part(html: &str) -> String {
    let parts = html.split("adhkar-parts").nth(1).expect("parts");
    parts
        .split("<button")
        .find(|tag| tag.contains("aria-pressed=\"true\""))
        .expect("a pressed part")
        .to_owned()
}

#[test]
fn the_part_on_screen_is_the_pressed_one() {
    let counting = rendered(Case {
        open: Some("h_tahlil"),
        ..list_page(Vec::new())
    });
    let from_the_card = rendered(Case {
        at_hundreds: true,
        ..list_page(Vec::new())
    });
    for html in [counting, from_the_card] {
        let pressed = pressed_part(&html);
        assert!(pressed.contains("The hundreds"), "{pressed}");
    }
    let pressed = pressed_part(&rendered(list_page(Vec::new())));
    assert!(!pressed.contains("The hundreds"), "{pressed}");
}

/// The text of every tab in the row at the top, in order.
fn tabs(html: &str) -> Vec<String> {
    let row = html.split("adhkar-parts").nth(1).expect("the tabs");
    let row = row.split("</div>").next().unwrap_or_default();
    row.split("<button")
        .skip(1)
        .filter_map(|tag| {
            let span = tag.split("<span>").nth(1)?;
            Some(span.split("</span>").next()?.to_owned())
        })
        .collect()
}

#[test]
fn the_tabs_at_the_top_are_the_groups_then_the_hundreds() {
    let html = rendered(list_page(Vec::new()));
    assert_eq!(
        tabs(&html),
        [
            "Asbahna",
            "Said a number of times",
            "Duas",
            "Quran",
            "The hundreds"
        ]
    );
    // The first group is the one on screen when the list opens.
    assert!(pressed_part(&html).contains("Asbahna"));
    let html = rendered(Case {
        english: false,
        list: "evening",
        ..list_page(Vec::new())
    });
    assert_eq!(
        tabs(&html),
        ["أمسينا", "أذكار بعدد", "أدعية", "القرآن", "المئات"]
    );
}

#[test]
fn a_tab_shows_its_group_from_its_heading_or_its_first_unread_dhikr() {
    let script = |steps: fn(Reader)| -> String {
        let mut dom = VirtualDom::new(probe);
        dom.rebuild_in_place();
        let reader = READER.get().expect("a reader");
        dom.in_scope(ScopeId::APP, || {
            steps(reader);
            reader.jump.peek().to.clone()
        })
    };
    // Nothing read: the group's heading.
    assert_eq!(
        script(|reader| reader.show_part(Part::Group(2))),
        "adhkar-group-2"
    );
    // The first of the duas read: the next one.
    assert_eq!(
        script(|reader| {
            reader.check("m08");
            reader.show_part(Part::Group(2));
        }),
        "adhkar-row-m05"
    );
    // Everything needed read: the panel that marks the deed.
    assert_eq!(
        script(|reader| {
            for line in reader.check_all_lines(Part::Group(0)) {
                reader.check(&line.key);
            }
            reader.show_part(reader.needed_part());
        }),
        PANEL_ID
    );
}

/// The finished morning list with these deeds on the sheet, and the panel only.
fn panel(english: bool, deeds: Vec<(&'static str, Option<Tap>)>) -> String {
    let html = rendered(Case {
        english,
        deeds,
        ..list_page(needed_but("morning", 0))
    });
    let from = html.find("id=\"adhkar-finished\"").expect("panel");
    let to = html.find("adhkar-part-hundreds").expect("hundreds");
    html[from..to].to_owned()
}

#[test]
fn a_list_with_no_deed_on_the_sheet_offers_nothing() {
    let html = panel(true, Vec::new());
    assert_eq!(html.matches("<button").count(), 1, "{html}");
    assert!(html.contains("Back to Today"));
}

#[test]
fn one_open_deed_is_offered_by_name_in_both_languages() {
    let deeds = vec![("morning_adhkar", None)];
    let english = panel(true, deeds.clone());
    assert!(english.contains("Mark “Morning adhkar” done"), "{english}");
    assert!(!english.contains("is marked"), "{english}");
    let arabic = panel(false, deeds);
    assert!(arabic.contains("علّم «أذكار الصباح» تم"), "{arabic}");
}

#[test]
fn a_partial_or_missed_deed_shows_its_mark_before_the_change() {
    for (tap, mark) in [(Tap::Partial, "Partial"), (Tap::Missed, "Missed")] {
        let html = panel(true, vec![("morning_adhkar", Some(tap))]);
        let current = format!("“Morning adhkar” is marked {mark}");
        assert!(html.contains(&current), "{html}");
        assert!(html.contains("Change to Done"), "{html}");
    }
}

#[test]
fn a_deed_already_done_is_said_so_without_a_button() {
    let html = panel(true, vec![("morning_adhkar", Some(Tap::Done))]);
    assert!(
        html.contains("“Morning adhkar” is already marked"),
        "{html}"
    );
    assert_eq!(html.matches("<button").count(), 1, "{html}");
}

#[test]
fn several_deeds_share_one_button_and_each_shows_its_mark() {
    let html = panel(
        true,
        vec![
            ("morning_adhkar", None),
            ("lv_morning_adhkar", Some(Tap::Done)),
        ],
    );
    assert_eq!(html.matches("primary-button").count(), 1, "{html}");
    assert!(html.contains("Mark one deed done"), "{html}");
    assert_eq!(html.matches("<li").count(), 2, "{html}");
    assert!(html.contains("Not marked"), "{html}");
    assert!(html.contains("Done"), "{html}");
}

#[test]
fn two_done_deeds_of_one_name_are_said_once() {
    let done = Some(Tap::Done);
    let html = panel(
        true,
        vec![("morning_adhkar", done), ("lv_morning_adhkar", done)],
    );
    assert_eq!(html.matches("is already marked").count(), 1, "{html}");
}

#[test]
fn a_finished_dhikr_tells_how_to_move_on_since_a_tap_no_longer_counts() {
    // The owner found himself stuck on a finished dhikr (2026-12-26): a tap
    // did nothing and nothing showed how to reach the next one.
    for (english, hint) in [
        (true, "Swipe to move between the adhkar"),
        (false, "اسحب للتنقل بين الأذكار"),
    ] {
        let html = rendered(Case {
            english,
            open: Some("m10"),
            ..list_page(vec!["m10".to_owned()])
        });
        assert!(html.contains(hint), "{html}");
    }
    let open = rendered(Case {
        open: Some("m10"),
        ..list_page(Vec::new())
    });
    assert!(open.contains("Tap anywhere to count"));
    assert!(!open.contains("Swipe to move"));
}

#[test]
fn the_card_lists_sleep_and_waking_without_a_line_for_the_hundreds() {
    let english = card(false, Vec::new());
    // Sleep has 12 dhikr and waking 4, each with one optional passage.
    for words in [
        "Adhkar before sleep",
        "Adhkar on waking",
        "0 of 11",
        "0 of 3",
    ] {
        assert!(english.contains(words), "missing {words}: {english}");
    }
    let arabic = card(true, Vec::new());
    for words in ["أذكار النوم", "أذكار الاستيقاظ"] {
        assert!(arabic.contains(words), "missing {words}: {arabic}");
    }
    // Only the morning and evening lines have the hundreds under them.
    assert_eq!(english.matches("class=\"adhkar-card-extra\"").count(), 2);
    assert_eq!(english.matches("class=\"adhkar-card-line\"").count(), 4);
}

#[test]
fn the_sleep_and_waking_lists_have_their_groups_and_no_hundreds_tab() {
    let sleep = rendered(Case {
        list: "sleep",
        ..list_page(Vec::new())
    });
    assert_eq!(tabs(&sleep), ["Quran", "Duas", "Said a number of times"]);
    let waking = rendered(Case {
        english: false,
        list: "waking",
        ..list_page(Vec::new())
    });
    assert_eq!(tabs(&waking), ["أدعية", "القرآن"]);
    assert!(!waking.contains("المئات"), "{waking}");
}

#[test]
fn the_sleep_and_waking_deeds_open_their_lists() {
    for (deed, list) in [
        ("sleep_adhkar", "sleep"),
        ("lv_sleep_adhkar", "sleep"),
        ("waking_adhkar", "waking"),
        ("lv_waking_adhkar", "waking"),
    ] {
        let opens = rendered(Case {
            link: true,
            deeds: vec![(deed, None)],
            ..Case::default()
        });
        assert_eq!(opens, format!("Some(&#34;{list}&#34;)"), "{deed}");
    }
}

/// Presses Check all on the first group of the list with this key, and
/// returns the keys of the lines that are then read.
fn read_after_check_all(list: &str) -> Vec<String> {
    let data = crate::adhkar::data().expect("adhkar");
    let at = data
        .lists
        .iter()
        .position(|entry| entry.key == list)
        .expect("list");
    PROBE_LIST.set(at);
    let mut dom = VirtualDom::new(probe);
    dom.rebuild_in_place();
    PROBE_LIST.set(0);
    let reader = READER.get().expect("a reader");
    dom.in_scope(ScopeId::APP, || {
        reader.check_all(Part::Group(0));
        let progress = reader.progress();
        reader
            .order()
            .into_iter()
            .filter(|line| progress.is_read(line))
            .map(|line| line.key)
            .collect()
    })
}

#[test]
fn check_all_marks_every_needed_dhikr_and_leaves_the_optional_passages() {
    for list in ["sleep", "waking"] {
        let needed: Vec<String> = lines(list)
            .into_iter()
            .filter(|dhikr| dhikr.required)
            .map(|dhikr| dhikr.key)
            .collect();
        assert_eq!(read_after_check_all(list), needed, "{list}");
    }
    let read = read_after_check_all("sleep");
    assert!(!read.contains(&"s_baqara".to_owned()), "{read:?}");
    let read = read_after_check_all("waking");
    assert!(!read.contains(&"w_imran".to_owned()), "{read:?}");
}

#[test]
fn check_all_goes_away_once_the_needed_dhikr_are_read_though_an_optional_one_is_not() {
    let offered = |case: Case| dock(&rendered(case))[1].1;
    for list in ["sleep", "waking"] {
        assert!(
            offered(Case {
                list,
                ..list_page(Vec::new())
            }),
            "{list}"
        );
        assert!(
            !offered(Case {
                list,
                ..list_page(needed_but(list, 0))
            }),
            "{list}"
        );
    }
}

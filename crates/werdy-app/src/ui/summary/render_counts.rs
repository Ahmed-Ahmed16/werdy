//! Counts how often the Today and Reports screens build their numbers: per
//! tap, per change of the day on screen, and per render with no change.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::rc::Rc;

use dioxus::prelude::*;
use werdy_core::{Mark, MarkEntry, WerdyDay};
use werdy_store::{MemoryStore, Store};

use crate::state::{AppState, Tap};
use crate::ui::context::Actions;
use crate::ui::note::NoteOpen;

fn today() -> WerdyDay {
    WerdyDay::new(2026, 12, 9).unwrap()
}

/// Five prayers kept on most of the last 90 days.
fn history() -> AppState {
    let mut start = today();
    for _ in 0..90 {
        start = start.previous().unwrap();
    }
    let mut app = AppState::start(&MemoryStore::default(), start, Vec::new());
    app.data.settings.language = "en".into();
    app.data.settings.show_streak = true;
    app.toggle_set("five_prayers").unwrap();
    app.data.setup.first_run_complete = true;
    let ids: Vec<_> = app.data.deeds.iter().map(|deed| deed.id).collect();
    let mut day = start;
    let mut index = 0_usize;
    while day < today() {
        for id in &ids {
            let mark = if index % 7 == 3 {
                Mark::Missed
            } else {
                Mark::Done
            };
            app.data.marks.insert((*id, day), MarkEntry::new(mark, day));
            index += 1;
        }
        day = day.next().unwrap();
    }
    app.today = today();
    app.viewing = today();
    app
}

fn provide_contexts() -> Signal<AppState> {
    use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
    let store = use_hook(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
    let state = use_signal(history);
    let store = use_signal(|| store);
    use_context_provider(|| state);
    use_context_provider(|| Actions::new(state, store));
    use_context_provider(|| Signal::new(None::<NoteOpen>));
    use_context_provider(|| Signal::new("fajr"));
    crate::ui::sheet::provide_fold_choices(today());
    crate::ui::reminder_open::provide_reminder_target(None);
    state
}

/// The Today screen on a wide window: both the ribbon and the week card.
fn today_screen() -> Element {
    provide_contexts();
    rsx! {
        crate::ui::header::DayHeader {}
        super::TodayCard {}
        super::WeekCard {}
        crate::ui::sheet::Sheet {}
    }
}

fn reports_screen() -> Element {
    provide_contexts();
    rsx! { crate::ui::reports::ReportsScreen {} }
}

type Builds = BTreeMap<&'static str, usize>;

/// What each step built, by number.
fn changed(before: &Builds, after: &Builds) -> Builds {
    after
        .iter()
        .map(|(name, count)| (*name, count - before.get(name).copied().unwrap_or(0)))
        .filter(|(_, count)| *count > 0)
        .collect()
}

/// Builds per step: the first render, a tap on today, a move to the day
/// before, and a render that changed no input.
fn measure(root: fn() -> Element) -> Vec<(&'static str, Builds)> {
    let mut dom = VirtualDom::new(root);
    dom.rebuild_in_place();
    let mut state = dom.in_scope(ScopeId::APP, consume_context::<Signal<AppState>>);
    let builds = |state: Signal<AppState>| state.peek().derived_builds();
    let mut steps = vec![("first render", changed(&Builds::new(), &builds(state)))];
    let fajr = state.peek().data.deeds[0].id;
    let mut step = |name, dom: &mut VirtualDom, change: &dyn Fn(&mut AppState)| {
        let before = builds(state);
        dom.in_scope(ScopeId::APP, || change(&mut state.write()));
        dom.render_immediate_to_vec();
        dom.render_immediate_to_vec();
        steps.push((name, changed(&before, &builds(state))));
    };
    step("tap", &mut dom, &|app| app.tap(fajr, Tap::Done));
    step("other day", &mut dom, &|app| app.show_previous_day());
    // A write that changes no input of any number, like a banner closing.
    step("no input changed", &mut dom, &|app| {
        app.welcome_visible = false
    });
    steps
}

fn counts(pairs: &[(&'static str, usize)]) -> Builds {
    pairs.iter().copied().collect()
}

#[test]
fn today_builds_each_number_once_per_change_and_never_on_a_plain_render() {
    let steps = measure(today_screen);
    let one_change = counts(&[("badges", 1), ("report", 1), ("streak", 1), ("summary", 1)]);
    assert_eq!(steps[0], ("first render", one_change.clone()));
    assert_eq!(steps[1], ("tap", one_change));
    // The week and the streak do not depend on the day on screen.
    assert_eq!(
        steps[2],
        ("other day", counts(&[("day score", 1), ("summary", 1)]))
    );
    assert_eq!(steps[3], ("no input changed", Builds::new()));
}

#[test]
fn reports_build_each_number_once_per_change_and_never_on_a_plain_render() {
    let steps = measure(reports_screen);
    let one_change = counts(&[
        ("badges", 1),
        ("previous score", 1),
        ("report", 1),
        ("streak", 1),
        ("summary", 1),
    ]);
    assert_eq!(steps[0], ("first render", one_change.clone()));
    assert_eq!(steps[1], ("tap", one_change));
    assert_eq!(steps[2], ("other day", Builds::new()));
    assert_eq!(steps[3], ("no input changed", Builds::new()));
}

#[test]
#[ignore = "prints the counts for the pull request"]
fn print_build_counts() {
    for (name, root) in [
        ("today", today_screen as fn() -> Element),
        ("reports", reports_screen),
    ] {
        for (step, counts) in measure(root) {
            println!("{name} {step}: {counts:?}");
        }
    }
}

//! The daily sheet: one surface of foldable slots, with a strip of slot chips.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{Amount, DeedId, RowTag, SheetRow, SheetSlot, SlotKey, WerdyDay};
use werdy_store::DeedName;

use super::context::{use_actions, use_i18n};
use super::icons::{CheckIcon, CrossIcon, FoldChevron, LineIcon, NoteIcon, line};
use super::marks::{CountEntry, CountTag, MarkButton};
#[cfg(any(test, target_arch = "wasm32"))]
use super::reminder_open::ReminderTarget;
use crate::platform;
use crate::sheet_view::{
    FoldChoices, SheetJump, SlotProgress, day_is_clear, first_sheet_jump, fold_all_opens,
    folds_on_its_own, section_name_key, section_views,
};
use crate::state::{AppState, Tap};

/// The day's sections in sheet order, with an optional unmarked filter.
#[component]
pub fn Sheet() -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let clock_slot = use_context::<Signal<&'static str>>();
    let actions = use_actions();
    let read_only = super::sharing::read_only();
    #[cfg(any(test, target_arch = "wasm32"))]
    let reminder = try_use_context::<ReminderTarget>();
    let (sheet, full_sheet, today, open_count, clear, jumuah) = {
        let app = state.read();
        // Build the sections once: the filter only drops rows from them.
        let (sections, jumuah) = app.sheet_sections();
        let (sheet, full_sheet) = if app.showing_unmarked() {
            (sections.clone().unmarked_only(), Some(sections))
        } else {
            (sections, None)
        };
        let summary = app.summary();
        let clear = app.is_today() && day_is_clear(&summary);
        (sheet, full_sheet, app.today, summary.open, clear, jumuah)
    };
    let mut choices = use_context::<Signal<FoldChoices>>();
    use_effect(move || {
        let today = state.read().today;
        if !choices.peek().is_for(today) {
            choices.write().reset_for(today);
        }
    });
    let (welcome, milestone, streak_moment, is_today) = {
        let app = state.read();
        if app.is_today() && !read_only {
            (
                app.welcome_visible,
                app.sheet_milestone(),
                app.streak_moment(),
                true,
            )
        } else {
            (false, None, None, app.is_today())
        }
    };
    let whats_new = {
        let app = state.read();
        if app.is_today() && !read_only {
            app.whats_new.clone()
        } else {
            Vec::new()
        }
    };
    let has_whats_new = !whats_new.is_empty();
    let saying = if welcome {
        crate::consistency_data::notices()
            .ok()
            .and_then(|data| data.sayings.iter().find(|entry| entry.is_verified()))
    } else {
        None
    };
    let viewed_day = sheet.day;
    let wanted = if is_today { Some(clock_slot()) } else { None };
    let sections = section_views(sheet, full_sheet.as_ref(), wanted);
    let keys: Vec<_> = sections
        .iter()
        .map(|section| section.slot.slot.clone())
        .collect();
    let current = sections
        .iter()
        .find(|section| section.current)
        .map(|section| section.slot.slot.clone());
    use_effect(use_reactive(
        (&current, &i18n.language, &viewed_day),
        |(current, _, _)| {
            if current.is_some() {
                platform::reveal_current_chip();
            }
        },
    ));

    let yellow = state.read().note_candidates(viewed_day);
    let opens: Vec<bool> = sections
        .iter()
        .map(|section| {
            let slot = &section.slot;
            choices.read().open(
                today,
                viewed_day,
                &slot.slot,
                folds_on_its_own(slot, &yellow),
            )
        })
        .collect();
    let open_all = fold_all_opens(&opens);

    let mut pending_jump = use_signal(|| None::<SlotKey>);
    use_effect(move || {
        if let Some(key) = pending_jump() {
            pending_jump.set(None);
            platform::scroll_slot(&key.0);
        }
    });

    let mut last_scroll_day = use_signal(|| None::<(WerdyDay, WerdyDay)>);
    use_effect(move || {
        let app = state.read();
        let day = (app.today, app.viewing);
        let first_scroll = last_scroll_day() != Some(day);
        if !app.is_today() {
            if first_scroll {
                last_scroll_day.set(Some(day));
            }
            return;
        }
        #[cfg(any(test, target_arch = "wasm32"))]
        let target = reminder
            .filter(|_| !read_only)
            .and_then(ReminderTarget::take);
        #[cfg(not(any(test, target_arch = "wasm32")))]
        let target = None;
        let allow_clock_jump = first_scroll
            && should_scroll_to_slot(true, welcome || has_whats_new, milestone.is_some());
        if target.is_none() && !allow_clock_jump {
            return;
        }
        let shown: Vec<SlotKey> = app
            .sheet_on_screen()
            .slots
            .into_iter()
            .filter(|slot| !slot.rows.is_empty())
            .map(|slot| slot.slot)
            .collect();
        let clock_slot = allow_clock_jump.then(|| *clock_slot.peek());
        let jump = first_sheet_jump(&shown, &app.slot_order, target.as_ref(), clock_slot);
        if jump.is_some() || allow_clock_jump {
            last_scroll_day.set(Some(day));
        }
        match jump {
            Some(SheetJump::OpenReminder(key)) => {
                choices.write().set(app.today, app.viewing, [key], true);
                pending_jump.set(Some(key.clone()));
            }
            Some(SheetJump::Current(key)) => platform::scroll_slot(&key.0),
            None => {}
        }
    });

    #[cfg(target_arch = "wasm32")]
    let reminder_card = rsx! {
        if !read_only {
            super::reminder_card::ReminderCard { is_today, welcome }
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    let reminder_card = rsx! {};

    rsx! {
        section { class: "sheet",
            if has_whats_new {
                ReleaseCard {
                    releases: whats_new,
                    on_close: move |_| actions.change(AppState::acknowledge_whats_new),
                }
            }
            if welcome {
                div { class: "sheet-notice",
                    p { {i18n.t("sheet-welcome-back")} }
                    if let Some(saying) = saying {
                        p { class: "sheet-saying",
                            {i18n.t_with("sheet-saying", &[("text", FluentValue::from(match i18n.language {
                                crate::i18n::Language::Arabic => saying.text_ar.as_str(),
                                crate::i18n::Language::English => saying.text_en.as_str(),
                            }))])}
                        }
                        small { {i18n.t_with("sheet-saying-source", &[("source", FluentValue::from(saying.source.as_str()))])} }
                    }
                }
            }
            {reminder_card}
            if let Some(level) = milestone {
                div {
                    class: "milestone-chip",
                    role: "status",
                    title: i18n.t_with("sheet-milestone", &[("days", FluentValue::from(level))]),
                    span {
                        class: "milestone-chip-text",
                        {i18n.t_with("sheet-milestone-chip", &[("days", FluentValue::from(level))])}
                    }
                    button {
                        r#type: "button",
                        class: "milestone-chip-dismiss",
                        aria_label: i18n.t("sheet-dismiss-milestone"),
                        title: i18n.t("sheet-dismiss-milestone"),
                        onclick: move |_| actions.change(|app| app.dismiss_milestone(level)),
                        CrossIcon {}
                    }
                }
            }
            if let Some(moment) = streak_moment {
                StreakMomentLine { moment }
            }
            if let Some(full_sheet) = &full_sheet {
                div { class: "sheet-notice sheet-filter", role: "status",
                    p {
                        {i18n.t(unmarked_notice(sections.len(), full_sheet.slots.len()))}
                    }
                    button { class: "notice-dismiss",
                        onclick: move |_| actions.view(AppState::toggle_unmarked),
                        {i18n.t("sheet-show-all")}
                    }
                }
            } else if sections.is_empty() {
                p { class: "sheet-empty", {i18n.t("sheet-empty")} }
            }
            // The filter has its own line for this, and a watched sheet is
            // not the reader's day.
            if clear && !read_only && full_sheet.is_none() {
                p { class: "sheet-clear", role: "status", {i18n.t("sheet-day-clear")} }
            }
            if !sections.is_empty() {
                nav { class: "slot-strip", aria_label: i18n.t("sheet-slots"),
                    onmounted: move |_| observe_strip_height(),
                    for (section, open) in sections.iter().zip(opens.iter().copied()) {
                        SlotChip {
                            key: "{section.slot.slot.0}",
                            jumuah,
                            slot: section.slot.slot.clone(),
                            progress: section.progress,
                            current: section.current,
                            on_jump: move |key: SlotKey| {
                                if !open {
                                    choices.write().set(today, viewed_day, [&key], true);
                                }
                                pending_jump.set(Some(key));
                            },
                        }
                    }
                }
                div { class: "sheet-tools",
                    if is_today && full_sheet.is_none() && open_count > 0 && !read_only {
                        button { class: "text-button open-only",
                            onclick: move |_| actions.view(AppState::toggle_unmarked),
                            {i18n.t_with("sheet-open-only", &[("count", FluentValue::from(open_count))])}
                        }
                    }
                    button { class: "text-button fold-all",
                        onclick: move |_| {
                            choices.write().set(today, viewed_day, &keys, open_all);
                        },
                        {i18n.t(if open_all { "sheet-open-all" } else { "sheet-fold-all" })}
                    }
                }
                div { class: "sheet-surface",
                    for (section, open) in sections.into_iter().zip(opens) {
                        SlotGroup {
                            key: "{viewed_day:?}-{section.slot.slot.0}",
                            viewed_day,
                            jumuah,
                            slot: section.slot,
                            progress: section.progress,
                            open,
                            on_toggle: move |key: SlotKey| {
                                choices.write().set(today, viewed_day, [&key], !open);
                            },
                        }
                    }
                }
            }
        }
    }
}

fn observe_strip_height() {
    // Sticky headings and scroll targets both need the height after chips wrap.
    let _ = document::eval(
        r#"
        const strip = document.querySelector(".slot-strip");
        if (strip) {
            const sheet = strip.parentElement;
            const update = () => sheet.style.setProperty("--strip-block", `${strip.offsetHeight}px`);
            update();
            const observer = new ResizeObserver(() => {
                if (strip.isConnected) {
                    update();
                } else {
                    observer.disconnect();
                }
            });
            observer.observe(strip);
        }
        "#,
    );
}

#[component]
fn ReleaseCard(releases: Vec<crate::whats_new::ReleaseNotes>, on_close: EventHandler) -> Element {
    let i18n = use_i18n();
    rsx! {
        section { class: "sheet-notice whats-new", role: "region", aria_label: i18n.t("whats-new-region"),
            h2 { {i18n.t("whats-new-title")} }
            for (index, release) in releases.iter().enumerate() {
                {
                    let count: usize = release.groups.iter().map(|group| group.notes.len()).sum();
                    let label = i18n.t_with("whats-new-version", &[
                        ("version", FluentValue::from(i18n.num(&release.version))),
                        ("count", FluentValue::from(count)),
                    ]);
                    rsx! {
                        if index == 0 {
                            p { class: "release-version", "{label}" }
                            ReleaseItems { release: release.clone(), first_open: true }
                        } else {
                            details { class: "release-history", key: "{release.version}",
                                summary { "{label}" }
                                ReleaseItems { release: release.clone(), first_open: false }
                            }
                        }
                    }
                }
            }
            button { id: "whats-new-close", class: "notice-dismiss",
                onclick: move |_| on_close.call(()),
                {i18n.t("whats-new-close")}
            }
        }
    }
}

/// Native disclosures preserve keyboard controls and the reader's open rows.
#[component]
fn ReleaseItems(release: crate::whats_new::ReleaseNotes, first_open: bool) -> Element {
    use crate::whats_new::Section;

    let i18n = use_i18n();
    rsx! {
        for (group_index, group) in release.groups.iter().enumerate() {
            {
                let (heading, icon) = match group.section {
                    Section::Settings => ("nav-settings", line::GEAR),
                    Section::Sheet => ("nav-sheet", line::SHEET),
                    Section::Reports => ("nav-reports", line::CHART),
                    Section::Support => ("nav-support", line::PEOPLE),
                };
                rsx! {
                    h3 { {i18n.t(heading)} }
                    for (index, note) in group.notes.iter().enumerate() {
                        details { key: "{note}", class: "release-note", open: first_open && group_index == 0 && index == 0,
                            summary {
                                span { class: "release-icon", LineIcon { path: icon } }
                                span { {i18n.t(&format!("{note}-title"))} }
                                FoldChevron {}
                            }
                            p { {i18n.t(note)} }
                        }
                    }
                }
            }
        }
    }
}

/// Text key for the notice above a sheet filtered to open deeds. A day with
/// no due deeds says so, rather than claiming every deed has a mark.
fn unmarked_notice(shown_slots: usize, due_slots: usize) -> &'static str {
    if due_slots == 0 {
        "sheet-empty"
    } else if shown_slots == 0 {
        "sheet-unmarked-none"
    } else {
        "sheet-unmarked-only"
    }
}

/// Holds the sheet's fold choices above the sheet, so leaving the sheet and
/// coming back the same werdy day keeps the folds set by hand (decision 0046).
/// Call it once in the component that holds the app state.
pub(super) fn provide_fold_choices(today: WerdyDay) -> Signal<FoldChoices> {
    use_context_provider(|| Signal::new(FoldChoices::new(today)))
}

fn should_scroll_to_slot(is_today: bool, welcome: bool, milestone: bool) -> bool {
    is_today && !welcome && !milestone
}

/// Text key for a row's quiet schedule tag.
fn row_tag_key(tag: RowTag) -> &'static str {
    match tag {
        RowTag::ThisWeek => "sheet-this-week",
        RowTag::WhenItComesUp => "sheet-when-it-comes-up",
    }
}

/// A chip in the slot strip: name and marked count. Tapping it opens the slot
/// and scrolls to it.
#[component]
fn SlotChip(
    jumuah: bool,
    slot: SlotKey,
    progress: SlotProgress,
    current: bool,
    on_jump: EventHandler<SlotKey>,
) -> Element {
    let i18n = use_i18n();
    let name = i18n.t(&section_name_key(&slot, jumuah));
    let args = [
        ("slot", FluentValue::from(name)),
        ("marked", FluentValue::from(progress.marked)),
        ("total", FluentValue::from(progress.total)),
    ];

    rsx! {
        button {
            class: "slot-chip",
            "data-current": if current { "true" } else { "false" },
            "data-complete": if progress.complete { "true" } else { "false" },
            aria_current: if current { "time" } else { "false" },
            aria_label: i18n.t_with("slot-chip-label", &args),
            onclick: move |_| on_jump.call(slot.clone()),
            if progress.complete { span { class: "chip-done", CheckIcon {} } }
            // The fraction keeps one left to right run, so "2/4" never reads "4/2".
            span { {i18n.t_with("slot-chip-name", &args)} }
            span { class: "chip-fraction", dir: "ltr", {i18n.t_with("slot-chip-fraction", &args)} }
        }
    }
}

/// Returns the deed ids and optional count targets for unmarked due deeds in
/// a slot. Skips already marked deeds (Done, Partial, Missed, Count) and
/// unmarked when it comes up deeds that are not due unless marked.
fn unmarked_slot_deed_ids(rows: &[SheetRow]) -> Vec<(DeedId, Option<Amount>)> {
    rows.iter()
        .filter(|row| row.mark.is_none() && row.counts_in_section())
        .map(|row| {
            (
                row.deed_id,
                row.target.as_ref().map(|target| target.amount()),
            )
        })
        .collect()
}

/// Marks only currently unmarked deeds from the target list as Done on
/// `expected_day`, leaving any already marked deed untouched and ignoring the
/// tap if the viewed day changed before it ran.
fn mark_rest_done(
    state: &mut AppState,
    expected_day: WerdyDay,
    targets: &[(DeedId, Option<Amount>)],
) {
    if state.viewing != expected_day {
        return;
    }
    for &(deed_id, target) in targets {
        if state.mark(deed_id).is_some() {
            continue;
        }
        match target {
            Some(amount) => state.tap_counted(deed_id, Tap::Done, amount),
            None => state.tap(deed_id, Tap::Done),
        }
    }
}

/// One place on the sheet, a time slot or a group (0045): a thin heading
/// that stays in view, and its deed rows.
#[component]
fn SlotGroup(
    viewed_day: WerdyDay,
    jumuah: bool,
    slot: SheetSlot,
    progress: SlotProgress,
    open: bool,
    on_toggle: EventHandler<SlotKey>,
) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let name = i18n.t(&section_name_key(&slot.slot, jumuah));
    let count = i18n.t_with(
        "slot-count",
        &[
            ("marked", FluentValue::from(progress.marked)),
            ("total", FluentValue::from(progress.total)),
        ],
    );
    let has_late_mark = slot.rows.iter().any(|row| row.added_later);
    let unmarked = unmarked_slot_deed_ids(&slot.rows);
    let show_done_rest = open && !unmarked.is_empty() && !super::sharing::read_only();
    let key = slot.slot.clone();
    let adhkar = try_use_context::<Signal<super::adhkar::AdhkarUi>>();
    let quran = try_use_context::<Signal<super::quran::QuranUi>>();
    use_hook(|| {
        if !open {
            let hidden = slot.rows.iter().map(|row| row.deed_id);
            if let Some(ui) = adhkar {
                super::adhkar::forget_hidden_opener(ui, hidden.clone());
            }
            if let Some(ui) = quran {
                super::quran::forget_hidden_opener(ui, hidden);
            }
        }
    });

    rsx! {
        div { class: "slot",
            id: "slot-{slot.slot.0}",
            "data-open": if open { "true" } else { "false" },
            div { class: "slot-heading",
                h2 { class: "slot-heading-title",
                    button {
                        r#type: "button",
                        class: "slot-toggle",
                        aria_expanded: if open { "true" } else { "false" },
                        aria_controls: "slot-rows-{slot.slot.0}",
                        onclick: move |_| on_toggle.call(key.clone()),
                        span { class: "place-symbol", LineIcon { path: super::prayer_icon::place_icon(&slot.slot.0) } }
                        span { class: "slot-name", "{name}" }
                        if !open && has_late_mark {
                            span { class: "late-sign", {i18n.t("mark-added-later")} }
                        }
                        span { class: "slot-count",
                            if progress.complete { span { class: "chip-done", CheckIcon {} } }
                            "{count}"
                        }
                        FoldChevron {}
                    }
                }
                if show_done_rest {
                    button {
                        r#type: "button",
                        class: "slot-done-rest",
                        aria_label: i18n.t_with("slot-done-rest-label", &[("slot", FluentValue::from(name.clone()))]),
                        onclick: move |event: Event<MouseData>| {
                            event.stop_propagation();
                            let targets = unmarked.clone();
                            actions.change(move |app| mark_rest_done(app, viewed_day, &targets));
                        },
                        {i18n.t("slot-done-rest")}
                    }
                }
            }
            if open {
                ul { class: "slot-rows", id: "slot-rows-{slot.slot.0}",
                    for row in slot.rows {
                        DeedRow { key: "{row.deed_id.0}", row }
                    }
                }
            }
        }
    }
}

/// One deed and its mark controls. Jumuah takes done or missed.
/// Other deeds also take a partial mark or a count when they have a target.
#[component]
fn DeedRow(row: SheetRow) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let name = match state.read().deed_name(row.deed_id) {
        Some(DeedName::Key(key)) => i18n.t(key),
        Some(DeedName::Text(text)) => text.clone(),
        None => String::new(),
    };
    let deed_id = row.deed_id;
    let mark = row.mark;
    let target = row.target.as_ref().map(|target| target.amount());
    let places = state.read().count_places(row.deed_id);
    // Whether the count field is open, shared with done and missed (#353).
    let count_editing = use_signal(|| false);
    // Yellow deeds get a note button: the main way into notes per deed.
    let note_open = super::note::use_note_open().filter(|_| !super::sharing::read_only());
    let (day, yellow, noted) = {
        let app = state.read();
        let day = app.viewing;
        (
            day,
            app.note_candidates(day).contains(&deed_id),
            app.note_covering(day, deed_id).is_some(),
        )
    };

    rsx! {
        li {
            div { class: "deed-row", role: "group", aria_labelledby: "deed-name-{deed_id.0}",
                div { class: "deed-identity",
                    if let Some(list) = super::adhkar::list_opened_from(&state.read(), deed_id) {
                        super::adhkar::DeedLink { deed_id, name: name.clone(), list }
                    } else if super::quran::opens_from(&state.read(), deed_id) {
                        super::quran::DeedLink { deed_id, name: name.clone() }
                    } else {
                        span { class: "deed-name", id: "deed-name-{deed_id.0}", "{name}" }
                    }
                    if let Some(target) = target {
                        CountTag { deed_id, mark, target }
                    }
                    if let Some(tag) = row.tag {
                        span { class: "schedule-tag", {i18n.t(row_tag_key(tag))} }
                    }
                    if noted {
                        span { class: "row-noted", NoteIcon {} {i18n.t("deed-noted")} }
                    }
                    if super::cohort::is_locked(deed_id) {
                        super::cohort::LockedTag {}
                    }
                    if row.added_later {
                        span {
                            class: "late-sign",
                            aria_label: i18n.t("mark-added-later"),
                            {i18n.t("mark-added-later")}
                        }
                    }
                }
                if let Some(mut note_open) = note_open.filter(|_| yellow) {
                    button {
                        id: super::note::deed_note_button_id(deed_id),
                        class: "deed-note-button",
                        "data-noted": if noted { "true" } else { "false" },
                        aria_label: i18n.t_with(if noted { "deed-note-open" } else { "deed-note-add" }, &[("deed", FluentValue::from(name.clone()))]),
                        title: i18n.t_with(if noted { "deed-note-open" } else { "deed-note-add" }, &[("deed", FluentValue::from(name.clone()))]),
                        onclick: move |_| {
                            let open = super::note::NoteOpen::for_deed(&state.read(), day, deed_id);
                            note_open.set(Some(open));
                        },
                        NoteIcon {}
                    }
                }
                div { class: "deed-controls", dir: "ltr",
                    MarkButton { deed_id, tap: Tap::Missed, mark, target, count_editing }
                    if let Some(target) = target {
                        CountEntry { deed_id, mark, target, places, editing: count_editing }
                    } else if !state.read().is_binary_congregation(deed_id) {
                        MarkButton { deed_id, tap: Tap::Partial, mark, target: None }
                    }
                    MarkButton { deed_id, tap: Tap::Done, mark, target, count_editing }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{should_scroll_to_slot, unmarked_notice};

    #[test]
    #[allow(clippy::unwrap_used)]
    fn whats_new_card_opens_one_item_and_folds_previous_releases() {
        use super::{AppState, ReleaseCard, WerdyDay};
        use dioxus::prelude::*;
        use std::rc::Rc;

        fn root() -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let state = use_signal(|| {
                let mut app = AppState::start(
                    &werdy_store::MemoryStore::default(),
                    WerdyDay::new(2026, 12, 1).unwrap(),
                    Vec::new(),
                );
                app.data.settings.language = "en".into();
                app
            });
            use_context_provider(|| state);
            let releases = crate::whats_new::notes_to_show(
                &crate::whats_new::load().unwrap(),
                Some("0.6.0"),
                "0.7.0",
                3,
            );
            rsx! { ReleaseCard { releases, on_close: |_| {} } }
        }
        let mut dom = VirtualDom::new(root);
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "");
        let details: Vec<_> = html
            .split("<details")
            .skip(1)
            .map(|rest| rest.split('>').next().unwrap())
            .collect();
        assert_eq!(
            details.iter().filter(|tag| tag.contains(" open")).count(),
            1
        );
        assert!(details[0].contains(" open"));
        assert_eq!(
            details
                .iter()
                .filter(|tag| tag.contains("release-history"))
                .count(),
            2
        );
        assert!(html.contains("Golden horizon is the new default"));
        assert!(html.contains("Settings has its own tab"));
        assert!(html.contains("6 changes"));
    }

    #[test]
    #[allow(clippy::unwrap_used, clippy::panic)]
    fn fold_choices_live_above_the_sheet_so_a_new_sheet_keeps_them() {
        use dioxus::prelude::*;
        use werdy_core::{SlotKey, WerdyDay};

        use crate::sheet_view::FoldChoices;

        fn day() -> WerdyDay {
            WerdyDay::new(2026, 11, 26).unwrap()
        }
        // The first sheet folds fajr by hand; a sheet drawn after it must
        // still see that choice, as when the owner leaves and comes back.
        #[component]
        fn FirstSheet() -> Element {
            let mut choices = use_context::<Signal<FoldChoices>>();
            use_hook(move || {
                choices
                    .write()
                    .set(day(), day(), [&SlotKey::new("fajr")], false);
            });
            rsx! {}
        }
        #[component]
        fn LaterSheet() -> Element {
            let choices = use_context::<Signal<FoldChoices>>();
            use_hook(move || {
                let open = choices
                    .peek()
                    .open(day(), day(), &SlotKey::new("fajr"), false);
                assert!(!open, "the fold set by hand was lost");
            });
            rsx! {}
        }
        fn root() -> Element {
            super::provide_fold_choices(day());
            rsx! {
                FirstSheet {}
                LaterSheet {}
            }
        }
        let mut dom = VirtualDom::new(root);
        dom.rebuild_in_place();
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_folded_section_forgets_the_name_that_opened_a_list() {
        use std::rc::Rc;

        use dioxus::prelude::*;
        use werdy_core::{CategoryKey, Deed, DeedRule, Schedule, SlotKey, WerdyDay};
        use werdy_store::{MemoryStore, Store};

        use super::{AppState, DeedId, Sheet, provide_fold_choices};
        use crate::state::Tap;
        use crate::ui::adhkar::AdhkarUi;
        use crate::ui::context::Actions;

        fn app() -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let today = WerdyDay::new(2026, 12, 9).unwrap();
            let state = use_signal(|| {
                let slot = SlotKey::new("fajr");
                let mut app = AppState::start(&MemoryStore::default(), today, vec![slot.clone()]);
                app.data.setup.first_run_complete = true;
                app.data.deeds.push(Deed::new(
                    DeedId(1),
                    today,
                    DeedRule {
                        schedule: Schedule::EveryDay,
                        target: None,
                        category: CategoryKey::new("worship"),
                        slot,
                    },
                ));
                app.tap(DeedId(1), Tap::Done);
                app
            });
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store));
            use_context_provider(|| Signal::new("fajr"));
            use_context_provider(|| {
                Signal::new(AdhkarUi {
                    opener: Some("adhkar-open-1".to_owned()),
                    ..AdhkarUi::default()
                })
            });
            provide_fold_choices(today);
            rsx! { Sheet {} }
        }

        let mut dom = VirtualDom::new(app);
        dom.rebuild_in_place();
        assert!(!dioxus_ssr::render(&dom).contains(r#"id="slot-rows-fajr""#));
        let ui = dom.in_scope(ScopeId::APP, consume_context::<Signal<AdhkarUi>>);
        let opener = dom.in_scope(ScopeId::APP, || ui.peek().opener.clone());
        assert_eq!(opener, None);
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_warm_reminder_reopens_its_slot_after_the_same_day_clock_jump() {
        use std::rc::Rc;

        use dioxus::prelude::*;
        use werdy_core::{CategoryKey, Deed, DeedRule, Schedule, SlotKey, WerdyDay};
        use werdy_store::{MemoryStore, OwnerData, Store};

        use super::{AppState, DeedId, Sheet, provide_fold_choices};
        use crate::sheet_view::FoldChoices;
        use crate::ui::context::Actions;
        use crate::ui::reminder_open::{ReminderTarget, provide_reminder_target};

        fn today() -> WerdyDay {
            WerdyDay::new(2026, 12, 9).unwrap()
        }

        fn app() -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let slots = [SlotKey::new("fajr"), SlotKey::new("dhuhr")];
            let store = use_hook(|| {
                let store = MemoryStore::default();
                let records = OwnerData {
                    setup: werdy_store::SetupState {
                        first_run_complete: true,
                        ..Default::default()
                    },
                    deeds: slots
                        .iter()
                        .zip([DeedId(1), DeedId(2)])
                        .map(|(slot, id)| {
                            Deed::new(
                                id,
                                today(),
                                DeedRule {
                                    schedule: Schedule::EveryDay,
                                    target: None,
                                    category: CategoryKey::new("worship"),
                                    slot: slot.clone(),
                                },
                            )
                        })
                        .collect(),
                    ..OwnerData::default()
                };
                store.save(&records).unwrap();
                Rc::new(store) as Rc<dyn Store>
            });
            let state = use_signal(|| AppState::start(store.as_ref(), today(), slots.to_vec()));
            let store = use_signal(|| store);
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store));
            use_context_provider(|| Signal::new("fajr"));
            let mut choices = provide_fold_choices(today());
            use_hook(|| choices.write().set(today(), today(), &slots, false));
            provide_reminder_target(None);
            rsx! { Sheet {} }
        }

        let mut dom = VirtualDom::new(app);
        dom.rebuild_in_place();
        dom.render_immediate_to_vec();
        let target = dom.in_scope(ScopeId::APP, consume_context::<ReminderTarget>);
        let mut choices = dom.in_scope(ScopeId::APP, consume_context::<Signal<FoldChoices>>);
        let dhuhr = SlotKey::new("dhuhr");
        let dhuhr_rows = r#"id="slot-rows-dhuhr""#;
        assert!(!dioxus_ssr::render(&dom).contains(dhuhr_rows));

        for _ in 0..2 {
            dom.in_scope(ScopeId::APP, || target.set(dhuhr.clone()));
            dom.render_immediate_to_vec();
            dom.render_immediate_to_vec();
            let html = dioxus_ssr::render(&dom);
            assert!(html.contains(dhuhr_rows));
            assert!(!html.contains(r#"id="slot-rows-fajr""#));
            assert_eq!(dom.in_scope(ScopeId::APP, || target.take()), None);

            dom.in_scope(ScopeId::APP, || {
                choices.write().set(today(), today(), [&dhuhr], false);
            });
            dom.render_immediate_to_vec();
            assert!(!dioxus_ssr::render(&dom).contains(dhuhr_rows));
        }
    }

    #[test]
    fn unmarked_notice_distinguishes_no_due_deeds_from_all_marked() {
        // Cases: no due deeds, all marked, some open.
        for (shown, due, expected) in [
            (0, 0, "sheet-empty"),
            (0, 3, "sheet-unmarked-none"),
            (2, 3, "sheet-unmarked-only"),
        ] {
            assert_eq!(unmarked_notice(shown, due), expected);
        }
    }

    #[test]
    fn notices_keep_sheet_at_the_top_until_they_are_gone() {
        assert!(!should_scroll_to_slot(true, true, false));
        assert!(!should_scroll_to_slot(true, false, true));
        assert!(!should_scroll_to_slot(true, true, true));
        assert!(!should_scroll_to_slot(false, false, false));
        assert!(should_scroll_to_slot(true, false, false));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn the_sheet_says_when_nothing_is_left_for_today() {
        use std::rc::Rc;

        use dioxus::prelude::*;
        use werdy_core::{CategoryKey, Deed, DeedRule, Schedule, SlotKey, WerdyDay};
        use werdy_store::{MemoryStore, OwnerData, Store};

        use super::{AppState, DeedId, Sheet, provide_fold_choices};
        use crate::state::Tap;
        use crate::ui::context::Actions;

        fn today() -> WerdyDay {
            WerdyDay::new(2026, 12, 9).unwrap()
        }

        #[component]
        fn Harness(marked: bool, past: bool) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let store = use_hook(|| {
                let store = MemoryStore::default();
                let rule = DeedRule {
                    schedule: Schedule::EveryDay,
                    target: None,
                    category: CategoryKey::new("worship"),
                    slot: SlotKey::new("fajr"),
                };
                let records = OwnerData {
                    setup: werdy_store::SetupState {
                        first_run_complete: true,
                        ..Default::default()
                    },
                    deeds: vec![Deed::new(
                        DeedId(1),
                        WerdyDay::new(2026, 12, 1).unwrap(),
                        rule,
                    )],
                    ..OwnerData::default()
                };
                store.save(&records).unwrap();
                Rc::new(store) as Rc<dyn Store>
            });
            let state = use_signal(|| {
                let mut app = AppState::start(store.as_ref(), today(), vec![SlotKey::new("fajr")]);
                app.data.settings.language = "en".into();
                if past {
                    app.show_previous_day();
                }
                if marked {
                    app.tap(DeedId(1), Tap::Done);
                }
                app
            });
            let store = use_signal(|| store);
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store));
            use_context_provider(|| Signal::new("fajr"));
            provide_fold_choices(today());
            rsx! { Sheet {} }
        }

        // A finished day has nothing open either, but it is not today.
        for (marked, past, clear) in [
            (false, false, false),
            (true, false, true),
            (true, true, false),
        ] {
            let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { marked, past });
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom);
            assert_eq!(
                html.contains("Nothing left for today."),
                clear,
                "marked {marked}, past {past}"
            );
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn unmarked_slot_deed_ids_skips_marked_and_non_due_rows() {
        use werdy_core::{Amount, DeedId, Mark, RowTag, SheetRow, Target};

        let make_row =
            |id: u64, mark: Option<Mark>, target: Option<u32>, tag: Option<RowTag>| SheetRow {
                deed_id: DeedId(id),
                mark,
                added_later: false,
                target: target.map(|amount| Target::new(amount, "pages").unwrap()),
                tag,
            };

        assert!(super::unmarked_slot_deed_ids(&[]).is_empty());

        let all_marked = [
            make_row(1, Some(Mark::Done), None, None),
            make_row(2, Some(Mark::partial_without_target()), None, None),
            make_row(3, Some(Mark::Missed), None, None),
            make_row(4, Some(Mark::Count(Amount::whole(0))), Some(5), None),
        ];
        assert!(super::unmarked_slot_deed_ids(&all_marked).is_empty());

        let mixed = [
            make_row(1, Some(Mark::Done), None, None),
            make_row(2, None, None, None),
            make_row(3, Some(Mark::partial_without_target()), None, None),
            make_row(4, Some(Mark::Missed), None, None),
            make_row(5, None, Some(10), None),
            make_row(6, None, None, Some(RowTag::WhenItComesUp)),
            make_row(7, None, None, Some(RowTag::ThisWeek)),
        ];
        assert_eq!(
            super::unmarked_slot_deed_ids(&mixed),
            vec![
                (DeedId(2), None),
                (DeedId(5), Some(Amount::whole(10))),
                (DeedId(7), None)
            ]
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn mark_rest_done_marks_only_unmarked_deeds_without_overwriting_existing_marks() {
        use werdy_core::{
            Amount, CategoryKey, Deed, DeedId, DeedRule, Mark, Schedule, SlotKey, Target, WerdyDay,
        };
        use werdy_store::{MemoryStore, OwnerData, Store};

        let day = WerdyDay::new(2026, 12, 9).unwrap();
        let store = MemoryStore::default();
        let mut records = OwnerData::default();
        let make_deed = |id: u64, target: Option<u32>| {
            Deed::new(
                DeedId(id),
                day,
                DeedRule {
                    schedule: Schedule::EveryDay,
                    target: target.map(|amount| Target::new(amount, "pages").unwrap()),
                    category: CategoryKey::new("worship"),
                    slot: SlotKey::new("fajr"),
                },
            )
        };
        records.deeds = vec![
            make_deed(1, None),
            make_deed(2, None),
            make_deed(3, None),
            make_deed(4, None),
            make_deed(5, Some(10)),
        ];
        store.save(&records).unwrap();
        let mut state = super::AppState::start(&store, day, vec![SlotKey::new("fajr")]);
        state.tap(DeedId(1), super::Tap::Done);
        state.tap(DeedId(2), super::Tap::Partial);
        state.tap(DeedId(3), super::Tap::Missed);

        super::mark_rest_done(
            &mut state,
            day,
            &[
                (DeedId(1), None),
                (DeedId(2), None),
                (DeedId(3), None),
                (DeedId(4), None),
                (DeedId(5), Some(Amount::whole(10))),
            ],
        );

        assert_eq!(state.mark(DeedId(1)), Some(Mark::Done));
        assert_eq!(state.mark(DeedId(2)), Some(Mark::partial_without_target()));
        assert_eq!(state.mark(DeedId(3)), Some(Mark::Missed));
        assert_eq!(state.mark(DeedId(4)), Some(Mark::Done));
        assert_eq!(state.mark(DeedId(5)), Some(Mark::Count(Amount::whole(10))));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn mark_rest_done_ignores_tap_when_viewed_day_changed() {
        use werdy_core::{
            Amount, CategoryKey, Deed, DeedId, DeedRule, Mark, Schedule, SlotKey, Target, WerdyDay,
        };
        use werdy_store::{MemoryStore, OwnerData, Store};

        let day = WerdyDay::new(2026, 12, 9).unwrap();
        let next_day = day.next().unwrap();
        let store = MemoryStore::default();
        let records = OwnerData {
            deeds: vec![
                Deed::new(
                    DeedId(1),
                    day,
                    DeedRule {
                        schedule: Schedule::EveryDay,
                        target: None,
                        category: CategoryKey::new("worship"),
                        slot: SlotKey::new("fajr"),
                    },
                ),
                Deed::new(
                    DeedId(2),
                    day,
                    DeedRule {
                        schedule: Schedule::EveryDay,
                        target: Some(Target::new(10, "pages").unwrap()),
                        category: CategoryKey::new("worship"),
                        slot: SlotKey::new("fajr"),
                    },
                ),
            ],
            ..OwnerData::default()
        };
        store.save(&records).unwrap();
        let mut state = super::AppState::start(&store, day, vec![SlotKey::new("fajr")]);
        state.today = next_day;
        state.viewing = next_day;

        let targets = [(DeedId(1), None), (DeedId(2), Some(Amount::whole(10)))];
        super::mark_rest_done(&mut state, day, &targets);
        assert_eq!(state.mark(DeedId(1)), None);
        assert_eq!(state.mark(DeedId(2)), None);
        assert!(state.data.marks.is_empty());

        super::mark_rest_done(&mut state, next_day, &targets);
        assert_eq!(state.mark(DeedId(1)), Some(Mark::Done));
        assert_eq!(state.mark(DeedId(2)), Some(Mark::Count(Amount::whole(10))));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn slot_done_rest_pill_shows_only_when_open_editable_and_unmarked() {
        use std::rc::Rc;

        use dioxus::prelude::*;
        use werdy_core::{DeedId, Mark, SheetRow, SheetSlot, SlotKey, WerdyDay};
        use werdy_store::{MemoryStore, Store};

        use super::{AppState, SlotGroup};
        use crate::sheet_view::SlotProgress;
        use crate::ui::context::Actions;
        use crate::ui::sharing::ReadOnly;

        fn render_slot(open: bool, read_only: bool, rows: Vec<SheetRow>) -> String {
            #[component]
            fn Harness(open: bool, read_only: bool, rows: Vec<SheetRow>) -> Element {
                use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
                let store = use_hook(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
                let day = WerdyDay::new(2026, 12, 9).unwrap();
                let state = use_signal(|| {
                    let mut app = AppState::start(store.as_ref(), day, Vec::new());
                    app.data.settings.language = "en".into();
                    app
                });
                let store_signal = use_signal(|| store);
                use_context_provider(|| state);
                use_context_provider(|| Actions::new(state, store_signal));
                if read_only {
                    use_context_provider(|| ReadOnly(true));
                }
                let marked = rows.iter().filter(|row| row.mark.is_some()).count();
                let total = rows.len();
                let slot = SheetSlot {
                    slot: SlotKey::new("fajr"),
                    rows,
                    complete: marked == total,
                    all_entered: marked == total,
                };
                rsx! {
                    SlotGroup {
                        viewed_day: day,
                        jumuah: false,
                        slot,
                        progress: SlotProgress { marked, total, complete: marked == total },
                        open,
                        on_toggle: |_| {},
                    }
                }
            }
            let mut dom = VirtualDom::new_with_props(
                Harness,
                HarnessProps {
                    open,
                    read_only,
                    rows,
                },
            );
            dom.rebuild_in_place();
            dioxus_ssr::render(&dom)
        }

        let unmarked_rows = vec![SheetRow {
            deed_id: DeedId(1),
            mark: None,
            added_later: false,
            target: None,
            tag: None,
        }];
        let marked_rows = vec![SheetRow {
            deed_id: DeedId(1),
            mark: Some(Mark::Done),
            added_later: false,
            target: None,
            tag: None,
        }];

        let open_html = render_slot(true, false, unmarked_rows.clone());
        assert!(open_html.contains("class=\"slot-done-rest\""));
        assert!(open_html.contains("Done rest"));

        assert!(!render_slot(false, false, unmarked_rows.clone()).contains("slot-done-rest"));
        assert!(!render_slot(true, true, unmarked_rows).contains("slot-done-rest"));
        assert!(!render_slot(true, false, marked_rows).contains("slot-done-rest"));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn the_jumuah_section_heading_and_chip_read_jumuah() {
        use std::rc::Rc;

        use dioxus::prelude::*;
        use werdy_core::{DeedId, SheetRow, SheetSlot, SlotKey, WerdyDay};
        use werdy_store::{MemoryStore, Store};

        use super::{AppState, SlotChip, SlotGroup};
        use crate::sheet_view::SlotProgress;
        use crate::ui::context::Actions;

        fn render_dhuhr(jumuah: bool) -> String {
            #[component]
            fn Harness(jumuah: bool) -> Element {
                let day = WerdyDay::new(2026, 12, 11).unwrap();
                use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
                let store = use_hook(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
                let state = use_signal(|| {
                    let mut app = AppState::start(store.as_ref(), day, Vec::new());
                    app.data.settings.language = "en".into();
                    app
                });
                let store_signal = use_signal(|| store);
                use_context_provider(|| state);
                use_context_provider(|| Actions::new(state, store_signal));
                let slot = SheetSlot {
                    slot: SlotKey::new("dhuhr"),
                    rows: vec![SheetRow {
                        deed_id: DeedId(1),
                        mark: None,
                        added_later: false,
                        target: None,
                        tag: None,
                    }],
                    complete: false,
                    all_entered: false,
                };
                let progress = SlotProgress {
                    marked: 0,
                    total: 1,
                    complete: false,
                };
                rsx! {
                    SlotChip {
                        jumuah,
                        slot: slot.slot.clone(),
                        progress,
                        current: false,
                        on_jump: |_| {},
                    }
                    SlotGroup { viewed_day: day, jumuah, slot, progress, open: true, on_toggle: |_| {} }
                }
            }
            let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { jumuah });
            dom.rebuild_in_place();
            dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
        }

        let friday = render_dhuhr(true);
        assert!(friday.contains("<span class=\"slot-name\">Jumuah</span>"));
        assert!(friday.contains("<span>Jumuah</span>"));
        assert!(!friday.contains("Dhuhr"));
        // The section keeps its Dhuhr key, so jumps and fold choices still find it.
        assert!(friday.contains("id=\"slot-dhuhr\""));

        // A Friday whose Dhuhr section still holds the plain Dhuhr deeds keeps the Dhuhr name.
        let plain = render_dhuhr(false);
        assert!(plain.contains("<span class=\"slot-name\">Dhuhr</span>"));
        assert!(!plain.contains("Jumuah"));
    }

    #[test]
    fn milestone_chip_text_formats_both_languages() {
        let texts = crate::i18n::Texts::load();
        let en_one = texts
            .get(
                crate::i18n::Language::English,
                "sheet-milestone-chip",
                &[("days", fluent_bundle::FluentValue::from(1))],
            )
            .replace(['\u{2068}', '\u{2069}'], "");
        let en_seven = texts
            .get(
                crate::i18n::Language::English,
                "sheet-milestone-chip",
                &[("days", fluent_bundle::FluentValue::from(7))],
            )
            .replace(['\u{2068}', '\u{2069}'], "");
        let ar_seven = texts
            .get(
                crate::i18n::Language::Arabic,
                "sheet-milestone-chip",
                &[("days", fluent_bundle::FluentValue::from(7))],
            )
            .replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(en_one, "1 day kept");
        assert_eq!(en_seven, "7 days kept");
        assert_eq!(ar_seven, "7 أيام من التدوين");
    }
}

/// The grace day or fresh start line, shown once on Today (0068, #432).
#[component]
fn StreakMomentLine(moment: crate::state::StreakMoment) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let day = moment.day();
    let (text, best) = match moment {
        crate::state::StreakMoment::Grace { current, .. } => (
            i18n.t_with(
                "streak-moment-grace",
                &[("days", FluentValue::from(current))],
            ),
            None,
        ),
        crate::state::StreakMoment::FreshStart { length, best, .. } => (
            i18n.t_with(
                "streak-moment-fresh",
                &[("length", FluentValue::from(length))],
            ),
            Some(i18n.t_with("streak-best", &[("days", FluentValue::from(best))])),
        ),
    };
    rsx! {
        div { class: "streak-moment", role: "status",
            span { class: "streak-moment-icon", aria_hidden: "true", super::streak::FlameIcon { size: 18 } }
            p { class: "streak-moment-text",
                "{text}"
                if let Some(best) = best {
                    span { class: "streak-moment-best", "{best}" }
                }
            }
            button {
                r#type: "button",
                class: "milestone-chip-dismiss",
                aria_label: i18n.t("streak-moment-dismiss"),
                title: i18n.t("streak-moment-dismiss"),
                // Remember, not change: a clock problem must never keep it up.
                onclick: move |_| actions.remember(|app| app.dismiss_streak_moment(day)),
                CrossIcon {}
            }
        }
    }
}

//! The daily sheet: one surface of foldable slots, with a strip of slot chips.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{DeedId, RowTag, SheetRow, SheetSlot, SlotKey, WerdyDay};
use werdy_store::DeedName;

use super::context::{use_actions, use_i18n};
use super::icons::{CheckIcon, CrossIcon, FoldChevron, LineIcon, NoteIcon, line};
use super::marks::{CountEntry, CountTag, MarkButton};
#[cfg(any(test, target_arch = "wasm32"))]
use super::reminder_open::ReminderTarget;
use crate::platform;
use crate::sheet_view::{
    FoldChoices, SheetJump, SlotProgress, catch_up_tint, caught_up_today, first_sheet_jump,
    fold_all_opens, folds_on_its_own, section_views,
};
use crate::starter::place_name_key;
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
    let (sheet, full_sheet, today, open_count) = {
        let app = state.read();
        (
            app.sheet_on_screen(),
            app.showing_unmarked().then(|| app.sheet()),
            app.today,
            app.summary().open,
        )
    };
    let mut choices = use_context::<Signal<FoldChoices>>();
    use_effect(move || {
        let today = state.read().today;
        if !choices.peek().is_for(today) {
            choices.write().reset_for(today);
        }
    });
    let (welcome, milestone, is_today) = {
        let app = state.read();
        if app.is_today() && !read_only {
            (app.welcome_visible, app.milestone_notice(), true)
        } else {
            (false, None, app.is_today())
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
            .and_then(|data| data.sayings.into_iter().find(|entry| entry.is_verified()))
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

    let opens: Vec<bool> = {
        let app = state.read();
        let yellow = app.note_candidates(viewed_day);
        let read_only = super::sharing::read_only();
        sections
            .iter()
            .map(|section| {
                let slot = &section.slot;
                let caught_up = !read_only
                    && slot
                        .rows
                        .iter()
                        .any(|row| caught_up_today(&app, viewed_day, row.deed_id));
                choices.read().open(
                    today,
                    viewed_day,
                    &slot.slot,
                    folds_on_its_own(slot, &yellow) && !caught_up,
                )
            })
            .collect()
    };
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
                                crate::i18n::Language::Arabic => saying.text_ar,
                                crate::i18n::Language::English => saying.text_en,
                            }))])}
                        }
                        small { {i18n.t_with("sheet-saying-source", &[("source", FluentValue::from(saying.source))])} }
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
            if !sections.is_empty() {
                nav { class: "slot-strip", aria_label: i18n.t("sheet-slots"),
                    onmounted: move |_| observe_strip_height(),
                    for (section, open) in sections.iter().zip(opens.iter().copied()) {
                        SlotChip {
                            key: "{section.slot.slot.0}",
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
    slot: SlotKey,
    progress: SlotProgress,
    current: bool,
    on_jump: EventHandler<SlotKey>,
) -> Element {
    let i18n = use_i18n();
    let name = i18n.t(&place_name_key(&slot.0));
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
fn unmarked_slot_deed_ids(rows: &[SheetRow]) -> Vec<(DeedId, Option<u32>)> {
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
fn mark_rest_done(state: &mut AppState, expected_day: WerdyDay, targets: &[(DeedId, Option<u32>)]) {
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
    slot: SheetSlot,
    progress: SlotProgress,
    open: bool,
    on_toggle: EventHandler<SlotKey>,
) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let name = i18n.t(&place_name_key(&slot.slot.0));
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
    let actions = use_actions();
    let read_only = super::sharing::read_only();
    let mut catch_up_failed_on = use_signal(|| None::<WerdyDay>);
    let name = match state.read().deed_name(row.deed_id) {
        Some(DeedName::Key(key)) => i18n.t(key),
        Some(DeedName::Text(text)) => text.clone(),
        None => String::new(),
    };
    let deed_id = row.deed_id;
    let mark = row.mark;
    let target = row.target.as_ref().map(|target| target.amount());
    // Yellow deeds get a note button: the main way into notes per deed.
    let note_open = super::note::use_note_open().filter(|_| !read_only);
    let (day, yellow, noted, caught_up, can_catch_up, catch_up_tint) = {
        let app = state.read();
        let day = app.viewing;
        let caught_up = !read_only && caught_up_today(&app, day, deed_id);
        (
            day,
            app.note_candidates(day).contains(&deed_id),
            app.note_covering(day, deed_id).is_some(),
            caught_up,
            !read_only
                && !caught_up
                && app.today.previous().ok() == Some(day)
                && app.can_catch_up(deed_id, day),
            catch_up_tint(&app, day, deed_id),
        )
    };
    let catch_up_failed = catch_up_failed_on() == Some(day) && !caught_up;

    rsx! {
        li {
            div { class: "deed-row", role: "group", aria_labelledby: "deed-name-{deed_id.0}",
                "data-catch-up": catch_up_tint,
                div { class: "deed-identity",
                    span { class: "deed-name", id: "deed-name-{deed_id.0}", "{name}" }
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
                    MarkButton { deed_id, tap: Tap::Missed, mark, target }
                    if let Some(target) = target {
                        CountEntry { deed_id, mark, target }
                    } else if !state.read().is_binary_congregation(deed_id) {
                        MarkButton { deed_id, tap: Tap::Partial, mark, target: None }
                    }
                    MarkButton { deed_id, tap: Tap::Done, mark, target }
                }
                if can_catch_up || caught_up || catch_up_failed {
                    div { class: "sheet-catch-up-line",
                        if can_catch_up {
                            button {
                                r#type: "button",
                                class: "sheet-catch-up",
                                aria_label: i18n.t_with("sheet-catch-up-aria", &[("deed", FluentValue::from(name.clone()))]),
                                onclick: move |_| {
                                    let mut applied = false;
                                    actions.change(|app| {
                                        if app.viewing == day {
                                            applied = caught_up_today(app, day, deed_id)
                                                || app.catch_up_remaining(deed_id, day).is_ok();
                                        }
                                    });
                                    catch_up_failed_on.set((!applied).then_some(day));
                                },
                                {i18n.t("sheet-catch-up")}
                            }
                        }
                        if caught_up {
                            span { class: "sheet-caught-up", role: "status", {i18n.t("sheet-caught-up")} }
                        }
                        if catch_up_failed {
                            span { class: "sheet-catch-up-error", role: "alert", {i18n.t("sheet-catch-up-error")} }
                        }
                    }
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
                                    weight: werdy_core::Weight::DEFAULT,
                                    catch_up: true,
                                },
                            )
                        })
                        .collect(),
                    first_run_complete: true,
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
    fn unmarked_slot_deed_ids_skips_marked_and_non_due_rows() {
        use werdy_core::{DeedId, Mark, RowTag, SheetRow, Target};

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
            make_row(4, Some(Mark::Count(0)), Some(5), None),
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
            vec![(DeedId(2), None), (DeedId(5), Some(10)), (DeedId(7), None)]
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn mark_rest_done_marks_only_unmarked_deeds_without_overwriting_existing_marks() {
        use werdy_core::{
            CategoryKey, Deed, DeedId, DeedRule, Mark, Schedule, SlotKey, Target, Weight, WerdyDay,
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
                    weight: Weight::DEFAULT,
                    catch_up: true,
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
                (DeedId(5), Some(10)),
            ],
        );

        assert_eq!(state.mark(DeedId(1)), Some(Mark::Done));
        assert_eq!(state.mark(DeedId(2)), Some(Mark::partial_without_target()));
        assert_eq!(state.mark(DeedId(3)), Some(Mark::Missed));
        assert_eq!(state.mark(DeedId(4)), Some(Mark::Done));
        assert_eq!(state.mark(DeedId(5)), Some(Mark::Count(10)));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn mark_rest_done_ignores_tap_when_viewed_day_changed() {
        use werdy_core::{
            CategoryKey, Deed, DeedId, DeedRule, Mark, Schedule, SlotKey, Target, Weight, WerdyDay,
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
                        weight: Weight::DEFAULT,
                        catch_up: true,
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
                        weight: Weight::DEFAULT,
                        catch_up: true,
                    },
                ),
            ],
            ..OwnerData::default()
        };
        store.save(&records).unwrap();
        let mut state = super::AppState::start(&store, day, vec![SlotKey::new("fajr")]);
        state.today = next_day;
        state.viewing = next_day;

        let targets = [(DeedId(1), None), (DeedId(2), Some(10))];
        super::mark_rest_done(&mut state, day, &targets);
        assert_eq!(state.mark(DeedId(1)), None);
        assert_eq!(state.mark(DeedId(2)), None);
        assert!(state.data.marks.is_empty());

        super::mark_rest_done(&mut state, next_day, &targets);
        assert_eq!(state.mark(DeedId(1)), Some(Mark::Done));
        assert_eq!(state.mark(DeedId(2)), Some(Mark::Count(10)));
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
    fn yesterday_row_shows_catch_up_action_then_saved_status() {
        use std::rc::Rc;

        use dioxus::prelude::*;
        use werdy_core::{DeedId, Mark, MarkEntry, WerdyDay};
        use werdy_store::{MemoryStore, Store};

        use super::{AppState, DeedRow};
        use crate::starter::{five_prayers, slot_order};
        use crate::ui::context::Actions;
        use crate::ui::sharing::ReadOnly;

        #[component]
        fn Harness(read_only: bool, caught_up: bool, next_day: bool) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let yesterday = WerdyDay::new(2026, 12, 8).unwrap();
            let today = WerdyDay::new(2026, 12, 9).unwrap();
            let deed_id = DeedId(1);
            let store = use_hook(|| {
                let store = Rc::new(MemoryStore::default());
                let mut records = five_prayers(yesterday).unwrap();
                records.set_mark(
                    deed_id,
                    yesterday,
                    Some(MarkEntry::new(Mark::Missed, yesterday)),
                    1,
                );
                store.save(&records).unwrap();
                store as Rc<dyn Store>
            });
            let state = use_signal(|| {
                let mut app = AppState::start(store.as_ref(), today, slot_order());
                app.data.settings.language = "en".into();
                app.viewing = yesterday;
                if caught_up {
                    app.catch_up_remaining(deed_id, yesterday).unwrap();
                }
                if next_day {
                    app.update_today(today.next().unwrap());
                }
                app
            });
            let store_signal = use_signal(|| store);
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store_signal));
            use_context_provider(|| ReadOnly(read_only));
            let row = state.read().sheet().slots[0].rows[0].clone();
            rsx! { DeedRow { row } }
        }

        for (read_only, caught_up, next_day) in [
            (false, false, false),
            (true, false, false),
            (false, true, false),
            (true, true, false),
            (false, true, true),
        ] {
            let mut dom = VirtualDom::new_with_props(
                Harness,
                HarnessProps {
                    read_only,
                    caught_up,
                    next_day,
                },
            );
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom);
            assert_eq!(
                html.contains("class=\"sheet-catch-up\""),
                !caught_up && !read_only
            );
            assert_eq!(
                html.contains("Caught up today"),
                caught_up && !read_only && !next_day
            );
            assert_eq!(html.contains("Added later"), caught_up);
            assert_eq!(html.contains("data-catch-up="), caught_up);
            assert_eq!(html.contains("data-catch-up=\"partial\""), caught_up);
            assert!(html.contains("data-kind=\"done\""));
        }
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

//! The daily sheet: one surface of foldable slots, with a strip of slot chips.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{RowTag, SheetRow, SheetSlot, SlotKey, WerdyDay};
use werdy_store::DeedName;

use super::context::{use_actions, use_i18n};
use super::icons::{CheckIcon, FoldChevron, LineIcon, NoteIcon, line};
use super::marks::{CountEntry, CountTag, MarkButton};
use crate::platform;
use crate::sheet_view::{
    FoldChoices, SlotProgress, fold_all_opens, folds_on_its_own, nearest_slot, section_views,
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
        if app.is_today() && !super::sharing::read_only() {
            (app.welcome_visible, app.milestone_notice(), true)
        } else {
            (false, None, app.is_today())
        }
    };
    let whats_new = {
        let app = state.read();
        if app.is_today() && !super::sharing::read_only() {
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
        if last_scroll_day() == Some(day) {
            return;
        }
        if !app.is_today() {
            last_scroll_day.set(Some(day));
            return;
        }
        if !should_scroll_to_slot(
            app.is_today(),
            welcome || has_whats_new,
            milestone.is_some(),
        ) {
            return;
        }
        last_scroll_day.set(Some(day));
        let shown: Vec<SlotKey> = app
            .sheet_on_screen()
            .slots
            .into_iter()
            .map(|slot| slot.slot)
            .collect();
        let wanted = *clock_slot.peek();
        if let Some(slot) = nearest_slot(&shown, &app.slot_order, wanted) {
            platform::scroll_slot(&slot.0);
        }
    });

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
            if let Some(level) = milestone {
                div { class: "sheet-notice sheet-milestone",
                    p { {i18n.t_with("sheet-milestone", &[("days", FluentValue::from(level))])} }
                    button { class: "notice-dismiss", aria_label: i18n.t("sheet-dismiss-milestone"),
                        onclick: move |_| actions.change(|app| app.dismiss_milestone(level)),
                        {i18n.t("sheet-dismiss-milestone")}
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
                    if is_today && full_sheet.is_none() && open_count > 0 && !super::sharing::read_only() {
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

/// One place on the sheet, a time slot or a group (0045): a thin heading
/// that stays in view, and its deed rows.
#[component]
fn SlotGroup(
    slot: SheetSlot,
    progress: SlotProgress,
    open: bool,
    on_toggle: EventHandler<SlotKey>,
) -> Element {
    let i18n = use_i18n();
    let name = i18n.t(&place_name_key(&slot.slot.0));
    let count = i18n.t_with(
        "slot-count",
        &[
            ("marked", FluentValue::from(progress.marked)),
            ("total", FluentValue::from(progress.total)),
        ],
    );
    let has_late_mark = slot.rows.iter().any(|row| row.added_later);
    let key = slot.slot.clone();

    rsx! {
        div { class: "slot",
            id: "slot-{slot.slot.0}",
            "data-open": if open { "true" } else { "false" },
            h2 { class: "slot-heading",
                button {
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

/// One deed: its name and its mark controls. Yes or no deeds get done,
/// partial and missed; counted deeds get done, a typed count and missed.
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
                    } else {
                        MarkButton { deed_id, tap: Tap::Partial, mark, target: None }
                    }
                    MarkButton { deed_id, tap: Tap::Done, mark, target }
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
                Some("0.5.0"),
                "0.6.0",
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
        assert!(html.contains("Settings has its own tab"));
        assert!(html.contains("A note for each deed"));
        assert!(html.contains("3 changes"));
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
}

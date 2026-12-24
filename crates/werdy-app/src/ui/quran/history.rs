//! The logs, newest first, deleting one, and the offer to make a count whole
//! when it is behind today's logs.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{Mark, QuranLogEntry, QuranLogId, QuranLogKind};

use super::super::context::{I18n, use_actions, use_i18n};
use super::super::header::date_text;
use super::super::note::deed_name;
use super::super::sharing::read_only;
use super::super::summary::StatusBanner;
use super::dialog::Dialog;
use super::{order_for, portion_text};
use crate::state::{AppState, Removal};
use crate::{platform, quran};

const DELETE: &str = "quran-delete";
/// How many logs show before "Show more".
const PAGE: usize = 10;

fn kind_key(kind: QuranLogKind) -> &'static str {
    match kind {
        QuranLogKind::Revised => "quran-kind-revised",
        _ => "quran-kind-memorised",
    }
}

/// The logs with a day, the latest day and then the latest write first.
fn newest_first(app: &AppState) -> Vec<QuranLogEntry> {
    let data = &app.data;
    let mut logs: Vec<&QuranLogEntry> = (data.quran_logs.iter())
        .filter(|entry| entry.log().day.is_some())
        .collect();
    logs.sort_by_key(|entry| {
        let written = data.quran_log_revisions.get(&entry.id()).copied();
        std::cmp::Reverse((entry.log().day, written))
    });
    logs.into_iter().cloned().collect()
}

#[component]
pub fn History(on_delete: EventHandler<QuranLogId>) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let mut shown = use_signal(|| PAGE);
    let Some(data) = quran::data() else {
        return rsx! {};
    };
    let app = state.read();
    let logs = newest_first(&app);
    if logs.is_empty() {
        return rsx! {};
    }

    rsx! {
        div { class: "quran-panel",
            h2 { {i18n.t("quran-history")} }
            ul { class: "quran-lines",
                for entry in logs.iter().take(shown()) {
                    li { key: "{entry.id().0}",
                        strong { {i18n.t(kind_key(entry.log().kind))} }
                        span { {portion_text(&i18n, data, &entry.log().ranges, order_for(data, &app, entry.log().kind))} }
                        if let Some(day) = entry.log().day {
                            small { class: "quran-why", {date_text(&i18n, day)} }
                        }
                        if !read_only() {
                            button {
                                r#type: "button",
                                class: "secondary-button",
                                id: "quran-delete-{entry.id().0}",
                                onclick: {
                                    let id = entry.id();
                                    move |_| on_delete.call(id)
                                },
                                {i18n.t("quran-delete")}
                            }
                        }
                    }
                }
            }
            if logs.len() > shown() {
                button {
                    r#type: "button",
                    class: "secondary-button",
                    onclick: move |_| shown += PAGE,
                    {i18n.t("quran-history-more")}
                }
            }
        }
    }
}

/// What deleting does to one deed, in words.
fn removal_text(i18n: &I18n, app: &AppState, removal: Removal) -> String {
    let name = (
        "deed",
        FluentValue::from(deed_name(&app.data, removal.deed, i18n)),
    );
    let count = |mark: Mark| match mark {
        Mark::Count(count) => i18n.amount(count),
        _ => i18n.t("quran-mark-done"),
    };
    match removal.change {
        None => i18n.t_with("quran-delete-kept", &[name]),
        Some((_, None)) => i18n.t_with("quran-delete-cleared", &[name]),
        Some((before, Some(after))) => i18n.t_with(
            "quran-delete-count",
            &[
                name,
                ("before", FluentValue::from(count(before))),
                ("after", FluentValue::from(count(after))),
            ],
        ),
    }
}

#[component]
pub fn DeleteDialog(
    id: QuranLogId,
    on_close: EventHandler<()>,
    on_deleted: EventHandler<()>,
) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let Some(data) = quran::data() else {
        return rsx! {};
    };
    let app = state.read();
    let entry = app.data.quran_logs.iter().find(|entry| entry.id() == id);
    let portion = entry.map(|entry| {
        let order = order_for(data, &app, entry.log().kind);
        portion_text(&i18n, data, &entry.log().ranges, order)
    });
    let removals: Vec<String> = app
        .quran_removals(id)
        .into_iter()
        .map(|removal| removal_text(&i18n, &app, removal))
        .collect();
    let close = move || {
        platform::close_modal(DELETE);
        on_close.call(());
    };

    rsx! {
        Dialog { id: DELETE, title: i18n.t("quran-delete-title"), on_close,
            if let Some(line) = portion {
                p { "{line}" }
            }
            if removals.is_empty() {
                p { class: "quran-why", {i18n.t("quran-delete-none")} }
            }
            ul { class: "quran-lines",
                for line in removals {
                    li { key: "{line}", "{line}" }
                }
            }
            div { class: "quran-question-foot",
                StatusBanner {}
                div { class: "quran-question-actions",
                    button {
                        r#type: "button",
                        class: "danger-button",
                        onclick: move |_| {
                            actions.change_with_store(|app, store| app.delete_quran(store, id));
                            let gone = !state.peek().data.quran_logs.iter().any(|one| one.id() == id);
                            if gone {
                                platform::close_modal(DELETE);
                                on_deleted.call(());
                            }
                        },
                        {i18n.t("quran-delete")}
                    }
                    button {
                        r#type: "button",
                        class: "secondary-button",
                        onclick: move |_| close(),
                        {i18n.t("quran-before-cancel")}
                    }
                }
            }
        }
    }
}

/// A count behind today's logs, which only the person puts right.
#[component]
pub fn BehindOffers() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let app = state.read();

    rsx! {
        for behind in app.quran_behind() {
            div { key: "{behind.deed.0}", class: "quran-panel",
                p {
                    {
                        i18n.t_with(
                            "quran-behind",
                            &[
                                ("deed", FluentValue::from(deed_name(&app.data, behind.deed, &i18n))),
                                ("count", FluentValue::from(i18n.amount(behind.count))),
                                ("logged", FluentValue::from(i18n.amount(behind.logged))),
                            ],
                        )
                    }
                }
                button {
                    r#type: "button",
                    class: "secondary-button",
                    onclick: move |_| {
                        actions.change_with_store(|app, store| app.make_count(store, behind.deed));
                    },
                    {
                        i18n.t_with(
                            "quran-behind-fix",
                            &[("logged", FluentValue::from(i18n.amount(behind.logged)))],
                        )
                    }
                }
            }
        }
    }
}

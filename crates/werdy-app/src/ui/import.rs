//! The Import marks page of Settings (issue 171).
//!
//! The person downloads the template (their own deeds as columns, the last
//! week as rows, with the marks already logged), fills it in Excel or Google
//! Sheets, and picks the file again. werdy shows what it would add and what
//! it skips, and writes nothing until the person confirms. The rules live in
//! `crate::import`, with tests.

use dioxus::prelude::*;
use werdy_core::{DeedId, WerdyDay};
use werdy_store::DeedName;

use super::context::{I18n, use_actions, use_i18n};
use crate::i18n::{Language, Texts};
use crate::import::{
    DeedNames, ImportError, ImportPlan, MAX_IMPORT_BYTES, ProblemKind, column_letter, plan_import,
    read_table, template_csv,
};
use crate::state::AppState;

/// Days in the template, today included.
const TEMPLATE_DAYS: usize = 7;

/// Whether this build can save and pick files: the browser can. The Android
/// webview needs its own file chooser and download handling first.
pub const IMPORT_AVAILABLE: bool = cfg!(any(test, target_arch = "wasm32"));

/// Where the page stands.
#[derive(Clone, Debug, PartialEq)]
enum Step {
    Ready,
    Reading,
    Failed(ImportError),
    /// The plan, and the records it was made for: a preview never lands in
    /// another account's records after a switch in another tab.
    Preview(ImportPlan, u64),
    /// Marks added, and marks the preview planned.
    Done(usize, usize),
}

#[component]
pub fn ImportSection() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let texts = use_context::<std::rc::Rc<Texts>>();
    let mut step = use_signal(|| Step::Ready);
    // A new key after each pick clears the input, so the same file, fixed and
    // saved under the same name, can be picked again.
    let mut picks = use_signal(|| 0_u32);

    let download = {
        let i18n = i18n.clone();
        let texts = texts.clone();
        move |_| {
            let app = state.read();
            let csv = template_for(&app, &i18n, &texts);
            save_file("werdy-template.csv", &csv);
        }
    };

    let pick = {
        let texts = texts.clone();
        move |event: FormEvent| {
            let texts = texts.clone();
            async move {
                let Some(file) = event.files().into_iter().next() else {
                    return;
                };
                picks += 1;
                // Only the newest pick may change the page.
                let pick = picks();
                if usize::try_from(file.size()).map_or(true, |size| size > MAX_IMPORT_BYTES) {
                    step.set(Step::Failed(ImportError::TooLarge));
                    return;
                }
                step.set(Step::Reading);
                let Ok(bytes) = file.read_bytes().await else {
                    if picks() == pick {
                        step.set(Step::Failed(ImportError::Unreadable));
                    }
                    return;
                };
                if picks() != pick {
                    return;
                }
                let next = {
                    let app = state.read();
                    read_table(&bytes).and_then(|table| {
                        plan_import(
                            &table,
                            &app.data,
                            &deed_names(&app, &texts),
                            current_day(&app),
                        )
                    })
                };
                let generation = state.read().records_generation;
                step.set(match next {
                    Ok(plan) => Step::Preview(plan, generation),
                    Err(error) => Step::Failed(error),
                });
            }
        }
    };

    let current = step.read().clone();
    rsx! {
        div { class: "settings-card import-card",
            p { class: "settings-help", {i18n.t("import-intro")} }
            ol { class: "import-steps",
                li { {i18n.t("import-step-template")} }
                li { {i18n.t("import-step-fill")} }
                li { {i18n.t("import-step-pick")} }
            }
            div { class: "import-actions",
                button { class: "secondary-button", r#type: "button", onclick: download,
                    {i18n.t("import-download")}
                }
                label { class: "primary-button import-pick",
                    {i18n.t("import-pick")}
                    input { key: "{picks}", class: "sr-only", r#type: "file",
                        accept: ".csv,.xlsx,text/csv,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                        onchange: pick,
                    }
                }
            }
            p { class: "settings-help", {i18n.t("import-rules")} }
        }
        match current {
            Step::Ready => rsx! {},
            Step::Reading => rsx! { p { class: "status-banner", role: "status", {i18n.t("import-reading")} } },
            Step::Failed(error) => rsx! {
                p { class: "status-banner", role: "alert", {i18n.t(error_key(&error))} }
            },
            Step::Done(count, planned) => rsx! {
                p { class: "status-banner", role: "status",
                    {i18n.t_with("import-done", &[("count", count.into())])}
                    if planned > count {
                        " "
                        {i18n.t_with("import-changed-since", &[("count", (planned - count).into())])}
                    }
                }
            },
            Step::Preview(plan, generation) => rsx! {
                Preview {
                    plan: plan.clone(),
                    on_confirm: move |_| {
                        // A second click before the page redraws does nothing.
                        if !matches!(*step.peek(), Step::Preview(..)) {
                            return;
                        }
                        if state.peek().records_generation != generation {
                            step.set(Step::Failed(ImportError::NotSaved));
                            return;
                        }
                        let planned = plan.marks.len();
                        step.set(match actions.import_marks(&plan.marks) {
                            Ok(added) => Step::Done(added, planned),
                            Err(error) => Step::Failed(error),
                        });
                    },
                    on_cancel: move |_| step.set(Step::Ready),
                }
            },
        }
    }
}

#[component]
fn Preview(plan: ImportPlan, on_confirm: EventHandler, on_cancel: EventHandler) -> Element {
    let i18n = use_i18n();
    let count = plan.marks.len();
    rsx! {
        section { class: "settings-card import-preview", aria_labelledby: "import-preview-title",
            h2 { class: "card-title", id: "import-preview-title", {i18n.t("import-preview-title")} }
            ul { class: "import-summary",
                li { {i18n.t_with("import-will-add", &[("count", count.into())])} }
                if plan.kept > 0 {
                    li { {i18n.t_with("import-kept", &[("count", plan.kept.into())])} }
                }
                if plan.done_later > 0 {
                    li { {i18n.t_with("import-done-later", &[("count", plan.done_later.into())])} }
                }
                if plan.left_open > 0 {
                    li { {i18n.t_with("import-left-open", &[("count", plan.left_open.into())])} }
                }
                if plan.not_on_sheet > 0 {
                    li { {i18n.t_with("import-not-on-sheet", &[("count", plan.not_on_sheet.into())])} }
                }
                if !plan.unknown_columns.is_empty() {
                    li { {i18n.t_with("import-unknown-columns", &[("names", plan.unknown_columns.join(&i18n.t("import-list-separator")).into())])} }
                }
                if !plan.repeated_columns.is_empty() {
                    li { {i18n.t_with("import-repeated-columns", &[("names", plan.repeated_columns.join(&i18n.t("import-list-separator")).into())])} }
                }
                if plan.problem_count > 0 {
                    li { {i18n.t_with("import-problems", &[("count", plan.problem_count.into())])}
                        ul {
                            for problem in plan.problems.iter() {
                                li { key: "{problem.row}-{problem.column}",
                                    {problem_text(&i18n, problem.row, problem.column, problem.kind)}
                                }
                            }
                        }
                    }
                }
            }
            div { class: "import-actions",
                button { class: "primary-button", r#type: "button", disabled: count == 0,
                    onclick: move |_| on_confirm.call(()),
                    {i18n.t_with("import-confirm", &[("count", count.into())])}
                }
                button { class: "secondary-button", r#type: "button",
                    onclick: move |_| on_cancel.call(()),
                    {i18n.t("import-cancel")}
                }
            }
        }
    }
}

fn problem_text(i18n: &I18n, row: usize, column: usize, kind: ProblemKind) -> String {
    let key = match kind {
        ProblemKind::BadDate => "import-problem-date",
        ProblemKind::BadMark => "import-problem-mark",
        ProblemKind::Future => "import-problem-future",
        ProblemKind::Repeated => "import-problem-repeated",
    };
    i18n.t_with(
        key,
        &[
            ("row", i18n.num(row).into()),
            ("cell", format!("{}{}", column_letter(column), row).into()),
        ],
    )
}

fn error_key(error: &ImportError) -> &'static str {
    match error {
        ImportError::TooLarge => "import-error-large",
        ImportError::TooComplex => "import-error-complex",
        ImportError::Unreadable => "import-error-unreadable",
        ImportError::NoData => "import-error-empty",
        ImportError::NoKnownDeeds => "import-error-no-deeds",
        ImportError::NotSaved => "import-error-not-saved",
        ImportError::ReadOnly => "import-error-read-only",
    }
}

/// Every deed and the names a header may use for it: its name in both
/// languages, so a template made in Arabic reads in English too.
fn deed_names(app: &AppState, texts: &Texts) -> Vec<DeedNames> {
    app.data
        .deeds
        .iter()
        .map(|deed| {
            let mut names = match app.data.names.get(&deed.id) {
                Some(DeedName::Key(key)) => [Language::Arabic, Language::English]
                    .map(|language| texts.get(language, key, &[]))
                    .into(),
                Some(DeedName::Text(text)) => vec![text.clone()],
                None => Vec::new(),
            };
            // The header with the deed's id, which the template gives a name
            // two deeds share. It is read for every deed, so a column still
            // finds its deed after the other one is renamed or deleted.
            for language in [Language::Arabic, Language::English] {
                if let Some(name) = shown_name(app, texts, language, deed.id) {
                    names.push(format!("{name} (#{})", deed.id.0));
                }
            }
            DeedNames {
                id: deed.id,
                names,
                binary: app.is_binary_congregation(deed.id),
                active: !deed.is_archived_on(app.today),
            }
        })
        .collect()
}

/// The name werdy shows for a deed in `language`.
fn shown_name(app: &AppState, texts: &Texts, language: Language, id: DeedId) -> Option<String> {
    match app.data.names.get(&id)? {
        DeedName::Key(key) => Some(texts.get(language, key, &[])),
        DeedName::Text(text) => Some(text.clone()),
    }
}

/// Deeds whose name, in either language, another deed also has, archived
/// deeds included, each with a header in `language` that carries its id,
/// such as "Quran pages (#12)". The template writes these headers, so its
/// columns read back one deed each, even after one of those deeds is
/// archived or deleted: its column then matches no deed instead of moving.
fn shared_names(
    app: &AppState,
    texts: &Texts,
    language: Language,
) -> std::collections::BTreeMap<DeedId, String> {
    let mut owners: std::collections::BTreeMap<String, std::collections::BTreeSet<DeedId>> =
        std::collections::BTreeMap::new();
    for deed in &app.data.deeds {
        for other in [Language::Arabic, Language::English] {
            if let Some(name) = shown_name(app, texts, other, deed.id) {
                owners
                    .entry(crate::import::fold_name(&name))
                    .or_default()
                    .insert(deed.id);
            }
        }
    }
    let clashing: std::collections::BTreeSet<DeedId> = owners
        .into_values()
        .filter(|ids| ids.len() > 1)
        .flatten()
        .collect();
    clashing
        .into_iter()
        .filter_map(|id| {
            let name = shown_name(app, texts, language, id)?;
            Some((id, format!("{name} (#{})", id.0)))
        })
        .collect()
}

/// The template for the deeds on today's sheet, in sheet order, for the
/// last week.
fn template_for(app: &AppState, i18n: &I18n, texts: &Texts) -> String {
    let today = current_day(app);
    let calendar = &app.data.settings.calendar;
    let mut days: Vec<WerdyDay> = Vec::with_capacity(TEMPLATE_DAYS);
    let mut day = today;
    for _ in 0..TEMPLATE_DAYS {
        days.push(day);
        match day.previous() {
            Ok(previous) => day = previous,
            Err(_) => break,
        }
    }
    days.reverse();
    // Every deed on the sheet on any of the days, so a Monday fast gets its
    // column on a Tuesday too. Columns follow today's sheet, then the deeds
    // only earlier days show, newest day first.
    let shared = shared_names(app, texts, i18n.language);
    let mut seen = std::collections::BTreeSet::new();
    let mut deeds: Vec<(DeedId, String)> = Vec::new();
    for &day in days.iter().rev() {
        let sheet = werdy_core::daily_sheet(
            &app.data.deeds,
            &app.data.marks,
            day,
            &app.slot_order,
            calendar.clone(),
        );
        for row in sheet.slots.iter().flat_map(|slot| &slot.rows) {
            if !seen.insert(row.deed_id) {
                continue;
            }
            let Some(name) = shared
                .get(&row.deed_id)
                .cloned()
                .or_else(|| shown_name(app, texts, i18n.language, row.deed_id))
            else {
                continue;
            };
            if !name.is_empty() {
                deeds.push((row.deed_id, name));
            }
        }
    }
    template_csv(
        &app.data,
        &deeds,
        &days,
        &i18n.t("import-date-column"),
        i18n.language == Language::Arabic,
    )
}

/// Today by the clock, not the day the app last saw: a page left open past
/// midnight must not call the new day the future.
fn current_day(app: &AppState) -> WerdyDay {
    // Tests run on their own fixed day, not the machine's clock.
    if cfg!(test) {
        return app.today;
    }
    crate::platform::today_with_settings(&app.data.settings)
        .map_or(app.today, |today| today.max(app.today))
}

/// Hands a text file to the browser as a download.
fn save_file(name: &str, text: &str) {
    let (Ok(name), Ok(text)) = (serde_json::to_string(name), serde_json::to_string(text)) else {
        return;
    };
    // A Home Screen web app on iPhone (`navigator.standalone`, iOS only) may
    // ignore a download link, so there
    // the share sheet offers the file instead (Save to Files, Mail, ...).
    let script = format!(
        "const blob = new Blob([{text}], {{ type: \"text/csv;charset=utf-8\" }});
         const file = new File([blob], {name}, {{ type: \"text/csv\" }});
         const standalone = navigator.standalone === true;
         const download = () => {{
           const link = document.createElement(\"a\");
           link.href = URL.createObjectURL(blob);
           link.download = {name};
           document.body.appendChild(link);
           link.click();
           link.remove();
           setTimeout(() => URL.revokeObjectURL(link.href), 10000);
         }};
         if (standalone && navigator.canShare && navigator.canShare({{ files: [file] }})) {{
           navigator.share({{ files: [file] }}).catch((error) => {{
             if (error && error.name !== \"AbortError\") download();
           }});
         }} else {{
           download();
         }}"
    );
    let _ = document::eval(&script);
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use werdy_core::{Mark, MarkEntry};
    use werdy_store::{MemoryStore, Store};

    use super::*;
    use crate::import::parse_csv;
    use crate::ui::context::Actions;

    #[allow(clippy::unwrap_used)]
    fn app(language: &str) -> AppState {
        let today = WerdyDay::new(2026, 12, 12).unwrap();
        let mut app = AppState::start(&MemoryStore::default(), today, Vec::new());
        app.data.settings.language = language.to_owned();
        app.toggle_set("five_prayers").unwrap();
        app
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_template_in_either_language_reads_back_in_the_other() {
        let texts = Texts::load();
        for (made_in, read_in) in [("ar", "en"), ("en", "ar")] {
            let mut maker = app(made_in);
            let first = maker.data.deeds[0].id;
            let today = maker.today;
            maker
                .data
                .marks
                .insert((first, today), MarkEntry::new(Mark::Done, today));
            let language = if made_in == "ar" {
                Language::Arabic
            } else {
                Language::English
            };
            let i18n = I18n::for_tests(Rc::new(Texts::load()), language);
            let csv = template_for(&maker, &i18n, &texts);
            let table = parse_csv(&csv);
            assert_eq!(table.rows.len(), TEMPLATE_DAYS + 1);
            assert!(table.rows[0].cells.len() > 2, "deed columns");
            // The reader reads names in both languages and adds nothing new.
            let mut reader = app(read_in);
            reader
                .data
                .marks
                .insert((first, today), MarkEntry::new(Mark::Done, today));
            let plan = plan_import(
                &table,
                &reader.data,
                &deed_names(&reader, &texts),
                reader.today,
            )
            .unwrap();
            assert!(
                plan.unknown_columns.is_empty(),
                "{:?}",
                plan.unknown_columns
            );
            assert!(plan.marks.is_empty());
            assert_eq!(plan.kept, 1);
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn two_deeds_with_one_name_get_numbered_columns_that_read_back() {
        let texts = Texts::load();
        let mut app = app("en");
        let i18n = I18n::for_tests(Rc::new(Texts::load()), Language::English);
        // Name a second deed like the first one.
        let (first, second) = (app.data.deeds[0].id, app.data.deeds[1].id);
        let name = shown_name(&app, &texts, Language::English, first).unwrap();
        app.data.names.insert(second, DeedName::Text(name.clone()));
        let csv = template_for(&app, &i18n, &texts);
        assert!(csv.contains(&format!("{name} (#{})", first.0)));
        assert!(csv.contains(&format!("{name} (#{})", second.0)));
        let plan = plan_import(
            &parse_csv(&csv),
            &app.data,
            &deed_names(&app, &texts),
            app.today,
        )
        .unwrap();
        assert!(
            plan.unknown_columns.is_empty(),
            "{:?}",
            plan.unknown_columns
        );
        assert!(plan.repeated_columns.is_empty());
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_name_shared_across_languages_or_with_an_archived_deed_reads_back() {
        let texts = Texts::load();
        // Deeds made on 1 December, looked at on 12 December.
        let mut app = AppState::start(
            &MemoryStore::default(),
            WerdyDay::new(2026, 12, 1).unwrap(),
            Vec::new(),
        );
        app.data.settings.language = "ar".to_owned();
        app.toggle_set("five_prayers").unwrap();
        app.today = WerdyDay::new(2026, 12, 12).unwrap();
        let i18n = I18n::for_tests(Rc::new(Texts::load()), Language::Arabic);
        let (first, second, third) = (
            app.data.deeds[0].id,
            app.data.deeds[1].id,
            app.data.deeds[2].id,
        );
        // The second deed is named like the first one's English name, and the
        // third, archived yesterday, like the first one's Arabic name.
        let english = shown_name(&app, &texts, Language::English, first).unwrap();
        let arabic = shown_name(&app, &texts, Language::Arabic, first).unwrap();
        app.data.names.insert(second, DeedName::Text(english));
        app.data.names.insert(third, DeedName::Text(arabic));
        app.data.deeds[2]
            .archive(WerdyDay::new(2026, 12, 10).unwrap())
            .unwrap();
        let csv = template_for(&app, &i18n, &texts);
        let plan = plan_import(
            &parse_csv(&csv),
            &app.data,
            &deed_names(&app, &texts),
            app.today,
        )
        .unwrap();
        assert!(
            plan.unknown_columns.is_empty(),
            "{:?}",
            plan.unknown_columns
        );
        assert!(
            plan.repeated_columns.is_empty(),
            "{:?}",
            plan.repeated_columns
        );
    }

    /// What a confirm returned, and the two squares as saved afterwards.
    type Outcome = (Result<usize, ImportError>, Option<Mark>, Option<Mark>);

    thread_local! {
        static OUTCOME: std::cell::RefCell<Option<Outcome>> = const { std::cell::RefCell::new(None) };
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_confirm_keeps_a_mark_another_tab_saved_and_saves_the_rest() {
        #[component]
        fn Harness() -> Element {
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            let state = use_signal(|| {
                let mut app = AppState::start(
                    store.peek().as_ref(),
                    WerdyDay::new(2026, 12, 1).unwrap(),
                    Vec::new(),
                );
                app.toggle_set("five_prayers").unwrap();
                app.save_to(store.peek().as_ref());
                app
            });
            use_hook(move || {
                let id = state.peek().data.deeds[0].id;
                let (other, fresh) = (
                    WerdyDay::new(2026, 12, 2).unwrap(),
                    WerdyDay::new(2026, 12, 3).unwrap(),
                );
                // Another tab logs a miss on the 2nd; this tab has not reloaded.
                let mut elsewhere = store.peek().load().unwrap().unwrap();
                elsewhere.set_mark(
                    id,
                    other,
                    Some(MarkEntry::new(Mark::Missed, other)),
                    u64::MAX / 2,
                );
                store.peek().save(&elsewhere).unwrap();
                let actions = Actions::new(state, store);
                let result =
                    actions.import_marks(&[(id, other, Mark::Done), (id, fresh, Mark::Done)]);
                let saved = store.peek().load().unwrap().unwrap();
                let mark = |day| saved.marks.get(&(id, day)).map(|entry| entry.mark);
                OUTCOME.with(|cell| *cell.borrow_mut() = Some((result, mark(other), mark(fresh))));
            });
            rsx! {}
        }
        let mut dom = VirtualDom::new(Harness);
        dom.rebuild_in_place();
        let (result, other, fresh) = OUTCOME.with(|cell| cell.borrow_mut().take()).unwrap();
        assert_eq!(result, Ok(1));
        assert_eq!(other, Some(Mark::Missed), "the other tab's mark stays");
        assert_eq!(fresh, Some(Mark::Done));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn importing_writes_new_marks_once_as_entered_today() {
        let mut app = app("en");
        let id = app.data.deeds[0].id;
        let today = app.today;
        let later = WerdyDay::new(2026, 12, 13).unwrap();
        let marks = [(id, today, Mark::Done), (id, later, Mark::Done)];
        assert_eq!(app.import_marks(&marks), 1, "the future day is refused");
        assert_eq!(app.import_marks(&marks), 0, "a marked square is kept");
        assert_eq!(app.data.marks[&(id, today)].mark, Mark::Done);
        // A deed gone since the preview gets nothing.
        let yesterday = WerdyDay::new(2026, 12, 11).unwrap();
        assert_eq!(
            app.import_marks(&[(DeedId(9_999), yesterday, Mark::Done)]),
            0
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn the_page_offers_the_template_and_the_file_picker_in_both_languages() {
        #[component]
        fn Harness(language: &'static str) -> Element {
            use_context_provider(|| Rc::new(Texts::load()));
            let state = use_signal(|| app(language));
            use_context_provider(|| state);
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            use_context_provider(|| Actions::new(state, store));
            rsx! { ImportSection {} }
        }
        for (language, expected) in [("en", "Download the template"), ("ar", "نزّل القالب")]
        {
            let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { language });
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "");
            assert!(html.contains(expected), "{language}: {html}");
            assert!(html.contains("type=\"file\""));
            assert!(html.contains(".xlsx"));
            assert!(!html.contains(">import-"), "a missing text in {language}");
        }
    }

    #[test]
    fn every_error_and_problem_has_text_in_both_languages() {
        let texts = Texts::load();
        let keys = [
            ImportError::TooLarge,
            ImportError::TooComplex,
            ImportError::Unreadable,
            ImportError::NoData,
            ImportError::NoKnownDeeds,
            ImportError::NotSaved,
            ImportError::ReadOnly,
        ]
        .iter()
        .map(error_key)
        .chain([
            "import-problem-date",
            "import-problem-mark",
            "import-problem-future",
            "import-problem-repeated",
            "import-preview-title",
            "import-will-add",
            "import-kept",
            "import-not-on-sheet",
            "import-unknown-columns",
            "import-problems",
            "import-confirm",
            "import-cancel",
            "import-done",
            "import-reading",
            "import-date-column",
            "import-repeated-columns",
            "import-list-separator",
            "import-changed-since",
            "import-left-open",
            "import-done-later",
        ]);
        for key in keys {
            for language in [Language::Arabic, Language::English] {
                assert_ne!(texts.get(language, key, &[]), key, "{key} in {language:?}");
            }
        }
    }
}

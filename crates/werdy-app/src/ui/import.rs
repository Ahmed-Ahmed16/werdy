//! The Import page of Settings (#171, #499): paste a reply, read the
//! preview, and confirm. Every number shown comes from core's reader.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{ImportPreview, ImportRefused};

use super::context::{use_actions, use_i18n};
use crate::state::{AppState, ImportChoices, ImportSource, NameChoice};
use werdy_core::{BadReason, DeedId, IMPORT_MAX_BYTES, Mark, WerdyDay};
use werdy_store::DeedName;

/// What the page shows under the paste box.
#[derive(Clone, Debug, PartialEq)]
enum ImportStep {
    Paste,
    /// The preview as read, and as it stands with the owner's picks.
    Preview {
        base: Box<ImportPreview>,
        current: Box<ImportPreview>,
    },
    Refused(ImportRefused),
    Done {
        marks: usize,
        days: usize,
    },
}

/// How many lines the preview leaves out for now: names werdy does not know
/// and the owner has not picked for, and lines it could not read and the
/// owner has not skipped.
fn left_out(preview: &ImportPreview, choices: &ImportChoices) -> usize {
    preview
        .unknown_names
        .iter()
        .filter(|(name, _)| !choices.names.contains_key(*name))
        .map(|(_, lines)| lines)
        .sum::<usize>()
        + preview
            .bad
            .iter()
            .filter(|bad| !choices.skipped_lines.contains(&bad.line))
            .count()
}

/// Reads the text again with the owner's picks, after a fix or a new file.
/// Picks for names, conflicts and lines that are gone are forgotten.
fn read_all(state: &AppState, text: &str, choices: &mut ImportChoices) -> ImportStep {
    match state.import_reread(text, choices) {
        Some(Ok((base, current))) => ImportStep::Preview {
            base: Box::new(base),
            current: Box::new(current),
        },
        Some(Err(refused)) => ImportStep::Refused(refused),
        None => ImportStep::Paste,
    }
}

/// Puts `fixed` in place of line `number` (from 1) of `text`.
fn replace_line(text: &str, number: usize, fixed: &str) -> String {
    let fixed = fixed.replace(['\n', '\r'], " ");
    text.lines()
        .enumerate()
        .map(|(index, line)| {
            if index + 1 == number {
                fixed.as_str()
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text key that says why a line could not be read.
fn reason_key(reason: BadReason, decimals: bool) -> &'static str {
    match reason {
        BadReason::UnknownValue if decimals => "import-bad-unknown-value-decimal",
        BadReason::NotThreeFields => "import-bad-not-three-fields",
        BadReason::NoDate => "import-bad-no-date",
        BadReason::OutsideWindow => "import-bad-outside-window",
        BadReason::NoDeed => "import-bad-no-deed",
        BadReason::UnknownValue => "import-bad-unknown-value",
        BadReason::Twice => "import-bad-twice",
        BadReason::PartialOnCount => "import-bad-partial-on-count",
        BadReason::NotDue => "import-bad-not-due",
        BadReason::WeekTaken => "import-bad-week-taken",
        BadReason::SameName => "import-bad-same-name",
        BadReason::NotWhole => "import-bad-not-whole",
    }
}

/// Whether a file's name ends in .txt or .md.
fn is_text_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".txt") || lower.ends_with(".md")
}

/// One line werdy could not read, with its reason, a box to fix it and a
/// Skip pick (#503).
#[component]
fn BadLineRow(
    line: usize,
    text: String,
    reason: BadReason,
    skipped: bool,
    // Whether this import reads amounts such as 20.5.
    #[props(default)] decimals: bool,
    on_fix: EventHandler<String>,
    on_skip: EventHandler<bool>,
) -> Element {
    let i18n = use_i18n();
    let mut draft = use_signal(|| text.clone());
    let changed = draft.read().trim() != text.trim();
    let line_label = i18n.t_with(
        "import-bad-line",
        &[("line", FluentValue::from(i18n.num(line)))],
    );
    rsx! {
        div { class: "import-row",
            p { class: "import-row-title",
                span { "{line_label}" }
                span { class: "import-row-meta", {i18n.t(reason_key(reason, decimals))} }
            }
            input { class: "import-line-input", r#type: "text", dir: "auto",
                spellcheck: "false", autocomplete: "off",
                aria_label: "{line_label}",
                value: "{draft}",
                oninput: move |event| draft.set(event.value()),
            }
            div { class: "import-choices", role: "group",
                button { class: "choice-chip", r#type: "button", disabled: !changed,
                    onclick: move |_| on_fix.call(draft.read().clone()),
                    {i18n.t("import-bad-fix")}
                }
                button { class: "choice-chip", r#type: "button", aria_pressed: "{skipped}",
                    onclick: move |_| on_skip.call(!skipped),
                    {i18n.t("import-bad-skip")}
                }
            }
        }
    }
}

/// Lines of names the owner chose to drop.
fn dropped(base: &ImportPreview, choices: &ImportChoices) -> usize {
    base.unknown_names
        .iter()
        .filter(|(name, _)| choices.names.get(*name) == Some(&NameChoice::Drop))
        .map(|(_, lines)| lines)
        .sum()
}

/// What a finished import wrote. Import works once, so when this one wrote
/// marks (`closed`), the page says it is now closed. The result stays on screen.
#[component]
fn ImportResult(marks: usize, days: usize, closed: bool) -> Element {
    let i18n = use_i18n();
    let args: Vec<(&str, FluentValue<'_>)> = vec![
        ("marks", FluentValue::from(marks)),
        ("days", FluentValue::from(days)),
    ];
    rsx! {
        p { class: "import-message", role: "status", {i18n.t_with("import-done", &args)} }
        if closed {
            p { class: "settings-help import-closed", {i18n.t("import-done-closed")} }
        }
    }
}

/// The import page. `on_done` hears of each import that wrote marks, so the
/// setup step can swap Skip for Open today's sheet (#504).
#[component]
pub fn ImportSettings(on_done: Option<EventHandler<()>>) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let mut text = use_signal(String::new);
    let mut step = use_signal(|| ImportStep::Paste);
    let mut source = use_signal(ImportSource::default);
    let mut copied = use_signal(|| None::<bool>);
    let mut choices = use_signal(ImportChoices::default);
    let mut upload_error = use_signal(|| None::<&'static str>);
    // A pick or a confirm that could not be used, shown until the next one works.
    let mut failed = use_signal(|| None::<&'static str>);
    let open = state.read().import_window().is_some();
    let imported = state.read().data.history_imported;
    let prompt = state.read().import_prompt(i18n.language, source());
    let count = |key: &str, args: &[(&str, usize)]| {
        let args: Vec<(&str, FluentValue<'_>)> = args
            .iter()
            .map(|(name, value)| (*name, FluentValue::from(*value)))
            .collect();
        i18n.t_with(key, &args)
    };

    rsx! {
        section { class: "settings-card import-card",
            if let ImportStep::Done { marks, days } = step() {
                ImportResult { marks, days, closed: imported }
            } else if !open {
                if imported {
                    p { class: "settings-help import-closed", {i18n.t("import-closed")} }
                } else {
                    p { class: "settings-help import-unavailable", {i18n.t("import-unavailable")} }
                }
            } else {
                h2 { class: "card-title import-step", {i18n.t("import-step-prompt")} }
                fieldset { class: "import-sources",
                    legend { class: "import-label", {i18n.t("import-source-title")} }
                    for choice in ImportSource::ALL {
                        label { class: if source() == choice { "import-source selected" } else { "import-source" },
                            input { r#type: "radio", name: "import-source",
                                checked: source() == choice,
                                onchange: move |_| {
                                    source.set(choice);
                                    copied.set(None);
                                }
                            }
                            span { class: "import-source-text",
                                strong { {i18n.t(&format!("import-source-{}", choice.key()))} }
                                small { {i18n.t(&format!("import-source-{}-hint", choice.key()))} }
                            }
                        }
                    }
                }
                if let Some(prompt) = prompt.clone() {
                    p { class: "import-label", {i18n.t("import-prompt-title")} }
                    textarea { class: "note-text import-text import-prompt", rows: "8",
                        readonly: true, aria_label: i18n.t("import-prompt-label"),
                        dir: if i18n.language == crate::i18n::Language::Arabic { "rtl" } else { "ltr" },
                        value: "{prompt}"
                    }
                    p { class: "settings-help", {i18n.t("import-prompt-how")} }
                    div { class: "import-actions",
                        button { class: "primary-button",
                            onclick: move |_| {
                                let prompt = prompt.clone();
                                spawn(async move {
                                    copied.set(Some(super::sharing::copy_code(prompt).await));
                                });
                            },
                            {i18n.t("import-copy")}
                        }
                        match copied() {
                            Some(true) => rsx! { span { class: "import-message", role: "status", {i18n.t("import-copied")} } },
                            Some(false) => rsx! { span { class: "import-message import-error", role: "alert", {i18n.t("import-copy-failed")} } },
                            None => rsx! {},
                        }
                    }
                } else {
                    p { class: "settings-help", {i18n.t("import-nothing-to-fill")} }
                }
                h2 { class: "card-title import-step", {i18n.t("import-step-paste")} }
                p { class: "settings-help", {i18n.t("import-help")} }
                label { class: "import-label", r#for: "import-text", {i18n.t("import-paste-label")} }
                textarea { id: "import-text", class: "note-text import-text", rows: "8",
                    dir: "ltr", spellcheck: "false", autocomplete: "off",
                    value: "{text}",
                    oninput: move |event| {
                        text.set(event.value());
                        choices.set(ImportChoices::default());
                        upload_error.set(None);
                        failed.set(None);
                        step.set(ImportStep::Paste);
                    }
                }
                div { class: "import-actions",
                    button { class: "secondary-button", disabled: text.read().trim().is_empty(),
                        onclick: move |_| {
                            choices.set(ImportChoices::default());
                            failed.set(None);
                            let read = state.read().import_preview(&text.read());
                            step.set(match read {
                                Some(Ok(preview)) => ImportStep::Preview {
                                    base: Box::new(preview.clone()),
                                    current: Box::new(preview),
                                },
                                Some(Err(refused)) => ImportStep::Refused(refused),
                                None => ImportStep::Paste,
                            });
                        },
                        {i18n.t("import-read")}
                    }
                    label { class: "secondary-button import-upload",
                        input { r#type: "file", class: "sr-only",
                            accept: ".txt,.md,text/plain,text/markdown",
                            onchange: move |event| async move {
                                let Some(file) = event.files().into_iter().next() else { return };
                                if !is_text_file(&file.name()) {
                                    upload_error.set(Some("import-upload-type"));
                                    return;
                                }
                                if file.size() > IMPORT_MAX_BYTES as u64 {
                                    upload_error.set(Some("import-too-large"));
                                    return;
                                }
                                match file.read_string().await {
                                    Ok(content) => {
                                        upload_error.set(None);
                                        failed.set(None);
                                        let mut picks = ImportChoices::default();
                                        let next = read_all(&state.read(), &content, &mut picks);
                                        text.set(content);
                                        choices.set(picks);
                                        step.set(next);
                                    }
                                    Err(_) => upload_error.set(Some("import-upload-failed")),
                                }
                            },
                        }
                        {i18n.t("import-upload")}
                    }
                }
                if let Some(key) = upload_error() {
                    p { class: "import-message import-error", role: "alert", {i18n.t(key)} }
                }
                match step.read().clone() {
                    ImportStep::Paste => rsx! {},
                    ImportStep::Refused(refused) => rsx! {
                        p { class: "import-message import-error", role: "alert",
                            {i18n.t(match refused {
                                ImportRefused::TooLarge => "import-too-large",
                                ImportRefused::TooManyLines => "import-too-many-lines",
                            })}
                        }
                    },
                    // Shown above, in place of the form.
                    ImportStep::Done { .. } => rsx! {},
                    ImportStep::Preview { current, .. } if !current.found_block => rsx! {
                        p { class: "import-message import-error", role: "alert", {i18n.t("import-no-block")} }
                    },
                    ImportStep::Preview { base, current } => {
                        let marks = choices.read().marks_to_write(&current);
                        let days = choices.read().days_to_write(&current);
                        let conflicts = current.conflicts.clone();
                        let picked = choices.read().clone();
                        let skipped = left_out(&current, &picked);
                        let dropped_lines = dropped(&base, &picked);
                        let blanks = current.blanks;
                        let names: Vec<(String, usize)> = base
                            .unknown_names
                            .iter()
                            .map(|(name, lines)| (name.clone(), *lines))
                            .collect();
                        let mut pick = move |name: String, choice: NameChoice| {
                            let mut next = choices.read().clone();
                            // One deed takes one new name: a rename pick on
                            // another name for the same deed becomes a link.
                            if let NameChoice::SameAs { deed, rename: true } = choice {
                                for other in next.names.values_mut() {
                                    if *other == choice {
                                        *other = NameChoice::SameAs { deed, rename: false };
                                    }
                                }
                            }
                            next.names.insert(name, choice);
                            let read = state.read().import_preview_with(&text.read(), &next);
                            let now = step.read().clone();
                            if let (Some(Ok(current)), ImportStep::Preview { base, .. }) = (read, now) {
                                failed.set(None);
                                next.keep_marks(&current);
                                choices.set(next);
                                step.set(ImportStep::Preview {
                                    base,
                                    current: Box::new(current),
                                });
                            } else {
                                failed.set(Some("import-choice-failed"));
                            }
                        };
                        rsx! {
                            div { class: "import-preview", role: "status",
                                h2 { class: "card-title", {i18n.t("import-preview-title")} }
                                if marks == 0 {
                                    p { {i18n.t("import-nothing")} }
                                } else {
                                    p { class: "import-count", {count("import-preview", &[("marks", marks), ("days", days)])} }
                                }
                                if blanks > 0 {
                                    p { class: "settings-help", {count("import-blanks", &[("count", blanks)])} }
                                }
                                if skipped > 0 {
                                    p { class: "settings-help", {count("import-left-out", &[("count", skipped)])} }
                                }
                                if !picked.skipped_lines.is_empty() {
                                    p { class: "settings-help", {count("import-bad-skipped", &[("count", picked.skipped_lines.len())])} }
                                }
                                if dropped_lines > 0 {
                                    p { class: "settings-help", {count("import-name-dropped", &[("count", dropped_lines)])} }
                                }
                            }
                            if !names.is_empty() {
                                div { class: "import-group",
                                    h3 { class: "import-group-title", {count("import-names-title", &[("count", names.len())])} }
                                    p { class: "settings-help", {i18n.t("import-names-help")} }
                                    for (name, lines) in names {
                                        {
                                            // A deed with no name to show cannot be offered as the same deed.
                                            let similar = base
                                                .similar
                                                .get(&name)
                                                .copied()
                                                .filter(|deed| !deed_label(&state.read(), &i18n, *deed).is_empty());
                                            let goal = base.unknown_numbers.get(&name).copied().filter(|most| *most > 1);
                                            // A name whose lines hold a fraction can only count in pages.
                                            let fraction = base.fraction_goal(&name);
                                            let counted = |whole: Option<u32>| {
                                                fraction.map_or(NameChoice::NewDeed { goal: whole }, |goal| NameChoice::NewPagesDeed { goal })
                                            };
                                            let current_pick = picked.names.get(&name).copied();
                                            let looks_like = similar.map(|deed| deed_label(&state.read(), &i18n, deed));
                                            let deed_name = looks_like.clone();
                                            let options: Vec<(&'static str, NameChoice)> = match similar {
                                                Some(deed) => {
                                                    // A deed a cohort locks keeps its name.
                                                    let rename = (!super::cohort::is_locked(deed))
                                                        .then_some(("import-name-rename", NameChoice::SameAs { deed, rename: true }));
                                                    [("import-name-keep", NameChoice::SameAs { deed, rename: false })]
                                                        .into_iter()
                                                        .chain(rename)
                                                        .chain([
                                                            ("import-name-new", counted(goal)),
                                                            ("import-name-drop", NameChoice::Drop),
                                                        ])
                                                        .collect()
                                                }
                                                None => vec![
                                                    ("import-name-yes-no", NameChoice::NewDeed { goal: None }),
                                                    ("import-name-count", counted(Some(goal.unwrap_or(1)))),
                                                    ("import-name-drop", NameChoice::Drop),
                                                ],
                                            };
                                            rsx! {
                                                div { key: "{name}", class: "import-row",
                                                    p { class: "import-row-title",
                                                        bdi { "{name}" }
                                                        span { class: "import-row-meta", {count("import-name-lines", &[("count", lines)])} }
                                                    }
                                                    if let Some(deed) = looks_like {
                                                        p { class: "settings-help",
                                                            {i18n.t_with("import-name-looks-like", &[("deed", FluentValue::from(deed))])}
                                                        }
                                                    }
                                                    div { class: "import-choices", role: "group",
                                                        for (key, choice) in options {
                                                            {
                                                                let name = name.clone();
                                                                let on = current_pick == Some(choice);
                                                                rsx! {
                                                                    button { key: "{key}",
                                                                        class: "choice-chip",
                                                                        r#type: "button",
                                                                        aria_pressed: "{on}",
                                                                        onclick: move |_| pick(name.clone(), choice),
                                                                        {choice_label(&i18n, key, &name, deed_name.as_deref())}
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            if !current.bad.is_empty() {
                                div { class: "import-group",
                                    h3 { class: "import-group-title", {count("import-bad-title", &[("count", current.bad.len())])} }
                                    p { class: "settings-help", {i18n.t("import-bad-help")} }
                                    for bad in current.bad.clone() {
                                        BadLineRow { key: "{bad.line}-{bad.text}",
                                            line: bad.line,
                                            text: bad.text.clone(),
                                            reason: bad.reason,
                                            skipped: picked.skipped_lines.contains(&bad.line),
                                            decimals: state.read().writes_decimals(),
                                            on_fix: move |fixed: String| {
                                                let next_text = replace_line(&text.read(), bad.line, &fixed);
                                                let mut picks = choices.read().clone();
                                                picks.skipped_lines.remove(&bad.line);
                                                let next = read_all(&state.read(), &next_text, &mut picks);
                                                text.set(next_text);
                                                choices.set(picks);
                                                failed.set(None);
                                                step.set(next);
                                            },
                                            on_skip: move |skip: bool| {
                                                if skip {
                                                    choices.write().skipped_lines.insert(bad.line);
                                                } else {
                                                    choices.write().skipped_lines.remove(&bad.line);
                                                }
                                            },
                                        }
                                    }
                                }
                            }
                            if !conflicts.is_empty() {
                                div { class: "import-group",
                                    h3 { class: "import-group-title", {count("import-conflicts-title", &[("count", conflicts.len())])} }
                                    p { class: "settings-help", {i18n.t("import-conflicts-help")} }
                                    if conflicts.len() > 1 {
                                        {
                                            let all: Vec<(DeedId, WerdyDay)> = conflicts.iter().map(|conflict| (conflict.deed, conflict.day)).collect();
                                            let every = all.clone();
                                            rsx! {
                                                div { class: "import-choices",
                                                    button { class: "secondary-button", r#type: "button",
                                                        onclick: move |_| choices.write().use_import.clear(),
                                                        {i18n.t("import-conflict-keep-all")}
                                                    }
                                                    button { class: "secondary-button", r#type: "button",
                                                        onclick: move |_| choices.write().use_import.extend(every.iter().copied()),
                                                        {i18n.t("import-conflict-use-all")}
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    for conflict in conflicts {
                                        {
                                            let key = (conflict.deed, conflict.day);
                                            let use_import = picked.use_import.contains(&key);
                                            let title = format!("{} · {}", deed_label(&state.read(), &i18n, conflict.deed), day_label(&i18n, conflict.day));
                                            let marks_line = i18n.t_with("import-conflict-marks", &[
                                                ("mine", FluentValue::from(mark_label(&i18n, conflict.mine))),
                                                ("imported", FluentValue::from(mark_label(&i18n, conflict.imported))),
                                            ]);
                                            rsx! {
                                                div { key: "{conflict.deed.0}-{conflict.day.days_since_unix_epoch()}", class: "import-row",
                                                    p { class: "import-row-title", bdi { "{title}" } }
                                                    p { class: "settings-help", "{marks_line}" }
                                                    div { class: "import-choices", role: "group",
                                                        button { class: "choice-chip", r#type: "button", aria_pressed: "{!use_import}",
                                                            onclick: move |_| { choices.write().use_import.remove(&key); },
                                                            {i18n.t("import-conflict-keep")}
                                                        }
                                                        button { class: "choice-chip", r#type: "button", aria_pressed: "{use_import}",
                                                            onclick: move |_| { choices.write().use_import.insert(key); },
                                                            {i18n.t("import-conflict-use")}
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            if let Some(key) = failed() {
                                p { class: "import-message import-error", role: "alert", {i18n.t(key)} }
                            }
                            if marks > 0 {
                                button { class: "primary-button import-confirm",
                                    onclick: move |_| {
                                        let mut done = None;
                                        let pasted = text.read().clone();
                                        actions.change_with_store(|state, store| done = state.apply_import_from(store, &pasted, &picked).ok());
                                        let Some(written) = done else {
                                            // Show what the paste holds now, since the
                                            // marks may have changed since the preview.
                                            let mut picks = choices.read().clone();
                                            let next = read_all(&state.read(), &pasted, &mut picks);
                                            choices.set(picks);
                                            step.set(next);
                                            failed.set(Some("import-confirm-failed"));
                                            return;
                                        };
                                        failed.set(None);
                                        text.set(String::new());
                                        choices.set(ImportChoices::default());
                                        step.set(ImportStep::Done { marks: written.marks, days: written.days });
                                        if let Some(on_done) = on_done {
                                            on_done.call(());
                                        }
                                    },
                                    {count("import-confirm", &[("marks", marks)])}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The text of a name choice. The two "same deed" choices name the deed
/// they keep or the name they switch to, so the person sees what each does.
fn choice_label(i18n: &super::context::I18n, key: &str, name: &str, deed: Option<&str>) -> String {
    i18n.t_with(
        key,
        &[
            ("name", FluentValue::from(name)),
            ("deed", FluentValue::from(deed.unwrap_or_default())),
        ],
    )
}

/// A mark as the sheet names it, or a count as its number.
fn mark_label(i18n: &super::context::I18n, mark: Mark) -> String {
    match mark {
        Mark::Done => i18n.t("mark-done"),
        Mark::Partial(_) => i18n.t("mark-partial"),
        Mark::Missed => i18n.t("mark-missed"),
        Mark::Count(count) => i18n.amount(count),
    }
}

/// A day as "3 December".
fn day_label(i18n: &super::context::I18n, day: WerdyDay) -> String {
    let (_, month, number) = day.date_parts();
    i18n.t_with(
        "reports-history-day",
        &[
            ("day", FluentValue::from(i18n.num(number))),
            (
                "month",
                FluentValue::from(i18n.t(&format!("month-{month}"))),
            ),
        ],
    )
}

/// A deed's name in the app's language.
fn deed_label(state: &AppState, i18n: &super::context::I18n, deed: DeedId) -> String {
    match state.deed_name(deed) {
        Some(DeedName::Key(key)) => i18n.t(key),
        Some(DeedName::Text(text)) => text.clone(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{ImportChoices, NameChoice, dropped, is_text_file, left_out, replace_line};
    use werdy_core::{BadLine, BadReason, ImportPreview};

    /// Renders the import page for an English account set up as `setup` says.
    #[allow(clippy::unwrap_used)]
    fn rendered(setup: fn(&mut crate::state::AppState)) -> String {
        use std::rc::Rc;

        use dioxus::prelude::*;
        use werdy_core::WerdyDay;
        use werdy_store::{MemoryStore, Store};

        use crate::state::AppState;
        use crate::ui::context::Actions;

        #[derive(Clone, Props)]
        struct HarnessProps {
            setup: fn(&mut AppState),
        }

        // Each test renders once, so props never change.
        impl PartialEq for HarnessProps {
            fn eq(&self, _: &Self) -> bool {
                true
            }
        }

        #[allow(non_snake_case)]
        fn Harness(props: HarnessProps) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let state = use_signal(|| {
                let today = WerdyDay::new(2026, 12, 16).unwrap();
                let mut app = AppState::start(&MemoryStore::default(), today, Vec::new());
                app.data.settings.language = "en".to_owned();
                (props.setup)(&mut app);
                app
            });
            use_context_provider(|| state);
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            use_context_provider(|| Actions::new(state, store));
            rsx! { super::ImportSettings {} }
        }
        let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { setup });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
    }

    /// Renders the result an import of 3 marks on 2 days shows, for an
    /// account set up as `setup` says.
    #[allow(clippy::unwrap_used)]
    fn rendered_after_import(setup: fn(&mut crate::state::AppState)) -> String {
        use std::rc::Rc;

        use dioxus::prelude::*;
        use werdy_core::WerdyDay;
        use werdy_store::MemoryStore;

        use crate::state::AppState;

        #[derive(Clone, Props)]
        struct HarnessProps {
            setup: fn(&mut AppState),
        }

        // Each test renders once, so props never change.
        impl PartialEq for HarnessProps {
            fn eq(&self, _: &Self) -> bool {
                true
            }
        }

        #[allow(non_snake_case)]
        fn Harness(props: HarnessProps) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let state = use_signal(|| {
                let today = WerdyDay::new(2026, 12, 16).unwrap();
                let mut app = AppState::start(&MemoryStore::default(), today, Vec::new());
                app.data.settings.language = "en".to_owned();
                (props.setup)(&mut app);
                app
            });
            use_context_provider(|| state);
            let closed = state.read().data.history_imported;
            rsx! { super::ImportResult { marks: 3, days: 2, closed } }
        }
        let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { setup });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
    }

    #[allow(clippy::unwrap_used)]
    fn set_up(app: &mut crate::state::AppState) {
        app.toggle_set("five_prayers").unwrap();
        app.data.first_run_complete = true;
    }

    #[test]
    fn a_set_up_account_sees_the_import_form() {
        let html = rendered(set_up);
        assert!(html.contains("import-sources"), "{html}");
        assert!(!html.contains("import-closed"), "{html}");
        assert!(!html.contains("import-unavailable"), "{html}");
    }

    #[test]
    fn an_account_that_imported_reads_that_import_works_once() {
        let html = rendered(|app| {
            set_up(app);
            app.data.history_imported = true;
        });
        assert!(html.contains("import-closed"), "{html}");
        assert!(
            html.contains("You already imported your past history."),
            "{html}"
        );
        assert!(!html.contains("import-sources"), "{html}");
    }

    #[test]
    fn an_account_still_in_setup_reads_that_import_is_not_available() {
        let html = rendered(|app| {
            app.data.first_run_complete = false;
            assert!(app.import_window().is_none());
        });
        assert!(html.contains("import-unavailable"), "{html}");
        assert!(!html.contains("import-closed"), "{html}");
        assert!(!html.contains("import-sources"), "{html}");
    }

    #[test]
    fn a_finished_import_shows_its_result_and_that_import_is_now_closed() {
        let html = rendered_after_import(|app| {
            set_up(app);
            app.data.history_imported = true;
        });
        assert!(html.contains("Added 3 marks on 2 days."), "{html}");
        assert!(html.contains("so it is now closed"), "{html}");
        assert!(!html.contains("You already imported"), "{html}");
        assert!(!html.contains("import-sources"), "{html}");
    }

    #[test]
    fn an_import_that_wrote_nothing_does_not_say_import_is_closed() {
        let html = rendered_after_import(set_up);
        assert!(html.contains("import-message"), "{html}");
        assert!(!html.contains("import-closed"), "{html}");
    }

    #[test]
    fn left_out_counts_unpicked_names_and_bad_lines() -> Result<(), werdy_core::Error> {
        let mut preview = ImportPreview::default();
        preview.unknown_names.insert("Tahajjud".into(), 3);
        preview.bad.push(BadLine {
            line: 2,
            text: "x".into(),
            reason: BadReason::NoDate,
        });
        preview.conflicts.push(werdy_core::ImportConflict {
            deed: werdy_core::DeedId(1),
            day: werdy_core::WerdyDay::from_unix_days(20_000)?,
            mine: werdy_core::Mark::Missed,
            imported: werdy_core::Mark::Done,
        });
        // A conflict is a pick of its own, never left out.
        assert_eq!(left_out(&preview, &ImportChoices::default()), 4);

        // A name with a pick is no longer left out; a dropped one is
        // counted on its own.
        let mut choices = ImportChoices::default();
        choices.names.insert("Tahajjud".into(), NameChoice::Drop);
        assert_eq!(left_out(&preview, &choices), 1);
        assert_eq!(dropped(&preview, &choices), 3);
        Ok(())
    }

    #[test]
    fn a_skipped_bad_line_is_not_left_out() {
        let mut preview = ImportPreview::default();
        preview.bad.push(BadLine {
            line: 4,
            text: "x".into(),
            reason: BadReason::NoDate,
        });
        let mut choices = ImportChoices::default();
        assert_eq!(left_out(&preview, &choices), 1);
        choices.skipped_lines.insert(4);
        assert_eq!(left_out(&preview, &choices), 0);
    }

    #[test]
    fn a_fix_replaces_only_its_line_and_stays_one_line() {
        let text = "WERDY IMPORT 1\n2026-13-01 | Witr | done\n2026-12-02 | Witr | done\nEND";
        assert_eq!(
            replace_line(text, 2, "2026-12-01 | Witr |\ndone"),
            "WERDY IMPORT 1\n2026-12-01 | Witr | done\n2026-12-02 | Witr | done\nEND"
        );
    }

    #[test]
    fn same_deed_choices_name_the_deed_they_keep_and_the_name_they_switch_to() {
        use crate::i18n::{Language, Texts};
        use std::rc::Rc;
        let texts = Rc::new(Texts::load());
        let i18n = super::super::context::I18n::for_tests(texts.clone(), Language::English);
        let keep = super::choice_label(&i18n, "import-name-keep", "Duha", Some("Duha prayer"));
        let rename = super::choice_label(&i18n, "import-name-rename", "Duha", Some("Duha prayer"));
        assert_eq!(
            keep,
            "Same deed, keep the name “\u{2068}Duha prayer\u{2069}”"
        );
        assert_eq!(rename, "Same deed, rename it to “\u{2068}Duha\u{2069}”");

        // The Arabic wording stays as it is, and the extra names do not break it.
        let arabic = super::super::context::I18n::for_tests(texts, Language::Arabic);
        assert_eq!(
            super::choice_label(&arabic, "import-name-keep", "Duha", Some("x")),
            "العمل نفسه، أبقِ اسمي"
        );
    }

    #[test]
    fn only_text_files_upload() {
        assert!(is_text_file("record.TXT"));
        assert!(is_text_file("reply.md"));
        assert!(!is_text_file("record.xlsx"));
        assert!(!is_text_file("photo.txt.png"));
    }
}

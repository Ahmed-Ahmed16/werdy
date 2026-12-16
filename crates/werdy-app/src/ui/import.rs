//! The Import page of Settings (#171, #499): paste a reply, read the
//! preview, and confirm. Every number shown comes from core's reader.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{ImportPreview, ImportRefused};

use super::context::{use_actions, use_i18n};
use crate::state::{AppState, ImportSource};

/// What the page shows under the paste box.
#[derive(Clone, Debug, PartialEq)]
enum ImportStep {
    Paste,
    Preview(ImportPreview),
    Refused(ImportRefused),
    Done { marks: usize, days: usize },
}

/// How many lines the preview leaves out for now: names werdy does not know,
/// marks that differ from the owner's, and lines it could not read.
fn left_out(preview: &ImportPreview) -> usize {
    preview.unknown_names.values().sum::<usize>() + preview.conflicts.len() + preview.bad.len()
}

#[component]
pub fn ImportSettings() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let mut text = use_signal(String::new);
    let mut step = use_signal(|| ImportStep::Paste);
    let mut source = use_signal(ImportSource::default);
    let mut copied = use_signal(|| None::<bool>);
    let open = state.read().import_window().is_some();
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
            if !open {
                p { class: "settings-help", {i18n.t("import-closed")} }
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
                        step.set(ImportStep::Paste);
                    }
                }
                div { class: "import-actions",
                    button { class: "secondary-button", disabled: text.read().trim().is_empty(),
                        onclick: move |_| {
                            let read = state.read().import_preview(&text.read());
                            step.set(match read {
                                Some(Ok(preview)) => ImportStep::Preview(preview),
                                Some(Err(refused)) => ImportStep::Refused(refused),
                                None => ImportStep::Paste,
                            });
                        },
                        {i18n.t("import-read")}
                    }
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
                    ImportStep::Done { marks, days } => rsx! {
                        p { class: "import-message", role: "status",
                            {count("import-done", &[("marks", marks), ("days", days)])}
                        }
                    },
                    ImportStep::Preview(preview) if !preview.found_block => rsx! {
                        p { class: "import-message import-error", role: "alert", {i18n.t("import-no-block")} }
                    },
                    ImportStep::Preview(preview) => {
                        let marks = preview.fills.len();
                        let days = preview.days.len();
                        let skipped = left_out(&preview);
                        let blanks = preview.blanks;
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
                                if marks > 0 {
                                    button { class: "primary-button",
                                        onclick: move |_| {
                                            // Nothing is written when the change does not run
                                            // (the date could not be read) or import has
                                            // closed, so the paste and preview stay.
                                            let mut written = None;
                                            actions.change(|state| written = state.apply_import(&preview));
                                            if let Some(written) = written {
                                                text.set(String::new());
                                                step.set(ImportStep::Done { marks: written.marks, days: written.days });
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
}

#[cfg(test)]
mod tests {
    use super::left_out;
    use werdy_core::{BadLine, BadReason, ImportPreview};

    #[test]
    fn left_out_counts_unknown_lines_conflicts_and_bad_lines() {
        let mut preview = ImportPreview::default();
        preview.unknown_names.insert("Tahajjud".into(), 3);
        preview.bad.push(BadLine {
            line: 2,
            text: "x".into(),
            reason: BadReason::NoDate,
        });
        assert_eq!(left_out(&preview), 4);
    }
}

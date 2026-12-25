//! The Quran page (issue #530): progress through the pages of the mushaf, and
//! what was memorised before werdy.

mod before;
mod dialog;
mod grid;
mod history;
mod log;
mod plan;
#[cfg(test)]
mod tests;

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{
    Amount, DeedId, Direction, HalfAyahs, Held, QuranCell, QuranLogId, QuranLogKind, freshness,
};
use werdy_data::quran::{Card, LogUnit, Quran};

use self::before::BeforeQuestion;
use self::grid::{Grid, GridCell};
use self::history::{BehindOffers, DeleteDialog, History};
use self::log::{
    ConfirmDialog, Confirmed, MemoriseCard, PickDialog, ReviseCard, Saved, Tapped, tapped_log,
};
use self::plan::PlanDialog;
use super::context::{Actions, I18n, use_actions, use_i18n};
use super::icons::{ChevronBack, ChevronForward};
use super::sharing::read_only;
use super::today_quran::{TodayQuran, current_today_quran, set_today_quran};
use crate::i18n::{Language, amount_value};
use crate::state::{AppState, NewLog, Screen, SettingsPage};
use crate::{platform, quran};

/// The button that opens the question again.
const BEFORE_OPEN: &str = "quran-before-open";

/// The button that logs the open juz.
const LOG_JUZ: &str = "quran-log-juz";

/// The line that says what a tap on a page does.
const TAP_PAGE: &str = "quran-tap-page";

/// The control a tap came from, which gets the focus back.
fn tapped_control(tapped: Tapped) -> String {
    match tapped.unit {
        LogUnit::Page => format!("quran-page-{}", tapped.number),
        _ => LOG_JUZ.to_owned(),
    }
}

/// The dialog open over the page, besides the first question.
#[derive(Clone, PartialEq)]
enum Open {
    /// `first` is the plan as the page asks for it by itself, which can be
    /// skipped.
    Plan {
        first: bool,
    },
    Pick,
    /// The log and the button that asked to confirm it.
    Confirm(NewLog, &'static str),
    /// The same for a tap in the grid.
    Tap(NewLog, Tapped),
    Delete(QuranLogId),
}

/// The control that opened the page, which gets the focus again on the way
/// back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuranUi {
    opener: Option<String>,
}

impl QuranUi {
    /// Nothing gets the focus back: the page was left some other way.
    pub fn forget(&mut self) {
        self.opener = None;
    }
}

fn link_id(deed: DeedId) -> String {
    format!("quran-open-{}", deed.0)
}

/// A folded section hides the name that opened the page, so opening the
/// section later must not move the focus to it.
pub fn forget_hidden_opener(mut ui: Signal<QuranUi>, mut hidden: impl Iterator<Item = DeedId>) {
    let opener = ui.peek().opener.clone();
    if opener.is_some_and(|opener| hidden.any(|deed| opener == link_id(deed))) {
        ui.write().forget();
    }
}

/// Where the page's back button goes: Settings when it was opened from its
/// row there, else Today.
fn back_to(screen: Screen) -> Screen {
    if screen == Screen::SettingsPage(SettingsPage::Quran) {
        Screen::Settings
    } else {
        Screen::Sheet
    }
}

fn open(mut ui: Signal<QuranUi>, actions: Actions, opener: &str) {
    ui.write().opener = Some(opener.to_owned());
    actions.view(|app| app.show_screen(Screen::Quran));
}

/// Back from the page, the focus returns to the control that opened it.
fn focus_back(mut ui: Signal<QuranUi>, id: String) -> impl FnMut(MountedEvent) {
    move |event: MountedEvent| {
        if ui.peek().opener.as_deref() == Some(id.as_str()) {
            ui.write().opener = None;
            spawn(async move {
                let _ = event.set_focus(true).await;
            });
        }
    }
}

/// Whether the name of this deed's row opens the page: a starter deed for the
/// Quran, on the owner's own sheet.
pub fn opens_from(app: &AppState, deed: DeedId) -> bool {
    if read_only() {
        return false;
    }
    let Some(data) = quran::data() else {
        return false;
    };
    let deeds = &data.page.deeds;
    app.data
        .setup
        .starter_keys
        .get(&deed)
        .is_some_and(|key| [&deeds.memorise, &deeds.revise, &deeds.reading].contains(&key))
}

/// The name of a Quran deed on its row, as the way into the page.
#[component]
pub fn DeedLink(deed_id: DeedId, name: String) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let ui = use_context::<Signal<QuranUi>>();
    let id = link_id(deed_id);
    let opener = id.clone();

    rsx! {
        button {
            r#type: "button",
            class: "quran-open",
            id: "{id}",
            onmounted: focus_back(ui, id.clone()),
            onclick: move |_| open(ui, actions, &opener),
            span { class: "deed-name", id: "deed-name-{deed_id.0}", "{name}" }
            ChevronForward {}
            span { class: "sr-only", {i18n.t("quran-open")} }
        }
    }
}

/// A number of pages with its word.
fn pages_text(i18n: &I18n, amount: Amount) -> String {
    i18n.t_with("quran-pages", &[("pages", amount_value(amount))])
}

/// A surah's number and its name in the interface language.
fn surah_name(i18n: &I18n, data: &Quran, number: u32) -> String {
    format!("{}. {}", i18n.num(number), surah_word(i18n, data, number))
}

fn surah_word<'a>(i18n: &I18n, data: &'a Quran, number: u32) -> &'a str {
    let surah = usize::try_from(number)
        .ok()
        .and_then(|number| data.surahs.get(number.checked_sub(1)?));
    surah.map_or("", |surah| match i18n.language {
        Language::Arabic => surah.name_ar.as_str(),
        Language::English => surah.name_en.as_str(),
    })
}

/// How many passages a portion names before "and more".
const NAMED_PASSAGES: usize = 3;

/// The order a log's surahs are named in: memorising follows the person's
/// direction, so that the surah to finish comes first.
fn order_for(app: &AppState, kind: QuranLogKind) -> Direction {
    match kind {
        QuranLogKind::Memorised => app.quran_direction(),
        _ => Direction::FromStart,
    }
}

/// Every run of pages in words, such as "pages 3 to 4, 7".
fn pages_runs_text(i18n: &I18n, runs: &[(u32, u32)]) -> String {
    let words = |key: &str, from: u32, to: u32| {
        i18n.t_with(
            key,
            &[
                ("from", FluentValue::from(from)),
                ("to", FluentValue::from(to)),
            ],
        )
    };
    if let &[(page, last)] = runs
        && page == last
    {
        return words("quran-page-span-one", page, last);
    }
    let list = runs
        .iter()
        .map(|&(from, to)| {
            if from == to {
                i18n.num(from)
            } else {
                words("quran-page-run", from, to)
            }
        })
        .reduce(|list, next| {
            i18n.t_with(
                "quran-pages-join",
                &[
                    ("list", FluentValue::from(list)),
                    ("next", FluentValue::from(next)),
                ],
            )
        });
    list.map_or_else(String::new, |list| {
        i18n.t_with("quran-pages-list", &[("list", FluentValue::from(list))])
    })
}

/// A portion in words: its surahs and ayahs, its pages and how much it is.
fn portion_text(i18n: &I18n, data: &Quran, set: &HalfAyahs, order: Direction) -> String {
    let mushaf = &data.mushaf;
    let passages = mushaf.passages(set, order);
    let mut parts: Vec<String> = passages
        .iter()
        .take(NAMED_PASSAGES)
        .map(|passage| {
            let surah = surah_word(i18n, data, passage.surah);
            // The surah's ayahs are half its half ayahs.
            let whole = mushaf.surah(passage.surah).is_some_and(|range| {
                passage.from == 1 && passage.to == (range.end - range.start) / 2
            });
            if whole {
                return surah.to_owned();
            }
            let key = if passage.from == passage.to {
                "quran-passage-one"
            } else {
                "quran-passage"
            };
            i18n.t_with(
                key,
                &[
                    ("surah", FluentValue::from(surah)),
                    ("from", FluentValue::from(passage.from)),
                    ("to", FluentValue::from(passage.to)),
                ],
            )
        })
        .collect();
    if passages.len() > NAMED_PASSAGES {
        let count = passages.len() - NAMED_PASSAGES;
        parts.push(i18n.t_with("quran-passage-more", &[("count", FluentValue::from(count))]));
    }
    let runs = mushaf.page_runs(set);
    if !runs.is_empty() {
        parts.push(pages_runs_text(i18n, &runs));
    }
    parts.push(pages_text(i18n, mushaf.log_amount(set)));
    parts.join(" · ")
}

/// Pages memorised out of the pages of the mushaf.
fn held_line(i18n: &I18n, data: &Quran, held: &HalfAyahs) -> String {
    i18n.t_with(
        "quran-held-line",
        &[
            ("held", amount_value(data.mushaf.log_amount(held))),
            ("total", FluentValue::from(data.mushaf.page_count())),
        ],
    )
}

/// The card on today's sheet, for someone who has used the page.
#[component]
pub fn QuranCard() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let ui = use_context::<Signal<QuranUi>>();
    if read_only() || current_today_quran() == TodayQuran::Hidden {
        return rsx! {};
    }
    let app = state.read();
    let (true, true, Some(data)) = (app.is_today(), app.quran_started(), quran::data()) else {
        return rsx! {};
    };
    let line = held_line(&i18n, data, &app.quran_records().held);

    rsx! {
        button {
            r#type: "button",
            class: "quran-card",
            id: "quran-card",
            onmounted: focus_back(ui, "quran-card".into()),
            onclick: move |_| open(ui, actions, "quran-card"),
            span { class: "quran-card-name", {i18n.t("quran-title")} }
            small { "{line}" }
            ChevronForward {}
        }
    }
}

/// When a cell was last seen, in words. `kind` is "seen" for a page and
/// "oldest" for a juz.
fn seen_words(i18n: &I18n, kind: &str, days: Option<u32>) -> String {
    match days {
        None => i18n.t(&format!("quran-{kind}-never")),
        Some(0) => i18n.t(&format!("quran-{kind}-today")),
        Some(1) => i18n.t(&format!("quran-{kind}-yesterday")),
        Some(days) => i18n.t_with(
            &format!("quran-{kind}-days"),
            &[("days", FluentValue::from(days))],
        ),
    }
}

/// A cell as the grid draws it, with what a screen reader says.
fn grid_cell(i18n: &I18n, data: &Quran, cell: QuranCell, juz: bool) -> GridCell {
    let (name, seen_kind) = if juz {
        ("juz", "oldest")
    } else {
        ("page", "seen")
    };
    let state = match cell.held {
        Held::None => "none",
        Held::Part => "part",
        Held::All => "all",
    };
    let what = i18n.t_with(
        &format!("quran-{name}-{state}"),
        &[
            ("number", FluentValue::from(cell.number)),
            ("held", amount_value(cell.amount)),
            ("of", amount_value(cell.of)),
        ],
    );
    let (label, band) = if cell.held == Held::None {
        (what, None)
    } else {
        let label = i18n.t_with(
            "quran-label",
            &[
                ("what", FluentValue::from(what)),
                (
                    "seen",
                    FluentValue::from(seen_words(i18n, seen_kind, cell.days)),
                ),
            ],
        );
        (label, Some(freshness(cell.days, &data.page.fresh_days)))
    };
    let whole = cell.of.hundredths().max(1);
    GridCell {
        number: cell.number,
        label,
        state,
        band,
        // More marks for a page seen more lately, so colour is never the only
        // sign of it.
        pips: band.map_or(0, |band| data.page.fresh_days.len() + 1 - band),
        fill: cell.amount.hundredths() * 100 / whole,
    }
}

/// What the marks and colours of the cells mean.
#[component]
fn Legend() -> Element {
    let i18n = use_i18n();
    let Some(data) = quran::data() else {
        return rsx! {};
    };
    let limits = &data.page.fresh_days;
    let days = |key: &str, days: u32| i18n.t_with(key, &[("days", FluentValue::from(days))]);
    let mut entries: Vec<(&str, Option<usize>, String)> = Vec::new();
    for (band, &limit) in limits.iter().enumerate() {
        let text = match band.checked_sub(1).and_then(|before| limits.get(before)) {
            None => days("quran-legend-first", limit),
            Some(&before) => i18n.t_with(
                "quran-legend-between",
                &[
                    ("from", FluentValue::from(before + 1)),
                    ("to", FluentValue::from(limit)),
                ],
            ),
        };
        entries.push(("all", Some(band), text));
    }
    if let Some(&last) = limits.last() {
        entries.push(("all", Some(limits.len()), days("quran-legend-older", last)));
    }
    entries.push(("part", None, i18n.t("quran-legend-part")));
    entries.push(("none", None, i18n.t("quran-legend-none")));

    rsx! {
        ul { class: "quran-legend", aria_label: i18n.t("quran-legend"),
            for (state , band , text) in entries {
                li { key: "{text}",
                    span {
                        class: "quran-swatch",
                        "data-held": state,
                        "data-band": band.map(|band| band.to_string()),
                        aria_hidden: "true",
                        for pip in 0..band.map_or(0, |band| limits.len() + 1 - band) {
                            i { key: "{pip}" }
                        }
                    }
                    "{text}"
                }
            }
        }
    }
}

/// The juz shown under the juz grid: the one chosen, or else the one with what
/// comes next.
fn juz_shown(data: &Quran, app: &AppState, chosen: Option<u32>) -> u32 {
    let held = &app.quran_records().held;
    chosen.unwrap_or_else(|| data.mushaf.juz_to_open(held, app.quran_direction()))
}

/// The label of the button that opens the question again.
fn before_key(app: &AppState) -> &'static str {
    if app.memorised_before().is_some_and(|held| !held.is_empty()) {
        "quran-before-change"
    } else {
        "quran-before-add"
    }
}

/// Pages memorised out of all, with the juz grid and the pages of one juz.
#[component]
fn Progress(
    on_edit: EventHandler<()>,
    on_tap: EventHandler<Tapped>,
    undo: Signal<Option<Confirmed>>,
) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let mut chosen_juz = use_signal(|| None::<u32>);
    // A tap on a page or on the juz button asks to log it. The juz stays
    // open, even once logging it moves what comes next to another one.
    let tap = use_callback(move |tapped: Tapped| {
        if let Some(data) = quran::data() {
            let shown = juz_shown(data, &state.peek(), *chosen_juz.peek());
            chosen_juz.set(Some(shown));
        }
        on_tap.call(tapped);
    });
    let tap_page = use_callback(move |number| {
        tap.call(Tapped {
            unit: LogUnit::Page,
            number,
        });
    });
    let Some(data) = quran::data() else {
        return rsx! {};
    };
    let app = state.read();
    let (records, today, mushaf) = (app.quran_records(), app.today, &data.mushaf);
    let (logs, held) = (&records.logs, &records.held);
    let total = mushaf.page_count();
    let held_pages: Amount = mushaf.log_amount(held);
    let percent = held_pages.hundredths() as f64 / f64::from(total.max(1));
    let open_juz = juz_shown(data, &app, chosen_juz());
    let juz_cells = mushaf.juz_cells(logs, today);
    let juz_line = juz_cells
        .iter()
        .find(|cell| cell.number == open_juz)
        .map(|cell| {
            i18n.t_with(
                "quran-juz-line",
                &[
                    ("number", FluentValue::from(cell.number)),
                    ("held", amount_value(cell.amount)),
                    ("of", amount_value(cell.of)),
                ],
            )
        });
    let juz_cells: Vec<GridCell> = juz_cells
        .into_iter()
        .map(|cell| grid_cell(&i18n, data, cell, true))
        .collect();
    let page_cells: Vec<GridCell> = mushaf
        .page_cells(open_juz, logs, today)
        .into_iter()
        .map(|cell| grid_cell(&i18n, data, cell, false))
        .collect();
    // A tap logs, for the owner of the records, when a log can name that unit.
    let taps = |unit| !read_only() && data.page.log_units.contains(&unit);
    let on_page = taps(LogUnit::Page).then_some(tap_page);

    rsx! {
        div { class: "quran-panel",
            h2 { {i18n.t("quran-progress")} }
            p { class: "quran-total",
                span { class: "quran-amount", {i18n.amount(held_pages)} }
                " "
                span {
                    {i18n.t_with("quran-of-total", &[("total", FluentValue::from(total))])}
                }
            }
            div { class: "quran-bar", aria_hidden: "true",
                span { style: "width:{percent}%" }
            }
            Grid {
                id: "quran-juz",
                label: i18n.t("quran-juz-grid"),
                class: "quran-grid quran-juz-grid",
                cells: juz_cells,
                open: open_juz,
                on_pick: move |juz| chosen_juz.set(Some(juz)),
            }
            if let Some(line) = juz_line {
                h3 { class: "quran-juz-line", "{line}" }
            }
            if !read_only() {
                Saved { undo, by_grid: true }
            }
            if taps(LogUnit::Juz) {
                button {
                    r#type: "button",
                    class: "secondary-button",
                    id: LOG_JUZ,
                    onclick: move |_| {
                        tap.call(Tapped {
                            unit: LogUnit::Juz,
                            number: open_juz,
                        });
                    },
                    {i18n.t_with("quran-log-juz", &[("number", FluentValue::from(open_juz))])}
                }
            }
            if on_page.is_some() {
                p { class: "quran-why", id: TAP_PAGE, {i18n.t("quran-tap-page")} }
            }
            // Keyed, so each juz starts its grid at its first page.
            for juz in [open_juz] {
                Grid {
                    key: "{juz}",
                    id: "quran-page",
                    label: i18n.t_with("quran-pages-grid", &[("number", FluentValue::from(juz))]),
                    class: "quran-grid quran-page-grid",
                    cells: page_cells.clone(),
                    on_pick: on_page,
                    described_by: TAP_PAGE,
                }
            }
            Legend {}
            if !held.is_empty() && !read_only() {
                button {
                    r#type: "button",
                    class: "secondary-button",
                    id: BEFORE_OPEN,
                    onclick: move |_| on_edit.call(()),
                    {i18n.t(before_key(&app))}
                }
            }
        }
    }
}

/// The switch that shows or hides the card on Today. Quran tracking is
/// optional, so its card can leave Today while this page stays.
#[component]
fn TodaySwitch() -> Element {
    let i18n = use_i18n();
    let shown = current_today_quran() == TodayQuran::Shown;
    rsx! {
        section { class: "settings-card quran-today-setting",
            label { class: "reminder-switch",
                input {
                    id: "quran-today-switch",
                    r#type: "checkbox",
                    role: "switch",
                    checked: shown,
                    onchange: move |event| set_today_quran(TodayQuran::from_switch(event.checked())),
                }
                span { {i18n.t("quran-today-switch")} }
            }
            p { class: "settings-help", {i18n.t("quran-today-help")} }
        }
    }
}

/// Where the surah names and page numbers come from.
#[component]
fn Credit() -> Element {
    let i18n = use_i18n();
    let Some(data) = quran::data() else {
        return rsx! {};
    };
    let credit = &data.credit;
    let text = i18n.t_with(
        "quran-credit",
        &[
            ("name", FluentValue::from(credit.name.as_str())),
            ("licence", FluentValue::from(credit.licence.as_str())),
        ],
    );

    rsx! {
        p { class: "quran-credit",
            a {
                href: "{credit.url}",
                target: "_blank",
                rel: "noopener noreferrer",
                ..super::settings::project_link_events(&credit.url),
                "{text}"
            }
        }
    }
}

#[component]
pub fn QuranScreen() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    // Whether the question is open, and then whether the page asked it by
    // itself, which it does until it is answered or skipped. That stays so
    // while it is open, whatever arrives.
    let mut asking =
        use_signal(|| (state.read().memorised_before().is_none() && !read_only()).then_some(true));
    // Left for anywhere but Today, nothing there takes the focus later.
    let mut ui = use_context::<Signal<QuranUi>>();
    use_drop(move || {
        let to_today = state
            .try_peek()
            .is_ok_and(|app| app.screen == Screen::Sheet);
        if !to_today && let Ok(mut ui) = ui.try_write() {
            ui.forget();
        }
    });
    // The control that takes the focus once the question has left the page.
    // The button that opens it again can move, so this waits for the redraw.
    let mut focus_next = use_signal(|| None::<String>);
    use_effect(move || {
        if let Some(id) = focus_next() {
            platform::focus_element(&id);
            focus_next.set(None);
        }
    });
    let mut open = use_signal(|| None::<Open>);
    // What the last confirm can take back, while the page stays open.
    let mut undo = use_signal(|| None::<Confirmed>);
    let app = state.read();
    let nothing_held = app.quran_records().held.is_empty();
    let cards = quran::data().map_or(&[][..], |data| &data.page.cards);
    let mut edit = move |()| asking.set(Some(false));
    let mut show = move |next: Open| open.set(Some(next));
    // Closes the dialog and leaves the focus on `id`, which may be new.
    let mut close = move |id: String| {
        focus_next.set(Some(id));
        open.set(None);
    };

    rsx! {
        section { class: "quran-screen",
            header { class: "settings-page-header",
                button {
                    r#type: "button",
                    class: "icon-button",
                    id: "quran-back",
                    aria_label: i18n.t("quran-back"),
                    title: i18n.t("quran-back"),
                    onclick: move |_| actions.view(|app| app.show_screen(back_to(app.screen))),
                    ChevronBack {}
                }
                h1 { class: "day-title settings-page-title", {i18n.t("quran-title")} }
            }
            if !read_only() {
                if nothing_held {
                    div { class: "quran-panel",
                        p { {i18n.t("quran-before-why")} }
                        button {
                            r#type: "button",
                            class: "primary-button",
                            id: BEFORE_OPEN,
                            onclick: move |_| edit(()),
                            {i18n.t(before_key(&app))}
                        }
                    }
                }
                Saved { undo, by_grid: false }
                BehindOffers {}
            }
            for card in cards {
                match card {
                    Card::Progress => rsx! {
                        Progress {
                            on_edit: edit,
                            on_tap: move |tapped| {
                                if let Some(log) = tapped_log(&state.peek(), tapped) {
                                    show(Open::Tap(log, tapped));
                                }
                            },
                            undo,
                        }
                    },
                    _ if read_only() => rsx! {},
                    Card::Memorise => rsx! {
                        MemoriseCard { on_log: move |log| show(Open::Confirm(log, "quran-memorise")) }
                    },
                    Card::Revise => rsx! {
                        ReviseCard { on_log: move |log| show(Open::Confirm(log, "quran-revise")) }
                    },
                    Card::Log => rsx! {
                        div { class: "quran-panel",
                            button {
                                r#type: "button",
                                class: "secondary-button",
                                id: "quran-log-other",
                                onclick: move |_| show(Open::Pick),
                                {i18n.t("quran-card-log")}
                            }
                            button {
                                r#type: "button",
                                class: "secondary-button",
                                id: "quran-plan-open",
                                onclick: move |_| show(Open::Plan { first: false }),
                                {i18n.t("quran-plan-open")}
                            }
                        }
                    },
                }
            }
            History { on_delete: move |id| show(Open::Delete(id)) }
            if !read_only() {
                TodaySwitch {}
            }
            Credit {}
            if let Some(first) = asking() {
                BeforeQuestion {
                    first,
                    on_close: move |()| {
                        let id = if first { "quran-back" } else { BEFORE_OPEN };
                        focus_next.set(Some(id.to_owned()));
                        asking.set(None);
                        // Answered or skipped, the plan is asked for next.
                        let app = state.peek();
                        let plan = &app.data.settings.quran_plan;
                        if first && app.memorised_before().is_some() && plan.direction.is_none() {
                            open.set(Some(Open::Plan { first: true }));
                        } else if first {
                            // The first visit is set up: start from the cards.
                            platform::scroll_to_top();
                        }
                    },
                }
            }
            match open() {
                Some(Open::Plan { first }) => rsx! {
                    PlanDialog {
                        first,
                        on_close: move |()| {
                            if first {
                                platform::scroll_to_top();
                            }
                            close(if first { "quran-back" } else { "quran-plan-open" }.to_owned())
                        },
                    }
                },
                Some(Open::Pick) => rsx! {
                    PickDialog {
                        on_close: move |()| close("quran-log-other".to_owned()),
                        on_pick: move |log| show(Open::Confirm(log, "quran-log-other")),
                    }
                },
                Some(Open::Confirm(log, opener)) => rsx! {
                    ConfirmDialog {
                        log,
                        on_close: move |()| close(opener.to_owned()),
                        on_saved: move |saved| {
                            undo.set(Some(Confirmed { undo: saved, tapped: None }));
                            close("quran-undo".to_owned());
                        },
                    }
                },
                Some(Open::Tap(log, tapped)) => rsx! {
                    ConfirmDialog {
                        log,
                        tapped,
                        on_close: move |()| close(tapped_control(tapped)),
                        // The focus stays in the grid, and Undo comes to it.
                        on_saved: move |saved| {
                            let control = tapped_control(tapped);
                            undo.set(Some(Confirmed { undo: saved, tapped: Some(control.clone()) }));
                            close(control);
                        },
                    }
                },
                Some(Open::Delete(id)) => rsx! {
                    DeleteDialog {
                        id,
                        on_close: move |()| close(format!("quran-delete-{}", id.0)),
                        on_deleted: move |()| {
                            if undo.peek().as_ref().is_some_and(|last| last.undo.id == id) {
                                undo.set(None);
                            }
                            close("quran-back".to_owned());
                        },
                    }
                },
                None => rsx! {},
            }
        }
    }
}

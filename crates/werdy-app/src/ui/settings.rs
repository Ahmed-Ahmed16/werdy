//! Device settings and the dated Hijri correction.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::HijriOffset;
use werdy_store::{Digits, Palette, PrayerMethod, Theme};

use super::context::{use_actions, use_i18n};
use super::icons::{ChevronBack, ChevronForward, GitHubMark, LineIcon, WerdyLogo, line};
use super::sharing::read_only;
use super::surface::Surface;
use crate::i18n::Language;
use crate::links::{ProjectLinkKind, project_links_now};
use crate::state::{AppState, EditorError, Screen, SettingsPage};

/// A group of rows on the Settings home, in the order they show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SettingsGroup {
    App,
    Account,
}

impl SettingsGroup {
    /// Locale key of the group heading.
    pub fn label(self) -> &'static str {
        match self {
            Self::App => "settings-group-app",
            Self::Account => "settings-group-account",
        }
    }
}

/// One row of the Settings home. It opens its own page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SettingsRow {
    pub page: SettingsPage,
    pub group: SettingsGroup,
    /// Locale key of the row title, also the page title.
    pub title: &'static str,
    /// Locale key of the one line under the title.
    pub summary: &'static str,
    /// Path for [`LineIcon`].
    pub icon: &'static str,
}

/// The rows of the Settings home, in order. Install shows only while werdy
/// can still be installed, and Import only while the sign up window can
/// still take an import. Support has no row: it lives in the bottom bar.
pub fn settings_rows(installable: bool, importable: bool) -> Vec<SettingsRow> {
    let row = |page, group, title, summary, icon| SettingsRow {
        page,
        group,
        title,
        summary,
        icon,
    };
    let mut rows = vec![
        row(
            SettingsPage::Notifications,
            SettingsGroup::App,
            "settings-notifications",
            "settings-notifications-summary",
            line::BELL,
        ),
        row(
            SettingsPage::Appearance,
            SettingsGroup::App,
            "settings-appearance",
            "settings-appearance-summary",
            line::GLOBE,
        ),
        row(
            SettingsPage::Location,
            SettingsGroup::App,
            "settings-location-date",
            "settings-location-date-summary",
            line::PIN,
        ),
        row(
            SettingsPage::Quran,
            SettingsGroup::App,
            "quran-title",
            "settings-quran-summary",
            line::BOOK,
        ),
    ];
    if importable {
        rows.push(row(
            SettingsPage::Import,
            SettingsGroup::App,
            "settings-import",
            "settings-import-summary",
            line::IMPORT,
        ));
    }
    if installable {
        rows.push(row(
            SettingsPage::Install,
            SettingsGroup::App,
            "install-title",
            "settings-install-summary",
            line::DOWNLOAD,
        ));
    }
    rows.push(row(
        SettingsPage::Account,
        SettingsGroup::Account,
        "account-title",
        "settings-account-summary",
        line::PERSON,
    ));
    rows.push(row(
        SettingsPage::About,
        SettingsGroup::Account,
        "settings-about",
        // Only the web can check for an update itself.
        if cfg!(target_arch = "wasm32") {
            "settings-about-summary-web"
        } else {
            "settings-about-summary"
        },
        line::INFO,
    ));
    rows
}

/// Whether the Install row shows: only on the web, before werdy is installed.
fn installable() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        super::install::use_install().visible()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

/// The Settings home: rows grouped under short headings.
#[component]
pub fn SettingsScreen() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let importable = use_context::<Signal<AppState>>()
        .read()
        .import_window()
        .is_some();
    let rows = settings_rows(installable(), importable);
    let account = {
        let enabled = try_use_context::<crate::account::runtime::AccountHandle>()
            .is_some_and(|handle| handle.0.enabled);
        let view = try_use_context::<Signal<crate::account::runtime::AccountView>>()
            .map(|view| view.read().clone())
            .unwrap_or_default();
        enabled.then(|| {
            super::account::account_summary(enabled, view.signed_in, view.email.as_deref())
        })
    };
    let mut groups: Vec<(SettingsGroup, Vec<SettingsRow>)> = Vec::new();
    for row in rows {
        if row.page == SettingsPage::Account && account.is_none() {
            continue;
        }
        if row.page == SettingsPage::Quran && read_only() {
            continue;
        }
        match groups.last_mut() {
            Some((group, members)) if *group == row.group => members.push(row),
            _ => groups.push((row.group, vec![row])),
        }
    }

    rsx! {
        section { class: "settings-screen",
            header { class: "settings-header",
                h1 { class: "day-title", {i18n.t("nav-settings")} }
            }
            for (group, members) in groups {
                div { class: "settings-group", key: "{group.label()}",
                    // About alone, as where sign in is off, is not an account matter.
                    if members.iter().any(|row| row.page != SettingsPage::About) {
                        h2 { class: "settings-group-title", {i18n.t(group.label())} }
                    }
                    div { class: "settings-list",
                        for row in members {
                            button { class: "settings-link", key: "{row.title}",
                                onclick: move |_| actions.view(|state| state.show_screen(Screen::SettingsPage(row.page))),
                                span { class: "settings-link-icon", LineIcon { path: row.icon } }
                                span { class: "settings-link-copy",
                                    strong { {i18n.t(row.title)} }
                                    span { class: "settings-help",
                                        if row.page == SettingsPage::Account {
                                            match &account {
                                                Some(super::account::AccountSummary::Email(email)) => rsx! { bdi { "{email}" } },
                                                Some(super::account::AccountSummary::Key(key)) => rsx! { {i18n.t(key)} },
                                                None => rsx! {},
                                            }
                                        } else { {i18n.t(row.summary)} }
                                    }
                                }
                                ChevronForward {}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The version, the web app's updates and cache, and the project links.
#[component]
fn AboutSettings() -> Element {
    let i18n = use_i18n();
    let version = FluentValue::from(crate::whats_new::CURRENT_VERSION);
    rsx! {
        p { class: "settings-help", {i18n.t_with("about-version", &[("version", version)])} }
        QuranCredit {}
        {web_update_section()}
        SettingsProjectActions {}
    }
}

/// Names and links the source of the adhkar's Quran words, as its licence
/// asks, and says which two passages came from elsewhere.
#[component]
fn QuranCredit() -> Element {
    let i18n = use_i18n();
    let Some(credit) = crate::adhkar::data().and_then(|data| data.quran_credit.as_ref()) else {
        return rsx! {};
    };
    let text = i18n.t_with(
        "about-quran-credit",
        &[
            ("name", FluentValue::from(credit.name.as_str())),
            ("licence", FluentValue::from(credit.licence.as_str())),
        ],
    );
    rsx! {
        p { class: "settings-help about-credit",
            a {
                href: "{credit.url}",
                target: "_blank",
                rel: "noopener noreferrer",
                ..project_link_events(&credit.url),
                "{text}"
            }
            " "
            {i18n.t("about-quran-pasted")}
        }
    }
}

/// The update and cache reset card exists only on the web.
fn web_update_section() -> Element {
    #[cfg(target_arch = "wasm32")]
    {
        rsx! { super::update::UpdateSection {} }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        rsx! {}
    }
}

#[component]
fn SettingsProjectActions() -> Element {
    let i18n = use_i18n();
    rsx! {
        div { class: "settings-project-actions",
            for link in project_links_now() {
                a { class: "settings-project-button", key: "{link.label}",
                    href: link.url,
                    target: "_blank",
                    rel: "noopener noreferrer",
                    ..project_link_events(link.url),
                    span { class: "settings-project-marks",
                        match link.kind {
                            ProjectLinkKind::GitHub => rsx! {
                                GitHubMark {}
                                LineIcon { path: line::STAR }
                            },
                            ProjectLinkKind::Website => rsx! { WerdyLogo {} },
                        }
                    }
                    span { {i18n.t(link.label)} }
                }
            }
        }
    }
}

#[cfg(target_os = "android")]
pub(super) fn project_link_events(url: &'static str) -> Vec<Attribute> {
    vec![dioxus::events::onclick(move |event: MouseEvent| {
        event.prevent_default();
        // Let the WebView finish this event before the main thread opens the link.
        if let Err(error) =
            std::thread::Builder::new().spawn(move || crate::platform::open_external_url(url))
        {
            warn!("Could not start the external link worker: {error}");
        }
    })]
}

#[cfg(not(target_os = "android"))]
pub(super) fn project_link_events(_url: &'static str) -> Vec<Attribute> {
    Vec::new()
}

/// One Settings page: a back arrow, the title, and the sections it holds.
#[component]
pub fn SettingsPageScreen(page: SettingsPage) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    // The Quran page brings its own header.
    if page == SettingsPage::Quran {
        return rsx! { super::quran::QuranScreen {} };
    }
    let (title, icon) = settings_rows(true, true)
        .into_iter()
        .find(|row| row.page == page)
        .map_or(("nav-settings", line::GEAR), |row| (row.title, row.icon));

    #[cfg(target_os = "android")]
    let reminders = rsx! { super::reminders::ReminderSettings {} };
    #[cfg(target_arch = "wasm32")]
    let reminders = rsx! { super::reminders::WebReminderSettings {} };
    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
    let reminders = rsx! {};
    // Flag warnings show only when the server offers them (someone in a cohort).
    let notifications = rsx! {
        {reminders}
        super::flag_warnings::FlagWarningSettings {}
    };

    #[cfg(target_arch = "wasm32")]
    let install = rsx! { super::install::InstallSection {} };
    #[cfg(not(target_arch = "wasm32"))]
    let install = rsx! {};

    let content = match page {
        SettingsPage::Notifications => notifications,
        SettingsPage::Appearance => rsx! { AppearanceSettings {} },
        SettingsPage::Location => rsx! { LocationSettings {} },
        SettingsPage::Install => install,
        SettingsPage::Import => rsx! { super::import::ImportSettings {} },
        SettingsPage::Account => rsx! { super::account::AccountSection {} },
        SettingsPage::About => rsx! { AboutSettings {} },
        SettingsPage::Quran => rsx! {},
    };

    rsx! {
        section { class: "settings-screen",
            header { class: "settings-page-header",
                button { class: "icon-button", aria_label: i18n.t("settings-page-back"),
                    onclick: move |_| actions.view(|state| state.show_screen(Screen::Settings)),
                    ChevronBack {}
                }
                h1 { class: "day-title settings-page-title",
                    span { class: "place-symbol", LineIcon { path: icon } }
                    {i18n.t(title)}
                }
            }
            {content}
        }
    }
}

/// Language, digits, theme, palette, and the streak and badges switch.
/// The Fluent key of a palette's name, such as `settings-palette-gold`.
fn palette_label(palette: Palette) -> String {
    format!("settings-palette-{}", palette.code())
}

/// The Fluent key of a theme's name, such as `settings-system`.
fn theme_label(theme: Theme) -> String {
    format!("settings-{}", theme.code())
}

#[component]
fn AppearanceSettings() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let app = state.read();
    let settings = &app.data.settings;
    let language = i18n.language;
    let digits = settings.digits;
    let theme = settings.theme;
    let palette = settings.palette;
    let show_streak = settings.show_streak;
    let glass = super::surface::current_surface() == Surface::Glass;

    rsx! {
            div { class: "settings-card",
                fieldset { class: "settings-row",
                    legend { LineIcon { path: line::GLOBE } {i18n.t("settings-language")} }
                    div { class: "settings-options",
                        label { class: "settings-choice",
                            input { r#type: "radio", name: "settings-language", checked: language == Language::Arabic, onchange: move |_| actions.change(|state| state.set_language("ar")) }
                            span { {i18n.t("settings-arabic")} }
                        }
                        label { class: "settings-choice",
                            input { r#type: "radio", name: "settings-language", checked: language == Language::English, onchange: move |_| actions.change(|state| state.set_language("en")) }
                            span { {i18n.t("settings-english")} }
                        }
                    }
                }
                fieldset { class: "settings-row",
                    legend { LineIcon { path: line::DIGITS } {i18n.t("settings-digits")} }
                    div { class: "settings-options",
                        label { class: "settings-choice",
                            input { r#type: "radio", name: "settings-digits", checked: digits == Digits::Western, onchange: move |_| actions.change(|state| state.set_digits(Digits::Western)) }
                            span { {i18n.t("settings-western")} }
                        }
                        label { class: "settings-choice",
                            input { r#type: "radio", name: "settings-digits", checked: digits == Digits::ArabicIndic, onchange: move |_| actions.change(|state| state.set_digits(Digits::ArabicIndic)) }
                            span { {i18n.t("settings-arabic-indic")} }
                        }
                    }
                }
                fieldset { class: "settings-row",
                    legend { LineIcon { path: line::MOON } {i18n.t("settings-theme")} }
                    div { class: "settings-options theme-options",
                        for choice in Theme::ALL {
                            label { class: "settings-choice", key: "{choice.code()}",
                                input { r#type: "radio", name: "settings-theme", checked: theme == choice, onchange: move |_| actions.change(|state| state.set_theme(choice)) }
                                span { {i18n.t(&theme_label(choice))} }
                            }
                        }
                    }
                }
                fieldset { class: "settings-row",
                    legend { {i18n.t("settings-palette")} }
                    div { class: "settings-options palette-options",
                        for &choice in Palette::ALL {
                            label { class: "settings-choice", key: "{choice.code()}",
                                input { r#type: "radio", name: "settings-palette", value: choice.code(),
                                    checked: palette == choice,
                                    onchange: move |_| actions.change(|state| state.set_palette(choice))
                                }
                                span { class: "palette-choice", "data-sample": choice.code(),
                                    span { class: "palette-label", {i18n.t(&palette_label(choice))} }
                                    span { class: "palette-dots", aria_hidden: "true",
                                        span { class: "palette-dot palette-dot-1" }
                                        span { class: "palette-dot palette-dot-2" }
                                        span { class: "palette-dot palette-dot-3" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            section { class: "settings-card glass-setting",
                label { class: "reminder-switch",
                    input { id: "settings-glass", r#type: "checkbox", role: "switch", checked: glass,
                        onchange: move |event| super::surface::set_surface(if event.checked() { Surface::Glass } else { Surface::Solid })
                    }
                    span { {i18n.t("settings-glass")} }
                }
                p { class: "settings-help", {i18n.t("settings-glass-help")} }
            }
            section { class: "settings-card",
                h2 { class: "card-title streak-settings-title",
                    super::streak::FlameIcon { size: 18 }
                    {i18n.t("streak-settings-title")}
                }
                label { class: "reminder-switch",
                    input { id: "settings-show-streak", r#type: "checkbox", role: "switch", checked: show_streak,
                        onchange: move |event| actions.change(|state| state.set_show_streak(event.checked()))
                    }
                    span { {i18n.t("streak-settings-toggle")} }
                }
                p { class: "settings-help", {i18n.t("streak-settings-help")} }
            }
    }
}

/// The Hijri adjustment, and the city and Fajr method.
#[component]
fn LocationSettings() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let mut error = use_signal(|| false);
    let app = state.read();
    let settings = &app.data.settings;
    let offset = settings.calendar.offset_on(app.today).days();
    let today_hijri = FluentValue::from(super::header::hijri_text(
        &i18n,
        app.today,
        settings.calendar.offset_on(app.today),
    ));
    let city = settings.location.as_ref().map_or_else(
        || i18n.t("settings-location-unset"),
        |place| {
            place.city_key.as_ref().map_or_else(
                || i18n.t("location-current"),
                |key| {
                    if crate::location::cities()
                        .ok()
                        .is_some_and(|cities| cities.iter().any(|city| city.key == *key))
                    {
                        i18n.t(&format!("city-{key}"))
                    } else {
                        i18n.t("settings-location-unavailable")
                    }
                },
            )
        },
    );
    let method = i18n.t(match settings.prayer_method {
        PrayerMethod::EgyptianGeneralAuthority => "method-egyptian",
        PrayerMethod::MuslimWorldLeague => "method-mwl",
        PrayerMethod::UmmAlQura => "method-umm-al-qura",
    });
    let place = i18n.t_with(
        "settings-place",
        &[
            ("city", FluentValue::from(city)),
            ("method", FluentValue::from(method)),
        ],
    );

    rsx! {
            div { class: "settings-card",
                fieldset { class: "settings-row",
                    legend { LineIcon { path: line::CALENDAR } {i18n.t("settings-offset")} }
                    p { class: "settings-help", {i18n.t("settings-offset-help")} }
                    div { class: "settings-options",
                        for days in [-1_i8, 0, 1] {
                            label { class: "settings-choice", key: "{days}",
                                input { r#type: "radio", name: "settings-offset", checked: offset == days,
                                onchange: move |_| {
                                    if let Ok(value) = HijriOffset::new(days) {
                                        error.set(actions.change_deed(|state| state.set_hijri_offset(value).map_err(|_| EditorError::RuleChange)).is_err());
                                    }
                                } }
                                span { {i18n.t(match days { -1 => "settings-offset-minus", 0 => "settings-offset-zero", _ => "settings-offset-plus" })} }
                            }
                        }
                    }
                    p { class: "settings-help", role: "status", {i18n.t_with("settings-offset-today", &[("date", today_hijri)])} }
                }
                if error() { p { class: "editor-error", role: "alert", {i18n.t("settings-offset-error")} } }
                button { class: "settings-location", onclick: move |_| actions.view(|state| state.show_screen(Screen::FirstRunLocation)),
                    LineIcon { path: line::PIN }
                    span { class: "settings-location-copy",
                        strong { {i18n.t("settings-city-method")} }
                        span { class: "settings-help", "{place}" }
                    }
                    ChevronForward {}
                }
            }
    }
}

#[cfg(test)]
mod tests {
    /// Source of the settings sections that only the web or Android build
    /// shows. Host tests cannot render them, so their controls are checked in
    /// the source. Every other section is rendered in
    /// `ui::tests::every_settings_button_and_text_field_has_a_style_class`.
    const PLATFORM_SECTIONS: [(&str, &str); 4] = [
        ("reminders.rs", include_str!("reminders.rs")),
        ("install.rs", include_str!("install.rs")),
        ("flag_warnings.rs", include_str!("flag_warnings.rs")),
        ("update.rs", include_str!("update.rs")),
    ];

    /// Each `button` or `input` element in `source`, as its line number and
    /// its attributes: the text from the opening brace to the first event
    /// handler or text child.
    fn element_heads(source: &str) -> Vec<(usize, &str)> {
        let code = source.split("#[cfg(test)]").next().unwrap_or(source);
        let mut heads = Vec::new();
        for tag in ["button {", "input {"] {
            for (start, _) in code.match_indices(tag) {
                let rest = &code[start + tag.len()..];
                let end = ["onclick", "oninput", "onchange", "{i18n", "\n            }"]
                    .iter()
                    .filter_map(|stop| rest.find(stop))
                    .min()
                    .unwrap_or(rest.len());
                heads.push((code[..start].lines().count(), &rest[..end]));
            }
        }
        heads
    }

    /// A button or text field with no class falls back to the browser's plain
    /// look, which read as broken on the settings screen.
    #[test]
    fn every_platform_settings_button_and_text_field_has_a_style_class() {
        let mut bare = Vec::new();
        for (file, source) in PLATFORM_SECTIONS {
            for (line, head) in element_heads(source) {
                let choice = head.contains("\"checkbox\"") || head.contains("\"radio\"");
                if !choice && !head.contains("class") {
                    bare.push(format!("{file}:{line}"));
                }
            }
        }
        assert!(bare.is_empty(), "unstyled elements:\n{}", bare.join("\n"));
    }

    use std::rc::Rc;

    use dioxus::prelude::*;
    use werdy_core::WerdyDay;
    use werdy_store::{MemoryStore, Store};

    use super::{SettingsGroup, SettingsPageScreen, SettingsScreen, settings_rows};
    use crate::account::AccountStore;
    use crate::account::runtime::AccountHandle;
    use crate::account::storage::MemoryVault;
    use crate::i18n::{Language, Texts};
    use crate::links::{REPO_URL, WEBSITE_URL};
    use crate::state::{AppState, SettingsPage};
    use crate::ui::context::Actions;

    fn render_settings(language: &'static str) -> String {
        render_page(language, None)
    }

    /// The Settings home, or one of its pages.
    #[allow(clippy::expect_used)]
    fn render_page(language: &'static str, page: Option<SettingsPage>) -> String {
        render_with(language, page, true)
    }

    /// `accounts` is false where sign in is off, as in the demo.
    #[allow(clippy::expect_used)]
    fn render_with(language: &'static str, page: Option<SettingsPage>, accounts: bool) -> String {
        #[component]
        fn Harness(language: &'static str, page: Option<SettingsPage>, accounts: bool) -> Element {
            use_context_provider(|| Rc::new(Texts::load()));
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            let state = use_signal(|| {
                let today = WerdyDay::new(2026, 12, 10).expect("valid fixture date");
                let mut app = AppState::start(store.read().as_ref(), today, Vec::new());
                app.data.settings.language = language.into();
                app
            });
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store));
            use_context_provider(|| {
                AccountHandle(Rc::new(AccountStore::open(
                    store.read().clone(),
                    Rc::new(MemoryVault::default()),
                    accounts,
                )))
            });
            use_context_provider(|| Signal::new(crate::ui::quran::QuranUi::default()));
            match page {
                Some(page) => rsx! { SettingsPageScreen { page } },
                None => rsx! { SettingsScreen {} },
            }
        }

        let props = HarnessProps {
            language,
            page,
            accounts,
        };
        let mut dom = VirtualDom::new_with_props(Harness, props);
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
    }

    /// The home lists settings only; version, updates and links are on About.
    #[test]
    fn about_holds_the_version_and_the_project_links() {
        for (language, version) in [("en", "Version "), ("ar", "الإصدار ")] {
            let home = render_settings(language);
            assert!(!home.contains("settings-project-button"), "{language}");
            let about = render_page(language, Some(SettingsPage::About));
            let version = format!("{version}{}", crate::whats_new::CURRENT_VERSION);
            assert!(about.contains(&version), "{language}: {about}");
            assert!(about.contains("settings-project-button"), "{language}");
            assert!(
                about.contains("href=\"https://tanzil.net\""),
                "{language}: {about}"
            );
            assert!(about.contains("about-credit"), "{language}");
            assert!(about.contains("Tanzil Project"), "{language}: {about}");
            let pasted = if language == "en" {
                "Al Imran 190 to 200"
            } else {
                "آل عمران"
            };
            assert!(about.contains(pasted), "{language}: {about}");
        }
    }

    #[test]
    fn settings_has_a_row_into_the_quran_page() {
        let home = render_settings("en");
        assert!(home.contains("Quran tracking"), "{home}");
        let page = render_page("en", Some(SettingsPage::Quran));
        assert!(page.contains("quran-screen"), "{page}");
    }

    /// Without an account, About must not sit under an "Account" heading.
    #[test]
    fn the_account_heading_shows_only_with_the_account_row() {
        let heading = |html: &str| html.contains(">Account</h2>");
        assert!(heading(&render_with("en", None, true)));
        let without = render_with("en", None, false);
        assert!(without.contains("About werdy"), "{without}");
        assert!(!heading(&without), "{without}");
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn the_hijri_adjustment_shows_todays_date_as_you_step() {
        use werdy_core::HijriOffset;

        let shown = |offset: i8| {
            #[component]
            fn Harness(offset: i8) -> Element {
                use_context_provider(|| Rc::new(Texts::load()));
                let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
                let state = use_signal(|| {
                    let today = WerdyDay::new(2026, 12, 10).unwrap();
                    let mut app = AppState::start(store.read().as_ref(), today, Vec::new());
                    app.data.settings.language = "en".into();
                    app.set_hijri_offset(HijriOffset::new(offset).unwrap())
                        .unwrap();
                    app
                });
                use_context_provider(|| state);
                use_context_provider(|| Actions::new(state, store));
                rsx! { super::LocationSettings {} }
            }
            let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { offset });
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "");
            let line = html
                .split("Today: ")
                .nth(1)
                .and_then(|rest| rest.split('<').next());
            line.unwrap_or_default().to_owned()
        };
        let day = |offset: i8| {
            let today = WerdyDay::new(2026, 12, 10).unwrap();
            today.hijri(HijriOffset::new(offset).unwrap()).unwrap().day
        };
        for offset in [-1, 0, 1] {
            let line = shown(offset);
            assert!(
                line.starts_with(&format!("{} ", day(offset))),
                "{offset}: {line}"
            );
            assert!(line.ends_with(" AH"), "{line}");
        }
    }

    #[test]
    fn about_ends_with_two_localized_project_buttons() {
        for (language, [github_label, website_label]) in [
            ("en", ["Star on GitHub", "werdy website"]),
            ("ar", ["ضع نجمة على GitHub", "موقع وِردي"]),
        ] {
            let html = render_page(language, Some(SettingsPage::About));
            let project = html
                .split_once("<div class=\"settings-project-actions\">")
                .map_or("", |(_, actions)| actions);
            assert!(!project.is_empty(), "{language}: project actions missing");
            assert!(
                !project.contains("<h2"),
                "{language}: unexpected project heading"
            );
            assert!(
                project.ends_with("</a></div></section>"),
                "{language}: project actions must end About"
            );
            let anchors: Vec<_> = project
                .split("<a ")
                .skip(1)
                .filter_map(|anchor| anchor.split_once("</a>"))
                .filter_map(|(anchor, _)| anchor.split_once('>'))
                .collect();
            let expected = [(REPO_URL, github_label, 2), (WEBSITE_URL, website_label, 1)];
            assert_eq!(
                anchors.len(),
                expected.len(),
                "{language}: project link count"
            );
            for ((anchor, content), (url, label, icon_count)) in anchors.into_iter().zip(expected) {
                assert!(
                    anchor.contains("class=\"settings-project-button\""),
                    "{language}: {anchor}"
                );
                assert!(
                    anchor.contains(&format!("href=\"{url}\"")),
                    "{language}: {anchor}"
                );
                assert!(anchor.contains("target=\"_blank\""), "{language}: {anchor}");
                assert!(
                    anchor.contains("rel=\"noopener noreferrer\""),
                    "{language}: {anchor}"
                );
                let (marks, text) = content
                    .strip_prefix("<span class=\"settings-project-marks\">")
                    .and_then(|content| content.split_once("</span>"))
                    .unwrap_or_default();
                assert_eq!(
                    marks.matches("<svg ").count(),
                    icon_count,
                    "{language}: {label} icons"
                );
                assert_eq!(
                    marks.matches("aria-hidden=\"true\"").count(),
                    icon_count,
                    "{language}: {label} icons must be hidden from screen readers"
                );
                assert_eq!(
                    text,
                    format!("<span>{label}</span>"),
                    "{language}: {label} must be the only visible copy"
                );
            }
        }
    }

    fn pages(installable: bool) -> Vec<SettingsPage> {
        settings_rows(installable, false)
            .iter()
            .map(|row| row.page)
            .collect()
    }

    #[test]
    fn settings_home_lists_each_page_once_in_order() {
        use SettingsPage::*;
        assert_eq!(
            pages(false),
            [Notifications, Appearance, Location, Quran, Account, About]
        );
        assert_eq!(
            pages(true),
            [
                Notifications,
                Appearance,
                Location,
                Quran,
                Install,
                Account,
                About
            ]
        );
        let with_import: Vec<SettingsPage> = settings_rows(true, true)
            .iter()
            .map(|row| row.page)
            .collect();
        assert_eq!(
            with_import,
            [
                Notifications,
                Appearance,
                Location,
                Quran,
                Import,
                Install,
                Account,
                About
            ]
        );
    }

    #[test]
    fn rows_are_grouped_app_then_account() {
        let groups: Vec<SettingsGroup> = settings_rows(true, true)
            .iter()
            .map(|row| row.group)
            .collect();
        let mut sorted = groups.clone();
        sorted.sort();
        assert_eq!(groups, sorted, "a group is split or out of order");
    }

    #[test]
    fn every_row_has_text_in_both_languages_and_its_own_icon() {
        let texts = Texts::load();
        let rows = settings_rows(true, true);
        for (index, row) in rows.iter().enumerate() {
            for key in [row.title, row.summary, row.group.label()] {
                for language in [Language::Arabic, Language::English] {
                    assert_ne!(
                        texts.get(language, key, &[]),
                        key,
                        "{key} missing in {language:?}"
                    );
                }
            }
            assert!(
                rows[..index].iter().all(|other| other.icon != row.icon),
                "{} repeats an icon",
                row.title
            );
        }
        for language in [Language::Arabic, Language::English] {
            let keys = ["settings-page-back".to_owned()]
                .into_iter()
                .chain(
                    werdy_store::Palette::ALL
                        .iter()
                        .map(|&palette| super::palette_label(palette)),
                )
                .chain(werdy_store::Theme::ALL.map(super::theme_label));
            for key in keys {
                let key = key.as_str();
                assert_ne!(
                    texts.get(language, key, &[]),
                    key,
                    "{key} missing in {language:?}"
                );
            }
        }
    }
}

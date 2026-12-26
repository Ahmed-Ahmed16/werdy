//! Screen components. They show what the app state returns and send taps
//! back to it; they hold no scoring.

mod account;
mod adhkar;
mod back;
mod badges;
mod cohort;
mod cohort_live;
mod context;
mod deeds;
mod first_run;
mod flag_warnings;
mod header;
pub(crate) mod icons;
mod import;
#[cfg(any(test, target_arch = "wasm32"))]
mod install;
mod logged_on_time;
mod marks;
mod modal_sheet;
mod note;
mod note_prompt;
mod prayer_icon;
mod quran;
mod rail;
#[cfg(target_arch = "wasm32")]
mod reminder_card;
#[cfg(any(test, target_arch = "wasm32"))]
mod reminder_open;
#[cfg(any(test, target_os = "android", target_arch = "wasm32"))]
mod reminders;
mod reports;
mod settings;
mod sharing;
mod sheet;
#[cfg(test)]
mod start_timing;
mod streak;
mod summary;
mod support;
mod surface;
mod today_quran;
mod tracker;
#[cfg(any(test, target_arch = "wasm32"))]
mod update;

use std::{collections::BTreeSet, rc::Rc};

use dioxus::prelude::*;
use werdy_store::{Palette, Store, Theme};

use crate::account::AccountStore;
use crate::i18n::{Language, Texts};
use crate::state::{AppState, SaveStatus, Screen};
use crate::{demo, platform, starter};

const TOKENS_CSS: Asset = asset!(
    "/assets/tokens.css",
    AssetOptions::css().with_static_head(true)
);
const APP_CSS: Asset = asset!(
    "/assets/app.css",
    AssetOptions::css().with_static_head(true)
);
/// The Android start page, linking the bundled stylesheets.
#[cfg(feature = "mobile")]
pub fn native_start_page() -> String {
    crate::native_index::page(&TOKENS_CSS.to_string(), &APP_CSS.to_string())
}

// Keep local font files in the asset bundle for offline web and Android builds.
#[used]
pub(crate) static FONT_FILES: Asset = asset!("/assets/fonts", AssetOptions::folder());

fn demo_today() -> Result<werdy_core::WerdyDay, String> {
    let settings = demo::demo_settings().map_err(|error| error.to_string())?;
    platform::today_with_settings(&settings).map_err(|error| error.to_string())
}

fn start_app_state(mode: platform::DataMode, store: &AccountStore) -> Result<AppState, String> {
    let today = if mode == platform::DataMode::Demo {
        demo_today()?
    } else {
        platform::today().map_err(|error| error.to_string())?
    };
    let seed_failed = mode == platform::DataMode::Demo
        && !matches!(store.load(), Ok(Some(_)))
        && demo::demo_records(today)
            .and_then(|mut demo_data| {
                demo_data.setup.demo_generation = Some(platform::demo_generation());
                store.save(&demo_data).map_err(Into::into)
            })
            .is_err();
    let mut state = AppState::start(store, today, starter::slot_order());
    // A share link opens the Support tab, where the Follow sheet waits with
    // the code filled in (#90).
    if mode == platform::DataMode::Normal
        && state.screen == Screen::Sheet
        && sharing::shared_code().is_some()
    {
        state.show_screen(Screen::Support);
    }
    if let Ok(day) = platform::today_with_settings(&state.data.settings) {
        state.update_today(day);
    }
    if seed_failed {
        state.save_status = SaveStatus::SaveFailed;
    }
    if mode == platform::DataMode::Normal && store.account.borrow().session.is_none() {
        let held = BTreeSet::new();
        state.move_level_deeds_to_groups(store, &held);
        state.apply_friday_jumuah_on_open(store, &held);
    }
    state.show_welcome_on_open(store);
    state.settle_badges_on_open(store);
    if mode == platform::DataMode::Normal {
        state.show_whats_new_on_open(store);
    }
    Ok(state)
}

fn reset_demo(
    store: &dyn werdy_store::Store,
    reading: &werdy_store::AdhkarPhone,
) -> Result<AppState, String> {
    let today = demo_today()?;
    let mut records = demo::demo_records(today).map_err(|error| error.to_string())?;
    records.setup.demo_generation = Some(platform::demo_generation());
    // A fresh demo opens calmly, as a cold start does. The badges are
    // settled on the seed first, so one write saves the seed and its
    // baseline together.
    let scratch = werdy_store::MemoryStore::default();
    scratch.save(&records).map_err(|error| error.to_string())?;
    let mut settled = AppState::start(&scratch, today, starter::slot_order());
    settled.settle_badges_on_open(&scratch);
    records.seen.celebrated_badges = settled.data.seen.celebrated_badges.clone();
    store.save(&records).map_err(|error| error.to_string())?;
    let mut fresh = AppState::start(store, today, starter::slot_order());
    // The demo's adhkar counts go with its records, and only once the seed
    // is saved, so a refused reset keeps both.
    if reading.clear().is_err() {
        fresh.save_status = SaveStatus::SaveFailed;
    }
    Ok(fresh)
}

/// The canvas colour of a palette, as `(light, dark)`.
fn theme_color_pair(palette: Palette) -> (&'static str, &'static str) {
    palette.spec().background
}

fn theme_colors(theme: Theme, palette: Palette) -> (&'static str, &'static str) {
    let (light, dark) = theme_color_pair(palette);
    match theme {
        Theme::Light => (light, light),
        Theme::Dark => (dark, dark),
        Theme::System => (light, dark),
    }
}

fn sync_document_theme_script(theme: Theme, palette: Palette) -> String {
    let (light, dark) = theme_colors(theme, palette);
    theme_script(theme.code(), palette.code(), light, dark)
}

/// Quotes a value as a JavaScript string literal, so no value can end the
/// string early and run as code.
pub(crate) fn js_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into())
}

fn theme_script(theme: &str, palette: &str, light: &str, dark: &str) -> String {
    let (theme, palette, light, dark) = (
        js_string(theme),
        js_string(palette),
        js_string(light),
        js_string(dark),
    );
    format!(
        "Object.assign(document.documentElement.dataset, {{ theme: {theme}, palette: {palette} }});\
         if (window.werdySyncThemeColor) {{ window.werdySyncThemeColor({theme}, {palette}); }} else {{\
         document.querySelector('meta[name=\"theme-color\"][media=\"(prefers-color-scheme: light)\"]')?.setAttribute('content', {light});\
         document.querySelector('meta[name=\"theme-color\"][media=\"(prefers-color-scheme: dark)\"]')?.setAttribute('content', {dark});\
         }}"
    )
}

/// Saves the chosen palette where the service worker reads it, so a prayer
/// reminder on the web shows that palette's sky picture. The cache and file
/// names match `LOOK_CACHE` and `lookUrl` in scripts/service-worker.template.js.
#[cfg(any(test, target_arch = "wasm32"))]
fn worker_look_script(palette: &str) -> String {
    let look = js_string(&serde_json::json!({ "palette": palette }).to_string());
    format!(
        "if (navigator.serviceWorker && self.caches) {{\
         navigator.serviceWorker.ready.then((registration) => caches.open('werdy.look').then((cache) =>\
         cache.put(new URL('look.json', registration.scope).href, new Response({look},\
         {{ headers: {{ 'content-type': 'application/json' }} }})))).catch(() => {{}});\
         }}"
    )
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use werdy_core::{CategoryKey, Deed, DeedId, DeedRule, Mark, Schedule, SlotKey};
    use werdy_store::{AdhkarPhone, MemoryStore, MemoryText, Store};

    use super::{
        demo_today, reset_demo, start_app_state, sync_document_theme_script, theme_color_pair,
        theme_colors, theme_script, worker_look_script,
    };
    use crate::account::{AccountStore, storage::MemoryVault};
    use crate::platform::DataMode;
    use crate::state::Tap;

    fn demo_store() -> AccountStore {
        AccountStore::open(
            Rc::new(MemoryStore::default()),
            Rc::new(MemoryVault::default()),
            false,
        )
    }

    /// A saved sheet that counts how often it is read and written.
    #[derive(Default)]
    struct CountingStore {
        inner: MemoryStore,
        loads: std::cell::Cell<u32>,
        saves: std::cell::Cell<u32>,
    }

    impl Store for CountingStore {
        fn load(&self) -> Result<Option<werdy_store::OwnerData>, werdy_store::StoreError> {
            self.loads.set(self.loads.get() + 1);
            self.inner.load()
        }

        fn save(&self, data: &werdy_store::OwnerData) -> Result<(), werdy_store::StoreError> {
            self.saves.set(self.saves.get() + 1);
            self.inner.save(data)
        }
    }

    /// A signed out sheet as a normal day finds it: set up, badges settled,
    /// this version seen and today's welcome shown.
    fn settled_sheet(
        today: werdy_core::WerdyDay,
    ) -> Result<werdy_store::OwnerData, Box<dyn std::error::Error>> {
        let start = today.previous()?;
        let mut records = werdy_store::OwnerData {
            seen: werdy_store::SeenState {
                last_welcome_day: Some(today),
                last_seen_version: Some(crate::whats_new::CURRENT_VERSION.to_owned()),
                celebrated_badges: Some(std::collections::BTreeSet::new()),
                ..Default::default()
            },
            setup: werdy_store::SetupState {
                first_run_complete: true,
                ..Default::default()
            },
            deeds: vec![Deed::new(
                DeedId(1),
                start,
                DeedRule {
                    schedule: Schedule::EveryDay,
                    target: None,
                    category: CategoryKey::new("quran"),
                    slot: SlotKey::new("any_time"),
                },
            )],
            last_deed_id: 1,
            ..Default::default()
        };
        records.set_mark(
            DeedId(1),
            start,
            Some(werdy_core::MarkEntry::new(Mark::Done, start)),
            1,
        );
        Ok(records)
    }

    #[test]
    fn a_signed_out_cold_start_reads_the_saved_sheet_once() -> Result<(), Box<dyn std::error::Error>>
    {
        let records = settled_sheet(crate::platform::today()?)?;
        let saved = Rc::new(CountingStore::default());
        saved.inner.save(&records)?;
        let store = AccountStore::open(saved.clone(), Rc::new(MemoryVault::default()), true);

        let state = start_app_state(DataMode::Normal, &store)?;

        assert_eq!(state.data, records);
        assert_eq!(saved.loads.get(), 1);
        assert_eq!(saved.saves.get(), 0);
        Ok(())
    }

    #[test]
    fn opening_moves_legacy_level_deeds_only_for_local_owner_data()
    -> Result<(), Box<dyn std::error::Error>> {
        let start = crate::platform::today()?.previous()?;
        let records = werdy_store::OwnerData {
            setup: werdy_store::SetupState {
                starter_keys: [(DeedId(1), "lv_parents".into())].into(),
                ..Default::default()
            },
            deeds: vec![Deed::new(
                DeedId(1),
                start,
                DeedRule {
                    schedule: Schedule::EveryDay,
                    target: None,
                    category: CategoryKey::new("family"),
                    slot: SlotKey::new("any_time"),
                },
            )],
            last_deed_id: 1,
            names: [(
                DeedId(1),
                werdy_store::DeedName::Key("deed-lv-parents".into()),
            )]
            .into(),
            ..Default::default()
        };
        for (mode, signed_in, slot) in [
            (DataMode::Normal, true, "any_time"),
            (DataMode::Normal, false, "heart_and_character"),
            (DataMode::Demo, false, "any_time"),
        ] {
            let inner = Rc::new(MemoryStore::default());
            inner.save(&records)?;
            let store = AccountStore::open(
                inner,
                Rc::new(MemoryVault::default()),
                mode == DataMode::Normal,
            );
            if signed_in {
                store.sign_in(
                    werdy_sync::Session {
                        access_token: "access".into(),
                        refresh_token: "refresh".into(),
                        expires_at: 5000,
                        user_id: "00000000-0000-4000-8000-000000000023".into(),
                        email: None,
                    },
                    &records,
                )?;
            }
            let state = start_app_state(mode, &store)?;
            let saved = store.load()?.ok_or("missing saved records")?;
            assert_eq!(state.data.deeds, saved.deeds);
            let rule = saved.deeds[0].rule_on(state.today).ok_or("missing rule")?;
            assert_eq!(rule.slot.0, slot);
        }
        Ok(())
    }

    #[test]
    fn demo_never_shows_or_records_whats_new() -> Result<(), Box<dyn std::error::Error>> {
        let store = demo_store();
        let state = start_app_state(DataMode::Demo, &store)?;
        assert!(state.whats_new.is_empty());
        assert_eq!(
            store
                .load()?
                .ok_or("missing records")?
                .seen
                .last_seen_version,
            None
        );
        Ok(())
    }
    #[test]
    fn reset_demo_replaces_stale_tabs_without_restoring_marks_or_deleted_deeds()
    -> Result<(), Box<dyn std::error::Error>> {
        let store = demo_store();
        let mut first = start_app_state(DataMode::Demo, &store)?;
        let mut second = start_app_state(DataMode::Demo, &store)?;
        assert!(second.data == first.data);
        let marked = first.data.deeds[0].id;
        let deleted = first.data.deeds[1].id;
        first.tap(marked, Tap::Done);
        first.delete_deed_confirmed(deleted, true)?;
        first.save_to(&store);
        assert_eq!(first.mark(marked), Some(Mark::Done));

        second = reset_demo(&store, &demo_reading())?;
        let fresh = store.load()?.ok_or("missing demo records")?;
        first.reload_from(&store);
        second.reload_from(&store);

        assert!(first.data == fresh, "stale tab kept old demo data");
        assert!(second.data == fresh, "reset tab changed fresh demo data");
        assert!(
            store.load()?.as_ref() == Some(&fresh),
            "store changed after reload"
        );
        assert_eq!(first.mark(marked), None);
        assert!(fresh.deeds.iter().any(|deed| deed.id == deleted));
        Ok(())
    }

    #[test]
    fn a_reset_demo_opens_calmly_like_a_cold_start() -> Result<(), Box<dyn std::error::Error>> {
        let store = demo_store();
        let fresh = reset_demo(&store, &demo_reading())?;
        assert!(
            fresh.data.seen.celebrated_badges.is_some(),
            "badges settled"
        );
        assert_eq!(fresh.badge_moment(), None);
        assert_eq!(
            store.load()?.and_then(|data| data.seen.celebrated_badges),
            fresh.data.seen.celebrated_badges,
            "the settled list is saved"
        );
        Ok(())
    }

    fn demo_reading() -> AdhkarPhone {
        AdhkarPhone::new(Rc::new(MemoryText::default()))
    }

    #[test]
    fn a_reset_demo_also_forgets_the_demo_counts() -> Result<(), Box<dyn std::error::Error>> {
        let reading = demo_reading();
        let today = demo_today()?;
        reading
            .update(today, |record| record.prefs.text_step = Some(4))
            .1?;
        reset_demo(&demo_store(), &reading)?;
        assert_eq!(reading.load(today).prefs.text_step, None);
        Ok(())
    }

    /// A store that takes a set number of writes and refuses the rest.
    struct RefusingStore {
        inner: AccountStore,
        writes_left: std::cell::Cell<usize>,
    }

    impl werdy_store::Store for RefusingStore {
        fn load(&self) -> Result<Option<werdy_store::OwnerData>, werdy_store::StoreError> {
            self.inner.load()
        }

        fn save(&self, data: &werdy_store::OwnerData) -> Result<(), werdy_store::StoreError> {
            let left = self.writes_left.get();
            if left == 0 {
                return Err(werdy_store::StoreError::Backend("full".to_owned()));
            }
            self.writes_left.set(left - 1);
            self.inner.save(data)
        }
    }

    #[test]
    fn a_reset_demo_saves_its_seed_and_badge_baseline_in_one_write()
    -> Result<(), Box<dyn std::error::Error>> {
        let store = RefusingStore {
            inner: demo_store(),
            writes_left: std::cell::Cell::new(1),
        };
        let fresh = reset_demo(&store, &demo_reading())?;
        let saved = store.load()?.ok_or("missing demo records")?;
        assert!(saved.seen.celebrated_badges.is_some(), "baseline saved");
        assert_eq!(
            saved.seen.celebrated_badges,
            fresh.data.seen.celebrated_badges
        );
        assert_eq!(
            saved.setup.demo_generation,
            fresh.data.setup.demo_generation
        );
        Ok(())
    }

    #[test]
    fn a_refused_reset_leaves_the_old_demo_in_storage() -> Result<(), Box<dyn std::error::Error>> {
        let store = RefusingStore {
            inner: demo_store(),
            writes_left: std::cell::Cell::new(usize::MAX),
        };
        let mut old = start_app_state(DataMode::Demo, &store.inner)?;
        let deed = old.data.deeds[0].id;
        old.tap(deed, Tap::Done);
        old.save_to(&store);
        let before = store.load()?;
        let reading = demo_reading();
        let today = demo_today()?;
        let (counted, saved) = reading.update(today, |record| {
            record.prefs.text_step = Some(4);
            let list = record.lists.entry("morning".into()).or_default();
            list.tap(&[dhikr()], "a");
        });
        saved?;

        store.writes_left.set(0);
        assert!(reset_demo(&store, &reading).is_err());
        assert!(store.load()? == before, "the old demo stays");
        assert!(reading.load(today) == counted, "the old counts stay");
        Ok(())
    }

    fn dhikr() -> werdy_core::ListDhikr {
        werdy_core::ListDhikr {
            key: "a".into(),
            target: 3,
            required: true,
            open: false,
        }
    }

    #[test]
    fn stale_demo_save_after_reset_keeps_fresh_seed() -> Result<(), Box<dyn std::error::Error>> {
        let store = demo_store();
        let mut stale = start_app_state(DataMode::Demo, &store)?;
        let deed_id = stale.data.deeds[0].id;
        stale.tap(deed_id, Tap::Done);
        stale.save_to(&store);

        let fresh = reset_demo(&store, &demo_reading())?;
        stale.save_to(&store);

        assert!(stale.data == fresh.data, "stale save kept old demo data");
        assert!(
            store.load()?.as_ref() == Some(&fresh.data),
            "stale save changed demo store"
        );
        assert_eq!(stale.mark(deed_id), None);
        Ok(())
    }
    #[test]
    #[allow(clippy::unwrap_used)]
    fn notifications_show_each_prayer_once_with_its_saved_delay() {
        use dioxus::prelude::*;
        use werdy_core::SlotKey;
        use werdy_store::{PrayerDelay, SlotReminder};

        fn rows() -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let store = use_hook(|| Rc::new(demo_store()));
            let state = use_signal(|| {
                let mut app = start_app_state(DataMode::Normal, &store).unwrap();
                app.data.settings.language = "en".into();
                app.data.settings.digits = werdy_store::Digits::Western;
                app.data.settings.reminders.slots.clear();
                app.set_slot_reminder(
                    SlotKey::new("fajr"),
                    Some(SlotReminder::Prayer {
                        offset_minutes: PrayerDelay::try_from(45).unwrap(),
                    }),
                );
                app
            });
            let store = use_signal(|| store as Rc<dyn werdy_store::Store>);
            use_context_provider(|| state);
            use_context_provider(|| super::context::Actions::new(state, store));
            rsx! { super::reminders::PrayerReminderRows {} }
        }

        let mut dom = VirtualDom::new(rows);
        let edits = dom.rebuild_to_vec();
        let labels: Vec<_> = edits
            .edits
            .iter()
            .filter_map(|edit| match edit {
                dioxus::dioxus_core::Mutation::CreateTextNode { value, .. } => Some(value.as_str()),
                _ => None,
            })
            .collect();
        let texts = crate::i18n::Texts::load();
        for prayer in ["fajr", "dhuhr", "asr", "maghrib", "isha"] {
            let label = texts.get(
                crate::i18n::Language::English,
                &format!("slot-{prayer}"),
                &[],
            );
            assert_eq!(labels.iter().filter(|text| **text == label).count(), 1);
        }
        for minutes in [0, 5, 10, 15, 30, 45] {
            let label = texts.get_with_digits(
                crate::i18n::Language::English,
                werdy_store::Digits::Western,
                "reminders-delay-minutes",
                &[(
                    "minutes",
                    fluent_bundle::FluentValue::from(i64::from(minutes)),
                )],
            );
            assert!(
                labels.contains(&label.as_str()),
                "missing delay {minutes}: {labels:?}"
            );
        }
    }
    thread_local! {
        /// Location saved, Isha reminder on, streak reminder chosen.
        static STREAK_ROW_CASE: std::cell::Cell<(bool, bool, bool)> =
            const { std::cell::Cell::new((true, true, true)) };
    }

    #[allow(clippy::unwrap_used)]
    fn streak_reminder_row_texts(location: bool, isha: bool, chosen: bool) -> Vec<String> {
        use dioxus::prelude::*;
        use werdy_core::SlotKey;
        use werdy_store::{PrayerDelay, SlotReminder};

        fn rows() -> Element {
            let (location, isha, chosen) = STREAK_ROW_CASE.with(std::cell::Cell::get);
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let store = use_hook(|| Rc::new(demo_store()));
            let state = use_signal(|| {
                let mut app = start_app_state(DataMode::Normal, &store).unwrap();
                app.data.settings.language = "en".into();
                app.data.settings.show_streak = true;
                app.data.settings.reminders.slots.clear();
                app.data.settings.location = if location {
                    werdy_store::Location::new(
                        Some("cairo".to_owned()),
                        Some("EG".to_owned()),
                        30.04,
                        31.24,
                    )
                } else {
                    None
                };
                if isha {
                    app.set_slot_reminder(
                        SlotKey::new("isha"),
                        Some(SlotReminder::Prayer {
                            offset_minutes: PrayerDelay::try_from(10).unwrap(),
                        }),
                    );
                }
                app.set_streak_reminder(chosen);
                app
            });
            let store = use_signal(|| store as Rc<dyn werdy_store::Store>);
            use_context_provider(|| state);
            use_context_provider(|| super::context::Actions::new(state, store));
            rsx! { super::reminders::PrayerReminderRows {} }
        }

        STREAK_ROW_CASE.with(|case| case.set((location, isha, chosen)));
        let mut dom = VirtualDom::new(rows);
        let edits = dom.rebuild_to_vec();
        edits
            .edits
            .iter()
            .filter_map(|edit| match edit {
                dioxus::dioxus_core::Mutation::CreateTextNode { value, .. } => Some(value.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_streak_reminder_row_says_what_it_waits_for() {
        let texts = crate::i18n::Texts::load();
        let word = |key| texts.get(crate::i18n::Language::English, key, &[]);
        let waiting = ["reminders-waiting-location", "reminders-waiting-isha"];
        let count = |shown: &[String], key| shown.iter().filter(|text| **text == word(key)).count();
        for ((location, isha, chosen), expected) in [
            ((false, true, true), Some("reminders-waiting-location")),
            ((false, false, true), Some("reminders-waiting-isha")),
            ((true, false, true), Some("reminders-waiting-isha")),
            ((true, true, true), Some("reminders-on")),
            ((true, true, false), None),
            ((true, false, false), None),
            ((false, true, false), None),
        ] {
            let shown = streak_reminder_row_texts(location, isha, chosen);
            for key in waiting.iter().chain(&["reminders-on"]) {
                let want = usize::from(expected == Some(*key));
                assert_eq!(
                    count(&shown, key),
                    want,
                    "{key} for {location} {isha} {chosen}"
                );
            }
            // The other prayer rows say Off for themselves; the streak row
            // adds one more Off exactly when the owner turned it off.
            let chosen_twin = streak_reminder_row_texts(location, isha, true);
            assert_eq!(
                count(&shown, "reminders-off"),
                count(&chosen_twin, "reminders-off") + usize::from(!chosen),
            );
        }
    }

    /// Each `button` or `input` tag in `html` that has no class, leaving out
    /// check boxes and radio buttons, which keep the browser's own look.
    fn unstyled_controls(html: &str) -> Vec<String> {
        let mut bare = Vec::new();
        for tag in ["<button", "<input"] {
            for (start, _) in html.match_indices(tag) {
                let head = html[start..].split('>').next().unwrap_or_default();
                let choice = head.contains("type=\"checkbox\"") || head.contains("type=\"radio\"");
                if !choice && !head.contains(" class=") {
                    bare.push(head.to_owned());
                }
            }
        }
        bare
    }

    #[test]
    fn the_unstyled_control_check_skips_classes_and_choices() {
        let html = concat!(
            "<button class=\"a\">x</button><button>y</button>",
            "<input type=\"radio\"/><input type=\"text\"/><input class=\"b\"/>",
        );
        assert_eq!(
            unstyled_controls(html),
            ["<button", "<input type=\"text\"/"]
        );
    }

    /// A button or text field with no class falls back to the browser's plain
    /// look, which read as broken on the settings screen. This renders every
    /// settings page and the Support tab, signed out and in the demo.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn every_settings_button_and_text_field_has_a_style_class() {
        use dioxus::prelude::*;

        use crate::state::{Screen, SettingsPage};

        thread_local! {
            static SCREEN: std::cell::Cell<Screen> = const { std::cell::Cell::new(Screen::Settings) };
        }

        #[component]
        fn ShellHarness(mode: DataMode) -> Element {
            let texts = use_hook(|| Rc::new(crate::i18n::Texts::load()));
            use_context_provider(|| texts);
            let account = use_hook(|| Rc::new(demo_store()));
            use_context_provider(|| crate::account::runtime::AccountHandle(account.clone()));
            let initial = use_hook(|| {
                let mut state = start_app_state(mode, &account).unwrap();
                state.data.settings.language = "en".into();
                state.screen = SCREEN.with(std::cell::Cell::get);
                state
            });
            let store: Rc<dyn werdy_store::Store> = account;
            rsx! { super::Shell { initial, store: super::StoreHandle(store), mode } }
        }

        fn rows() -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let store = use_hook(|| Rc::new(demo_store()));
            let state = use_signal(|| {
                let mut app = start_app_state(DataMode::Normal, &store).unwrap();
                app.data.settings.language = "en".into();
                app.data.settings.show_streak = true;
                app
            });
            let store = use_signal(|| store as Rc<dyn werdy_store::Store>);
            use_context_provider(|| state);
            use_context_provider(|| super::context::Actions::new(state, store));
            rsx! { super::reminders::PrayerReminderRows {} }
        }

        let mut screens = vec![Screen::Settings, Screen::Support];
        screens.extend(
            super::settings::settings_rows(true, true)
                .iter()
                .map(|row| Screen::SettingsPage(row.page)),
        );
        assert!(screens.contains(&Screen::SettingsPage(SettingsPage::Account)));
        let mut bare = Vec::new();
        let mut controls = 0;
        for mode in [DataMode::Normal, DataMode::Demo] {
            for &screen in &screens {
                SCREEN.with(|cell| cell.set(screen));
                let mut dom = VirtualDom::new_with_props(ShellHarness, ShellHarnessProps { mode });
                dom.rebuild_in_place();
                let html = dioxus_ssr::render(&dom);
                // The Quran page has its own frame.
                let framed = html.contains("settings-screen") || html.contains("quran-screen");
                assert!(framed, "{screen:?}: {html}");
                controls += html.matches("<button").count() + html.matches("<input").count();
                bare.extend(
                    unstyled_controls(&html)
                        .into_iter()
                        .map(|head| format!("{mode:?} {screen:?}: {head}")),
                );
            }
        }
        let mut dom = VirtualDom::new(rows);
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("reminder-switch"), "{html}");
        bare.extend(unstyled_controls(&html));
        assert!(controls > 40, "only {controls} controls rendered");
        assert!(bare.is_empty(), "unstyled elements:\n{}", bare.join("\n"));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn notifications_page_mounts_with_real_and_demo_contexts() {
        use dioxus::prelude::*;
        #[component]
        fn ShellHarness(mode: DataMode) -> Element {
            let texts = use_hook(|| Rc::new(crate::i18n::Texts::load()));
            use_context_provider(|| texts);
            let account = use_hook(|| Rc::new(demo_store()));
            use_context_provider(|| crate::account::runtime::AccountHandle(account.clone()));
            let initial = use_hook(|| {
                let mut state = start_app_state(mode, &account).unwrap();
                state.screen =
                    crate::state::Screen::SettingsPage(crate::state::SettingsPage::Notifications);
                state
            });
            let store: Rc<dyn werdy_store::Store> = account;
            rsx! { super::Shell { initial, store: super::StoreHandle(store), mode } }
        }
        let expected = crate::i18n::Texts::load().get(
            crate::i18n::Language::Arabic,
            "settings-notifications",
            &[],
        );
        for mode in [DataMode::Normal, DataMode::Demo] {
            let mut dom = VirtualDom::new_with_props(ShellHarness, ShellHarnessProps { mode });
            let mutations = dom.rebuild_to_vec();
            assert!(mutations.edits.iter().any(|edit| matches!(edit, dioxus::dioxus_core::Mutation::CreateTextNode { value, .. } if value == &expected)), "the Notifications page did not mount in {mode:?}");
        }
    }
    /// An account from before 0.9.5, with whole numbers, opens with nothing
    /// lost: both pages can be reached and Today asks nothing.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn an_account_with_records_opens_unchanged_with_both_pages() {
        use dioxus::prelude::*;
        #[component]
        fn ShellHarness() -> Element {
            let texts = use_hook(|| Rc::new(crate::i18n::Texts::load()));
            use_context_provider(|| texts);
            let account = use_hook(|| {
                let store = demo_store();
                let today = demo_today().unwrap();
                let mut saved = werdy_store::OwnerData {
                    setup: werdy_store::SetupState {
                        first_run_complete: true,
                        ..Default::default()
                    },
                    seen: werdy_store::SeenState {
                        last_seen_version: Some("0.9.0".to_owned()),
                        ..Default::default()
                    },
                    ..Default::default()
                };
                saved.settings.language = "en".into();
                let catalog = crate::editor_data::catalog().unwrap();
                for key in ["morning_adhkar", "quran_memorising"] {
                    let mut rule = crate::starter::rule(catalog.deed(key).unwrap()).unwrap();
                    // One slot, so no row is folded away at any hour.
                    rule.slot = werdy_core::SlotKey::new("morning");
                    let id = saved.next_deed_id();
                    saved.last_deed_id = id.0;
                    saved.deeds.push(werdy_core::Deed::new(id, today, rule));
                    saved.names.insert(
                        id,
                        werdy_store::DeedName::Key(catalog.deed(key).unwrap().name.clone()),
                    );
                    saved.setup.starter_keys.insert(id, key.into());
                }
                let id = saved.deeds[1].id;
                let count = werdy_core::Mark::Count(werdy_core::Amount::whole(5));
                let entry = werdy_core::MarkEntry::new(count, today);
                saved.set_mark(id, today, Some(entry), 1);
                store.save(&saved).unwrap();
                Rc::new(store)
            });
            use_context_provider(|| crate::account::runtime::AccountHandle(account.clone()));
            let initial = use_hook(|| {
                let saved = account.load().unwrap().unwrap();
                let state = start_app_state(DataMode::Normal, &account).unwrap();
                assert!(state.data.deeds == saved.deeds, "the deeds changed");
                assert!(state.data.marks == saved.marks, "the marks changed");
                state
            });
            let store: Rc<dyn werdy_store::Store> = account;
            rsx! { super::Shell { initial, store: super::StoreHandle(store), mode: DataMode::Normal } }
        }
        let mut dom = VirtualDom::new(ShellHarness);
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);
        for shown in [
            "adhkar-card",
            "class=\"adhkar-open\"",
            "class=\"quran-open\"",
        ] {
            assert!(html.contains(shown), "{shown}: {html}");
        }
        // The Quran question waits on its page, and its card until it is used.
        for hidden in ["quran-before", "class=\"quran-card\"", "demo-banner"] {
            assert!(!html.contains(hidden), "{hidden}: {html}");
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn support_tab_mounts_with_real_and_demo_contexts() {
        use dioxus::prelude::*;
        #[component]
        fn ShellHarness(mode: DataMode) -> Element {
            let texts = use_hook(|| Rc::new(crate::i18n::Texts::load()));
            use_context_provider(|| texts);
            let account = use_hook(|| Rc::new(demo_store()));
            use_context_provider(|| crate::account::runtime::AccountHandle(account.clone()));
            let initial = use_hook(|| {
                let mut state = start_app_state(mode, &account).unwrap();
                state.screen = crate::state::Screen::Support;
                state
            });
            let store: Rc<dyn werdy_store::Store> = account;
            rsx! { super::Shell { initial, store: super::StoreHandle(store), mode } }
        }
        let texts = crate::i18n::Texts::load();
        let expected = |key: &str| texts.get(crate::i18n::Language::Arabic, key, &[]);
        for mode in [DataMode::Normal, DataMode::Demo] {
            let mut dom = VirtualDom::new_with_props(ShellHarness, ShellHarnessProps { mode });
            let mutations = dom.rebuild_to_vec();
            assert!(mutations.edits.iter().any(|edit| matches!(edit, dioxus::dioxus_core::Mutation::CreateTextNode { value, .. } if value == &expected(match mode { DataMode::Normal => "support-signed-out-title", DataMode::Demo => "support-tab-i-follow" }))), "the Support tab did not mount in {mode:?}");
        }
    }

    #[test]
    fn theme_color_sync_covers_every_palette_and_manual_theme() {
        use werdy_store::Theme;

        let tokens = include_str!("../../assets/tokens.css");
        let index_html = include_str!("../../index.html");
        assert!(index_html.contains("window.werdySyncThemeColor"));
        assert!(index_html.contains(&format!(
            "window.werdyDefaultPalette = \"{}\";",
            werdy_store::Palette::default().code()
        )));
        for &palette in werdy_store::Palette::ALL {
            let code = palette.code();
            let (light, dark) = theme_color_pair(palette);
            assert!(
                tokens.contains(&format!(
                    "[data-palette=\"{code}\"] {{\n  --bg: {light};\n  --dark-bg: {dark};\n"
                )),
                "tokens.css has no canvas {light} / {dark} for {code}"
            );
            assert!(
                index_html.contains(&format!("{code}: [\"{light}\", \"{dark}\"],")),
                "index.html map misses {code}"
            );
            assert!(
                index_html.contains(&format!(
                    "html[data-palette=\"{code}\"] {{ --start-light: {light}; --start-dark: {dark}; }}"
                )),
                "index.html start colours miss {code}"
            );
            assert_eq!(theme_colors(Theme::System, palette), (light, dark));
            assert_eq!(theme_colors(Theme::Light, palette), (light, light));
            assert_eq!(theme_colors(Theme::Dark, palette), (dark, dark));
            let script = sync_document_theme_script(Theme::Dark, palette);
            assert!(script.contains(&format!("window.werdySyncThemeColor(\"dark\", \"{code}\")")));
            assert!(script.contains(dark));
        }
    }

    /// Runs a script in node and returns what it printed. Without node it
    /// returns None and says so, except in CI, where node must be there.
    fn run_node(script: &str) -> Option<String> {
        let Ok(output) = std::process::Command::new("node")
            .arg("-e")
            .arg(script)
            .output()
        else {
            assert!(std::env::var_os("CI").is_none(), "node is missing in CI");
            eprintln!("skipped: node is not installed");
            return None;
        };
        assert!(
            output.status.success(),
            "node failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    const HOSTILE: &str = "x'); globalThis.ran = true; ('\"\\\n</script>";

    #[test]
    fn theme_script_keeps_every_value_inside_its_string() {
        let script = theme_script(HOSTILE, HOSTILE, HOSTILE, HOSTILE);
        let harness = format!(
            "const seen = [];\
             globalThis.document = {{ documentElement: {{ dataset: {{}} }}, querySelector: () => ({{ setAttribute: (_, v) => seen.push(v) }}) }};\
             globalThis.window = {{}};\
             {script}\n\
             seen.push(document.documentElement.dataset.theme, document.documentElement.dataset.palette);\
             console.log(JSON.stringify({{ ran: globalThis.ran === true, seen }}));"
        );
        let Some(out) = run_node(&harness) else {
            return;
        };
        let out: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(out["ran"], false, "a value ran as code");
        assert_eq!(
            out["seen"],
            serde_json::json!([HOSTILE, HOSTILE, HOSTILE, HOSTILE])
        );
    }

    #[test]
    fn worker_look_keeps_the_palette_inside_its_string() {
        let script = worker_look_script(HOSTILE);
        let harness = format!(
            "let body;\
             globalThis.self = {{ caches: true }};\
             Object.defineProperty(globalThis, 'navigator', {{ value: {{ serviceWorker: {{ ready: {{ then: (f) => f({{ scope: 'https://x/' }}) }} }} }} }});\
             globalThis.caches = {{ open: () => ({{ then: (f) => {{ f({{ put: (_, r) => {{ body = r; }} }}); return {{ catch() {{}} }}; }} }}) }};\
             globalThis.Response = class {{ constructor(b) {{ this.b = b; }} }};\
             {script}\n\
             console.log(JSON.stringify({{ ran: globalThis.ran === true, palette: JSON.parse(body.b).palette }}));"
        );
        let Some(out) = run_node(&harness) else {
            return;
        };
        let out: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(out["ran"], false, "the palette ran as code");
        assert_eq!(out["palette"], HOSTILE);
    }

    #[test]
    fn worker_look_uses_the_cache_the_service_worker_reads() {
        let worker = include_str!("../../../../scripts/service-worker.template.js");
        assert!(worker.contains(r#"const LOOK_CACHE = "werdy.look";"#));
        assert!(worker.contains(r#"new URL("look.json""#));
        for palette in ["gold", "fajr", "green", "cream", "sky", "gray"] {
            let script = worker_look_script(palette);
            assert!(script.contains("caches.open('werdy.look')"));
            assert!(script.contains("new URL('look.json', registration.scope)"));
            assert!(script.contains(&format!(r#"new Response("{{\"palette\":\"{palette}\"}}""#)));
        }
    }
}

/// Root component: loads texts and data, then shows the shell.
#[component]
pub fn App() -> Element {
    let texts = use_hook(|| Rc::new(Texts::load()));
    #[cfg(target_arch = "wasm32")]
    let mode = {
        let (mode, target) = use_hook(platform::startup_route);
        reminder_open::provide_reminder_target(target);
        use_context_provider(|| mode)
    };
    #[cfg(not(target_arch = "wasm32"))]
    let mode = use_hook(platform::data_mode);
    let account_store = use_hook(|| {
        let raw = platform::open_store(mode);
        let vault = crate::account::storage::open()
            .unwrap_or_else(|_| Rc::new(crate::account::storage::UnavailableVault));
        Rc::new(AccountStore::open(
            raw,
            vault,
            mode == platform::DataMode::Normal,
        ))
    });
    use_context_provider(|| crate::account::runtime::AccountHandle(account_store.clone()));
    let account_enabled = account_store.enabled;
    let initial = use_hook(|| {
        start_app_state(mode, account_store.as_ref()).map(|mut state| {
            if !account_enabled && state.screen == Screen::FirstRunWatcher {
                state.continue_first_run_watcher();
            }
            state
        })
    });
    let store: Rc<dyn Store> = account_store;
    use_context_provider(|| texts.clone());

    rsx! {
        document::Title { "werdy" }
        // The web build puts these links in index.html before the first paint.
        if !cfg!(target_arch = "wasm32") {
            document::Stylesheet { href: TOKENS_CSS }
            document::Stylesheet { href: APP_CSS }
        }
        match initial {
            Ok(initial) => rsx! { Shell { initial, store: StoreHandle(store), mode } },
            Err(_) => rsx! {
                p { class: "fatal", dir: "rtl", lang: "ar",
                    {texts.get(Language::Arabic, "app-date-failed", &[])}
                }
            },
        }
    }
}

/// The install banner exists only on the web.
fn install_banner() -> Element {
    #[cfg(target_arch = "wasm32")]
    {
        rsx! { install::InstallBanner {} }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        rsx! {}
    }
}

/// The web update reload toast exists only on the web.
fn update_toast() -> Element {
    #[cfg(target_arch = "wasm32")]
    {
        rsx! { update::UpdateToast {} }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        rsx! {}
    }
}

/// Store wrapper so it can be a component prop. Two handles are equal when
/// they point at the same store.
#[derive(Clone)]
pub struct StoreHandle(Rc<dyn werdy_store::Store>);

impl PartialEq for StoreHandle {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// Page frame: side rail, header, status, sheet and today card.
#[component]
fn Shell(initial: AppState, store: StoreHandle, mode: platform::DataMode) -> Element {
    let mut state = use_signal(|| initial);
    crate::account::runtime::use_background(state);
    use_hook(move || {
        let app = state.read();
        if app.save_status != SaveStatus::LoadFailed {
            platform::reschedule_reminders(&app.data);
        }
    });
    let mut wide_layout = use_signal(platform::wide_layout);
    let mut clock_slot = use_signal(platform::local_slot);
    let mut last_screen = use_signal(|| state.read().screen);
    use_effect(move || {
        let screen = state.read().screen;
        if last_screen() != screen {
            last_screen.set(screen);
            platform::scroll_to_top();
        }
    });
    let mut note_open = use_signal(|| None::<note::NoteOpen>);
    use_context_provider(|| note_open);
    let store = use_signal(|| store.0);
    let _watch = use_hook(move || {
        Rc::new(platform::watch_changes(
            mode,
            move || {
                let slot = platform::local_slot();
                if *clock_slot.peek() != slot {
                    clock_slot.set(slot);
                }
                let settings = state.read().data.settings.clone();
                if let Ok(today) = platform::today_with_settings(&settings) {
                    let changed = state.read().today != today;
                    if changed {
                        state.write().update_today(today);
                        platform::reschedule_reminders(&state.read().data);
                    }
                }
            },
            move || {
                let saved = store.read().clone();
                state.write().reload_from_another_tab(saved.as_ref());
            },
            move || {
                let wide = platform::wide_layout();
                if wide_layout() != wide {
                    wide_layout.set(wide);
                }
            },
        ))
    });
    let actions = use_context_provider(|| context::Actions::new(state, store));
    use_context_provider(|| state);
    use_context_provider(|| clock_slot);
    #[cfg(target_arch = "wasm32")]
    reminders::provide_web_reminder_device();
    #[cfg(target_arch = "wasm32")]
    install::provide_banner();
    sheet::provide_fold_choices(state.peek().today);
    let cohort_version = use_signal(|| 0_u32);
    let account_status = use_context::<Signal<crate::account::runtime::AccountView>>();
    use_context_provider(|| {
        let app = state.peek();
        if mode == platform::DataMode::Demo {
            cohort::CohortHandle::new(
                crate::cohort::FakeCohorts::demo(app.today, app.data.settings.language == "en"),
                cohort_version,
            )
        } else {
            cohort::CohortHandle::real(cohort_version, account_status)
        }
    });
    use_context_provider(|| Signal::new(cohort::SupportUi::default()));
    use_context_provider(|| Signal::new(adhkar::AdhkarUi::default()));
    use_context_provider(|| Signal::new(quran::QuranUi::default()));
    // One record of counts for the card, the screen and the demo's Reset.
    let adhkar_phone = use_context_provider(|| {
        let text = platform::open_adhkar_store(mode);
        adhkar::AdhkarHandle(Rc::new(werdy_store::AdhkarPhone::new(text)))
    });
    let surface = surface::use_surface_provider();
    today_quran::use_today_quran_provider();
    // One owner for the badge moment: a replay from the vault, or a badge
    // just earned. A new badge waits while a replay is open.
    let replay = use_signal(|| None::<&'static str>);
    use_context_provider(|| badges::BadgeReplay(replay));
    badges::use_replay_closes_off_streak(replay, state);
    // The badge just earned, with the records it belongs to, so an account
    // switch never shows one account's moment to another.
    let mut fresh_badge = use_signal(|| None::<(u64, &'static str)>);
    use_effect(move || {
        // Turning the streak off, here or in another tab, closes any open
        // moment at once.
        if !state.read().streak_shown() {
            let mut replay = replay;
            let was_open = fresh_badge.peek().is_some() || replay.peek().is_some();
            if was_open {
                fresh_badge.set(None);
                replay.set(None);
                // The moment left without its close, which gives focus
                // back: send it to the main content, not the page body.
                platform::focus_element(badges::FOCUS_FALLBACK);
            }
            return;
        }
        let generation = state.read().records_generation;
        let open = fresh_badge().is_some_and(|(owner, _)| owner == generation);
        // Picked only when it can show at once: a note dialog or prompt
        // comes first, and the moment is saved as shown when it is picked.
        let note_shown = note_open().is_some_and(|note| note.records_generation == generation)
            || (state.read().screen == Screen::Sheet && state.read().note_prompt().is_some());
        if replay().is_some() || open || note_shown {
            return;
        }
        let waiting = {
            let app = state.read();
            app.badge_moment()
                .filter(|_| app.data.setup.first_run_complete)
                .map(|kind| kind.id)
        };
        if let Some(id) = waiting {
            fresh_badge.set(Some((generation, id)));
            // Saved as the moment opens, not when it closes, so another
            // tab never opens the same one. Remember, not change: a clock
            // problem must never keep this full screen moment open.
            actions.remember(|app| app.celebrate_badge(id));
        }
    });
    let sharing = sharing::use_sharing();
    #[cfg(target_arch = "wasm32")]
    reminder_open::use_reminder_clicks(state, last_screen, note_open, sharing);
    cohort_live::use_live_cohorts();
    back::use_back_button();
    #[cfg(target_arch = "wasm32")]
    update::use_update_provider();
    marks::use_count_input_helper();

    let records_generation = state.read().records_generation;
    let settings = &state.read().data.settings;
    let language = Language::from_code(&settings.language);
    let texts = use_context::<Rc<Texts>>();
    let (theme, palette) = (settings.theme, settings.palette);
    // The home screen icon follows the palette on Android.
    #[cfg(target_os = "android")]
    use_effect(use_reactive((&palette,), |(palette,)| {
        platform::use_launcher_palette(palette)
    }));
    // The browser paints the document behind the app during overscroll and
    // reads theme-color for Safari chrome and the Home Screen status bar.
    use_effect(use_reactive((&theme, &palette), |(theme, palette)| {
        let _ = document::eval(&sync_document_theme_script(theme, palette));
        // The service worker reads the palette to draw prayer reminders.
        #[cfg(target_arch = "wasm32")]
        let _ = document::eval(&worker_look_script(palette.code()));
    }));
    // The next start reads these before the app loads (#444).
    let language_code = language.code();
    use_effect(use_reactive(
        (&theme, &palette, &language_code),
        move |(theme, palette, language)| {
            platform::remember_appearance(mode, theme.code(), palette.code(), language);
            // The Android start page reads this to open in the same look.
            #[cfg(not(target_arch = "wasm32"))]
            let _ = document::eval(&crate::native_index::remember_look_script(
                theme.code(),
                palette.code(),
                language,
            ));
        },
    ));
    if sharing.read().selected.is_some() {
        return rsx! { sharing::WatchedScreen {} };
    }
    // The rail and tab bar stay hidden through setup, its import step included (#504).
    let in_app =
        state.read().data.setup.first_run_complete && state.read().screen != Screen::FirstRunImport;
    // The adhkar screen takes the whole window: no tabs and no demo bar.
    let reading = state.read().screen == Screen::Adhkar;
    let demo_banner = texts.get(language, "demo-banner", &[]);
    let demo_reset = texts.get(language, "demo-reset", &[]);
    let demo_leave = texts.get(language, "demo-leave", &[]);
    rsx! {
        div {
            key: "{records_generation}",
            class: "werdy-root",
            dir: language.dir(),
            lang: language.code(),
            "data-theme": theme.code(),
            "data-palette": palette.code(),
            "data-surface": surface.current.read().code(),
            if in_app && !reading { rail::Rail {} }
            // The badge moment hands focus here when the control that had it
            // is gone.
            main { id: badges::FOCUS_FALLBACK, tabindex: "-1", class: match state.read().screen {
                Screen::FirstRunSets | Screen::FirstRunOwnDeeds | Screen::FirstRunLocation | Screen::FirstRunWatcher | Screen::FirstRunSummary | Screen::FirstRunImport | Screen::SetPicker => "onboarding-content",
                Screen::Sheet => "panes",
                Screen::Reports => "report-panes",
                Screen::Deeds | Screen::Editor(_) | Screen::Settings | Screen::SettingsPage(_) | Screen::Support | Screen::SupportDashboard | Screen::Streak | Screen::Quran => "page-content",
                Screen::Adhkar => "adhkar-page",
            },
                if mode == platform::DataMode::Demo && !reading {
                    div { class: "demo-banner", role: "note",
                        span { {demo_banner} }
                        button {
                            class: "demo-action",
                            onclick: move |_| {
                                let saved = store.read().clone();
                                match reset_demo(saved.as_ref(), &adhkar_phone.0) {
                                    Ok(fresh) => state.set(fresh),
                                    Err(_) => state.write().save_status = SaveStatus::SaveFailed,
                                }
                            },
                            {demo_reset}
                        }
                        a { class: "demo-action", href: platform::app_address(), {demo_leave} }
                    }
                }
                summary::StatusBanner {}
                if matches!(state.read().screen, Screen::Sheet | Screen::Support | Screen::SupportDashboard) {
                    flag_warnings::FlagWarningBanner {}
                }
                if state.read().screen == Screen::Sheet { {install_banner()} }
                match state.read().screen {
                    Screen::FirstRunSets => rsx! { first_run::SetsStep {} },
                    Screen::FirstRunOwnDeeds => rsx! { first_run::OwnDeedsStep {} },
                    Screen::FirstRunLocation => rsx! { first_run::LocationStep {} },
                    Screen::FirstRunWatcher => rsx! { first_run::WatcherStep {} },
                    Screen::FirstRunSummary => rsx! { first_run::SummaryStep {} },
                    Screen::FirstRunImport => rsx! { first_run::FirstRunImportStep {} },
                    Screen::SetPicker => rsx! { first_run::SetPicker {} },
                    Screen::Sheet => rsx! {
                        header::DayHeader {}
                        div { class: "sheet-aside",
                            summary::TodayCard {}
                            adhkar::AdhkarCard {}
                            quran::QuranCard {}
                            if wide_layout() { summary::WeekCard {} }
                        }
                        sheet::Sheet {}
                    },
                    Screen::Reports => rsx! { reports::ReportsScreen {} },
                    Screen::Deeds => rsx! { deeds::MyDeeds {} },
                    Screen::Settings => rsx! { settings::SettingsScreen {} },
                    Screen::SettingsPage(page) => rsx! { settings::SettingsPageScreen { page } },
                    Screen::Support => rsx! { support::SupportScreen {} },
                    Screen::SupportDashboard => rsx! { support::DashboardScreen {} },
                    Screen::Editor(id) => rsx! { deeds::DeedEditor { key: "{id:?}", id } },
                    Screen::Streak => rsx! { streak::StreakScreen {} },
                    Screen::Adhkar => rsx! { adhkar::AdhkarScreen {} },
                    Screen::Quran => rsx! { quran::QuranScreen {} },
                }
            }
            if in_app && !reading { rail::BottomNav {} }
            if let Some(open) = note_open().filter(|open| open.records_generation == records_generation) {
                note::NoteDialog {
                    key: "{open:?}",
                    open,
                    on_close: move |_| {
                        platform::close_note_dialog();
                        if let Some(open) = note_open() {
                            platform::focus_element(&open.return_focus());
                        }
                        note_open.set(None);
                    }
                }
            } else if let Some(prompt) = state.read().note_prompt().filter(|_| state.read().screen == Screen::Sheet) {
                note_prompt::NotePromptDialog {
                    key: "{prompt:?}", prompt,
                    on_close: move |_| {
                        state.write().dismiss_note_prompt();
                    }
                }
            } else if replay().is_some() && state.read().streak_shown() {
                badges::ReplayMoment {}
            } else if let Some((_, id)) = fresh_badge()
                .filter(|(owner, _)| *owner == records_generation)
                .filter(|_| state.read().streak_shown())
            {
                badges::BadgeMoment {
                    key: "{id}",
                    id,
                    fresh: true,
                    on_close: move |_| fresh_badge.set(None),
                }
            } else {
                {update_toast()}
            }
        }
    }
}

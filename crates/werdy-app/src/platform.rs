//! The few things that differ between the browser and a native build:
//! where records are kept and how today is read.

use std::rc::Rc;

use werdy_calendar::{Date, LocalTime, Method, Place, fajr};
use werdy_core::{Error, WerdyDay};
use werdy_store::Store;
use werdy_store::{Location, Settings};

pub(super) mod local_time;
pub mod tab_lock;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
#[allow(non_snake_case)]
pub(crate) mod android_bridge;
#[cfg(any(test, target_os = "android"))]
mod android_external_links;
#[cfg(any(test, target_os = "android"))]
mod android_launcher_icon;
#[cfg(target_os = "android")]
mod android_reminders;
#[cfg(target_os = "android")]
mod android_warnings;
#[cfg(any(test, target_arch = "wasm32"))]
mod reminder_link;
#[cfg(target_arch = "wasm32")]
pub(crate) use reminder_link::reminder_prayer;
#[cfg(target_arch = "wasm32")]
pub(crate) mod web_reminders;

#[cfg(any(test, target_arch = "wasm32"))]
async fn unsubscribe_then_forget<U, F, T>(
    intent: ForgetIntent,
    unsubscribe: U,
    forget: F,
) -> Result<(), String>
where
    U: std::future::Future<Output = Result<(), String>>,
    F: FnOnce() -> T,
    T: std::future::Future<Output = Result<(), String>>,
{
    unsubscribe.await?;
    if !matches!(intent, ForgetIntent::AccountDeleted) {
        forget().await?;
    }
    Ok(())
}

#[cfg(any(test, target_arch = "wasm32"))]
async fn subscribe_and_upload<S, U, E, FutS, FutU, T>(
    subscribe: S,
    upload: U,
    mark_enabled: E,
) -> Result<bool, String>
where
    S: FnOnce() -> FutS,
    FutS: std::future::Future<Output = Result<Option<T>, String>>,
    U: FnOnce(T) -> FutU,
    FutU: std::future::Future<Output = Result<(), String>>,
    E: FnOnce() -> Result<(), String>,
{
    let Some(subscription) = subscribe().await? else {
        return Ok(false);
    };
    upload(subscription).await?;
    mark_enabled()?;
    Ok(true)
}

#[cfg(any(test, target_arch = "wasm32"))]
async fn resolve_or_recover_subscription<C, R, FutC, FutR, T>(
    current: C,
    recover: R,
) -> Result<T, String>
where
    C: FnOnce() -> FutC,
    FutC: std::future::Future<Output = Result<Option<T>, String>>,
    R: FnOnce() -> FutR,
    FutR: std::future::Future<Output = Result<Option<T>, String>>,
{
    if let Some(subscription) = current().await? {
        return Ok(subscription);
    }
    recover()
        .await?
        .ok_or_else(|| "push subscription missing".to_owned())
}

#[cfg(any(test, target_arch = "wasm32"))]
#[derive(Clone, Copy)]
enum ForgetIntent {
    Settings,
    SignOut,
    AccountDeleted,
}

#[cfg(any(test, target_arch = "wasm32"))]
fn restore_push_flag_after_failure(intent: ForgetIntent, unsubscribed: bool) -> bool {
    matches!(intent, ForgetIntent::Settings) && !unsubscribed
}

/// Queues delivery after a successful save.
pub fn reschedule_reminders(owner: &werdy_store::OwnerData) {
    #[cfg(target_os = "android")]
    android_reminders::enqueue(owner);
    #[cfg(target_arch = "wasm32")]
    web_reminders::enqueue(owner);
    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
    let _ = owner;
}

#[cfg(target_os = "android")]
pub fn reminder_device_status() -> Result<(bool, bool), String> {
    android_reminders::device_status()
}

#[cfg(target_os = "android")]
pub fn set_reminders_enabled(enabled: bool) -> Result<(), String> {
    android_reminders::set_enabled(enabled)
}

#[cfg(target_os = "android")]
pub fn request_reminder_permission() {
    if let Err(error) = android_reminders::request_permission() {
        dioxus::prelude::warn!("Reminder permission failed: {error}");
    }
}

/// Reports whether Android reminders can bypass Do Not Disturb (API 26 or newer).
#[allow(dead_code)]
pub fn reminder_bypass_dnd() -> Option<bool> {
    #[cfg(target_os = "android")]
    {
        android_reminders::bypass_dnd()
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// Reports whether Android can schedule exact reminder alarms.
#[allow(dead_code)]
pub fn reminder_exact_alarms() -> Option<bool> {
    #[cfg(target_os = "android")]
    {
        android_reminders::exact_alarms()
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// Opens Android channel settings for werdy reminders. Does nothing elsewhere.
#[allow(dead_code)]
pub fn open_reminder_channel_settings() {
    #[cfg(target_os = "android")]
    if let Err(error) = android_reminders::open_channel_settings() {
        dioxus::prelude::warn!("Reminder channel settings failed: {error}");
    }
}

/// Opens Android exact alarm permission settings. Does nothing elsewhere.
#[allow(dead_code)]
pub fn open_exact_alarm_settings() {
    #[cfg(target_os = "android")]
    if let Err(error) = android_reminders::open_exact_alarm_settings() {
        dioxus::prelude::warn!("Exact alarm settings failed: {error}");
    }
}

/// Asks Android to show the home screen icon of this palette once werdy
/// leaves the screen. Repeats of the same palette are skipped, and a failure is
/// logged while the icon stays as it was.
#[cfg(target_os = "android")]
pub fn use_launcher_palette(palette: werdy_store::Palette) {
    if let Err(error) = android_launcher_icon::use_palette(palette) {
        dioxus::prelude::warn!("Launcher icon change failed: {error}");
    }
}

/// Hands an HTTPS link to Android. A failure is logged and the app stays as it was.
#[cfg(target_os = "android")]
pub fn open_external_url(url: &str) {
    if let Err(error) = android_external_links::open(url) {
        dioxus::prelude::warn!("External link failed: {error}");
    }
}

#[cfg(any(test, target_os = "android"))]
pub(super) const UNSET_OFFSET: i32 = i32::MIN;

#[cfg(any(test, target_os = "android"))]
pub(super) fn resolve_cached_offset(
    lookup: Option<i32>,
    cached: &std::sync::atomic::AtomicI32,
) -> i32 {
    use std::sync::atomic::Ordering;

    if let Some(offset) = lookup
        && (-720..=840).contains(&offset)
    {
        cached.store(offset, Ordering::Relaxed);
        return offset;
    }
    let last = cached.load(Ordering::Relaxed);
    if last != UNSET_OFFSET { last } else { 0 }
}

/// Starts the background warning check on this phone with a device token.
#[cfg(target_os = "android")]
pub fn enable_phone_warnings(token: &str) -> Result<(), String> {
    android_warnings::enable(token)
}

/// Stops the background warning check and forgets its device token.
#[cfg(target_os = "android")]
pub fn disable_phone_warnings() -> Result<(), String> {
    android_warnings::disable()
}

#[cfg(target_os = "android")]
pub fn phone_warnings_status() -> Result<crate::phone_warnings::PhoneStatus, String> {
    android_warnings::status()
}

/// A signed out phone must not keep asking for the old account's warnings.
pub fn stop_phone_warnings_on_sign_out() {
    #[cfg(target_os = "android")]
    if let Err(error) = android_warnings::disable() {
        dioxus::prelude::warn!("Phone warnings could not stop: {error}");
    }
}

#[cfg(any(test, target_os = "android"))]
fn local_clock_at(seconds: i64, offset: i32) -> Result<(WerdyDay, u8, u8), Error> {
    let local_seconds = seconds
        .checked_add(i64::from(offset) * 60)
        .ok_or(Error::InvalidDate)?;
    let day = WerdyDay::from_unix_days(local_seconds.div_euclid(86_400))?;
    let minutes = local_seconds.rem_euclid(86_400) / 60;
    Ok((day, (minutes / 60) as u8, (minutes % 60) as u8))
}

#[cfg(any(test, target_arch = "wasm32"))]
const RECORDS_KEY: &str = "werdy.records";
#[cfg(any(test, target_arch = "wasm32"))]
const DEMO_RECORDS_KEY: &str = "werdy.demo.records";
/// What the first paint needs, so index.html never parses the records
/// (#444). Each data mode keeps its own copy next to its records.
#[cfg(any(test, target_arch = "wasm32"))]
const APPEARANCE_KEY: &str = "werdy.appearance";
#[cfg(any(test, target_arch = "wasm32"))]
const DEMO_APPEARANCE_KEY: &str = "werdy.demo.appearance";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DataMode {
    Normal,
    Demo,
}

#[cfg(any(test, target_arch = "wasm32"))]
fn push_upload_allowed(mode: DataMode) -> bool {
    mode == DataMode::Normal
}

#[cfg(any(test, target_arch = "wasm32"))]
impl DataMode {
    fn key(self) -> &'static str {
        match self {
            Self::Normal => RECORDS_KEY,
            Self::Demo => DEMO_RECORDS_KEY,
        }
    }

    fn appearance_key(self) -> &'static str {
        match self {
            Self::Normal => APPEARANCE_KEY,
            Self::Demo => DEMO_APPEARANCE_KEY,
        }
    }
}

/// The theme, palette and language codes as index.html reads them before
/// the app loads.
#[cfg(any(test, target_arch = "wasm32"))]
#[derive(serde::Serialize)]
struct Appearance<'a> {
    theme: &'a str,
    palette: &'a str,
    language: &'a str,
}

#[cfg(any(test, target_arch = "wasm32"))]
fn appearance_json(theme: &str, palette: &str, language: &str) -> String {
    serde_json::to_string(&Appearance {
        theme,
        palette,
        language,
    })
    .unwrap_or_default()
}

/// Keeps a tiny copy of the theme, palette and language next to the
/// records, so the next start paints the right colours without parsing the
/// whole history (#444). Only the web build starts from index.html.
pub fn remember_appearance(mode: DataMode, theme: &str, palette: &str, language: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) =
        web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    {
        let _ = storage.set_item(
            mode.appearance_key(),
            &appearance_json(theme, palette, language),
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (mode, theme, palette, language);
}

#[cfg(any(test, target_arch = "wasm32"))]
fn mode_from_query(query: &str) -> DataMode {
    if query
        .trim_start_matches('?')
        .split('&')
        .any(|part| part.split('=').next() == Some("demo"))
    {
        DataMode::Demo
    } else {
        DataMode::Normal
    }
}

/// Reads the current data mode for platform operations.
pub fn data_mode() -> DataMode {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.location().search().ok())
            .map_or(DataMode::Normal, |query| mode_from_query(&query))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        DataMode::Normal
    }
}

/// Reads the data mode and reminder together before cleaning the address.
#[cfg(target_arch = "wasm32")]
pub fn startup_route() -> (DataMode, Option<werdy_core::SlotKey>) {
    let Some(window) = web_sys::window() else {
        return (DataMode::Normal, None);
    };
    let location = window.location();
    let query = location.search().unwrap_or_default();
    if let (Ok(path), Ok(hash), Ok(history)) =
        (location.pathname(), location.hash(), window.history())
        && let Some(address) = reminder_link::address_without_reminder(&path, &query, &hash)
    {
        let state = history.state().unwrap_or(wasm_bindgen::JsValue::NULL);
        let _ = history.replace_state_with_url(&state, "", Some(&address));
    }
    (
        mode_from_query(&query),
        reminder_link::reminder_from_query(&query),
    )
}

#[cfg(target_arch = "wasm32")]
pub fn listen_reminder_clicks() -> dioxus::document::Eval {
    dioxus::document::eval(include_str!("platform/reminder_click.js"))
}

#[cfg(target_arch = "wasm32")]
pub fn has_open_reminder_draft() -> bool {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| {
            document
                .query_selector("[data-reminder-draft='true']")
                .ok()
                .flatten()
        })
        .is_some()
}

/// Current app path without the demo query.
pub fn app_address() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.location().pathname().ok())
            .unwrap_or_else(|| "/".to_owned())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        "/".to_owned()
    }
}

/// Opens browser localStorage on the web or a private JSON file on Android.
/// Uses memory elsewhere, or when Android's files folder cannot be read.
pub fn open_store(mode: DataMode) -> Rc<dyn Store> {
    #[cfg(target_arch = "wasm32")]
    {
        Rc::new(web::LocalStore::new(mode.key()))
    }
    #[cfg(target_os = "android")]
    {
        let _ = mode;
        if let Some(path) = android_store_path() {
            return Rc::new(werdy_store::FileStore::new(path));
        }
        Rc::new(werdy_store::MemoryStore::default())
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        let _ = mode;
        Rc::new(werdy_store::MemoryStore::default())
    }
}

#[cfg(target_os = "android")]
pub(crate) fn android_store_path() -> Option<std::path::PathBuf> {
    use manganis::jni::objects::JString;

    manganis::android::with_activity(|env, activity| {
        let path = (|| -> manganis::jni::errors::Result<std::path::PathBuf> {
            let folder = env
                .call_method(activity, "getFilesDir", "()Ljava/io/File;", &[])?
                .l()?;
            let absolute = env
                .call_method(&folder, "getAbsolutePath", "()Ljava/lang/String;", &[])?
                .l()?;
            let absolute = JString::from(absolute);
            let absolute: String = env.get_string(&absolute)?.into();
            Ok(std::path::PathBuf::from(absolute).join("werdy.json"))
        })();
        match path {
            Ok(path) => Some(path),
            Err(_) => {
                let _ = env.exception_clear();
                None
            }
        }
    })
}

/// Returns local calendar date when no location is saved.
pub fn today() -> Result<WerdyDay, Error> {
    #[cfg(target_arch = "wasm32")]
    {
        let now = js_sys::Date::new_0();
        let year = i32::try_from(now.get_full_year()).map_err(|_| Error::InvalidDate)?;
        let month = u8::try_from(now.get_month() + 1).map_err(|_| Error::InvalidDate)?;
        let day = u8::try_from(now.get_date()).map_err(|_| Error::InvalidDate)?;
        WerdyDay::new(year, month, day)
    }
    #[cfg(target_os = "android")]
    {
        android::clock().map(|clock| clock.day)
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        const SECONDS_PER_DAY: u64 = 86_400;
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| Error::InvalidDate)?
            .as_secs();
        let days = i64::try_from(seconds / SECONDS_PER_DAY).map_err(|_| Error::InvalidDate)?;
        WerdyDay::from_unix_days(days)
    }
}

fn calendar_parts(
    day: WerdyDay,
    offset: i32,
    settings: &Settings,
) -> Result<Option<(Date, Place)>, Error> {
    let Some(location) = &settings.location else {
        return Ok(None);
    };
    let (year, month, date) = day.date_parts();
    let year = u16::try_from(year).map_err(|_| Error::InvalidDate)?;
    let calendar_date = Date::new(year, month, date).map_err(|_| Error::InvalidDate)?;
    let (latitude, longitude) = location.coordinates();
    let place = Place::new(latitude, longitude, offset).map_err(|_| Error::InvalidDate)?;
    Ok(Some((calendar_date, place)))
}

#[cfg(target_arch = "wasm32")]
fn browser_midnight() -> js_sys::Date {
    let now = js_sys::Date::new_0();
    js_sys::Date::new_with_year_month_day(
        now.get_full_year(),
        now.get_month() as i32,
        now.get_date() as i32,
    )
}

#[cfg(target_arch = "wasm32")]
fn browser_offset_at_fajr(midnight: &js_sys::Date, minutes: u16) -> i32 {
    let instant = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(
        midnight.get_time() + f64::from(minutes) * 60_000.0,
    ));
    -(instant.get_timezone_offset() as i32)
}

fn fajr_with_offset_lookup(
    day: WerdyDay,
    settings: &Settings,
    midnight_offset: i32,
    offset_at_fajr: impl Fn(u16) -> i32,
) -> Result<Option<u16>, Error> {
    let Some((date, place)) = calendar_parts(day, midnight_offset, settings)? else {
        return Ok(None);
    };
    let first = match fajr(date, place, Method::from(settings.prayer_method)) {
        Ok(time) => time.minutes_since_midnight(),
        Err(werdy_calendar::Error::FajrDoesNotOccur) => return Ok(None),
        Err(_) => return Err(Error::InvalidDate),
    };
    let actual_offset = offset_at_fajr(first);
    if actual_offset == midnight_offset {
        return Ok(Some(first));
    }
    let place = Place::new(place.latitude(), place.longitude(), actual_offset)
        .map_err(|_| Error::InvalidDate)?;
    fajr(date, place, Method::from(settings.prayer_method))
        .map(|time| Some(time.minutes_since_midnight()))
        .map_err(|_| Error::InvalidDate)
}

fn day_for_with_offset_lookup(
    day: WerdyDay,
    hour: u8,
    minute: u8,
    midnight_offset: i32,
    settings: &Settings,
    offset_at_fajr: impl Fn(u16) -> i32,
) -> Result<WerdyDay, Error> {
    LocalTime::new(hour, minute).map_err(|_| Error::InvalidDate)?;
    let Some(fajr_minutes) =
        fajr_with_offset_lookup(day, settings, midnight_offset, offset_at_fajr)?
    else {
        return Ok(day);
    };
    if u16::from(hour) * 60 + u16::from(minute) < fajr_minutes {
        day.previous()
    } else {
        Ok(day)
    }
}

/// Pure date boundary. Browser supplies local time and offset for this date.
#[cfg(any(test, not(any(target_arch = "wasm32", target_os = "android"))))]
pub fn day_for(
    day: WerdyDay,
    hour: u8,
    minute: u8,
    offset: i32,
    settings: &Settings,
) -> Result<WerdyDay, Error> {
    day_for_with_offset_lookup(day, hour, minute, offset, settings, |_| offset)
}

/// Browser local offset is read for the calendar date, including daylight saving.
pub fn today_with_settings(settings: &Settings) -> Result<WerdyDay, Error> {
    #[cfg(not(target_os = "android"))]
    let day = today()?;
    #[cfg(target_arch = "wasm32")]
    {
        let now = js_sys::Date::new_0();
        let date = browser_midnight();
        let offset = -(date.get_timezone_offset() as i32);
        day_for_with_offset_lookup(
            day,
            now.get_hours() as u8,
            now.get_minutes() as u8,
            offset,
            settings,
            |minutes| browser_offset_at_fajr(&date, minutes),
        )
    }
    #[cfg(target_os = "android")]
    {
        let clock = android::clock()?;
        day_for_with_offset_lookup(
            clock.day,
            clock.hour,
            clock.minute,
            clock.midnight_offset(),
            settings,
            |minutes| clock.offset_at_fajr(minutes),
        )
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        day_for(day, 12, 0, 0, settings)
    }
}

/// Today's Fajr in local clock minutes, for the selected place.
pub fn fajr_today(settings: &Settings) -> Result<Option<u16>, Error> {
    #[cfg(not(target_os = "android"))]
    let day = today()?;
    #[cfg(target_arch = "wasm32")]
    {
        let date = browser_midnight();
        let offset = -(date.get_timezone_offset() as i32);
        fajr_with_offset_lookup(day, settings, offset, |minutes| {
            browser_offset_at_fajr(&date, minutes)
        })
    }
    #[cfg(target_os = "android")]
    {
        let clock = android::clock()?;
        fajr_with_offset_lookup(clock.day, settings, clock.midnight_offset(), |minutes| {
            clock.offset_at_fajr(minutes)
        })
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        let offset = 0;
        fajr_with_offset_lookup(day, settings, offset, |_| offset)
    }
}

pub fn day_boundaries(
    settings: &Settings,
    length: u16,
) -> Result<Vec<werdy_core::DayBoundary>, Error> {
    #[cfg(target_arch = "wasm32")]
    let offset_at = web_reminders::offset_at;
    #[cfg(target_os = "android")]
    let offset_at = android::offset_at;
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let offset_at = |_| 0;

    let first = today_with_settings(settings)?;
    werdy_core::day_boundaries(first, length, |day| {
        boundary_start(day, settings, offset_at)
    })
}

fn boundary_start(
    day: WerdyDay,
    settings: &Settings,
    offset_at: impl Fn(i64) -> i32,
) -> Result<i64, Error> {
    let midnight =
        local_time::day_start_with_lookup(day, &offset_at).map_err(|_| Error::InvalidDate)?;
    let midnight_seconds = midnight / 1000;
    let fajr = fajr_with_offset_lookup(day, settings, offset_at(midnight_seconds), |minutes| {
        offset_at(midnight_seconds + i64::from(minutes) * 60)
    })?;
    match fajr {
        Some(minute) => local_time::epoch_with_lookup(day, minute, offset_at)
            .map_err(|_| Error::InvalidDate)?
            .ok_or(Error::InvalidDate),
        None => Ok(midnight),
    }
}

#[cfg(target_arch = "wasm32")]
const LOCATION_TIMEOUT_MS: u32 = 15_000;

/// Browser GPS is requested only after a tap.
pub fn request_location(
    on_success: impl FnOnce(Location) + 'static,
    on_error: impl FnOnce() + 'static,
) {
    #[cfg(target_arch = "wasm32")]
    request_location_with_timeout(LOCATION_TIMEOUT_MS, on_success, on_error);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = on_success;
        on_error();
    }
}

#[cfg(target_arch = "wasm32")]
fn request_location_with_timeout(
    timeout_ms: u32,
    on_success: impl FnOnce(Location) + 'static,
    on_error: impl FnOnce() + 'static,
) {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        on_error();
        return;
    };
    let Ok(geo) = window.navigator().geolocation() else {
        on_error();
        return;
    };
    let error_callback = std::rc::Rc::new(std::cell::RefCell::new(Some(on_error)));
    // Browser timeout excludes the permission prompt, so bound the full wait too.
    let timer_error = error_callback.clone();
    let timer = wasm_bindgen::closure::Closure::once(move || {
        if let Some(callback) = timer_error.borrow_mut().take() {
            callback();
        }
    });
    if window
        .set_timeout_with_callback_and_timeout_and_arguments_0(
            timer.as_ref().unchecked_ref(),
            timeout_ms as i32,
        )
        .is_err()
        && let Some(callback) = error_callback.borrow_mut().take()
    {
        callback();
        return;
    }
    timer.forget();
    let invalid_coordinates = error_callback.clone();
    let completed_error = error_callback.clone();
    let success =
        wasm_bindgen::closure::Closure::once_into_js(move |position: web_sys::Position| {
            let coordinates = position.coords();
            match Location::new(None, None, coordinates.latitude(), coordinates.longitude()) {
                Some(location) => {
                    let _ = completed_error.borrow_mut().take();
                    on_success(location);
                }
                None => {
                    if let Some(callback) = invalid_coordinates.borrow_mut().take() {
                        callback();
                    }
                }
            }
        });
    let geolocation_error = error_callback.clone();
    let failure = wasm_bindgen::closure::Closure::once_into_js(move |_: web_sys::PositionError| {
        if let Some(callback) = geolocation_error.borrow_mut().take() {
            callback();
        }
    });
    let options = web_sys::PositionOptions::new();
    options.set_timeout(timeout_ms);
    if geo
        .get_current_position_with_error_callback_and_options(
            success.unchecked_ref(),
            Some(failure.unchecked_ref()),
            &options,
        )
        .is_err()
        && let Some(callback) = error_callback.borrow_mut().take()
    {
        callback();
    }
}

#[cfg(all(test, target_arch = "wasm32"))]
mod browser_tests;

/// Writes a cause the screen does not show to the developer console, so a
/// status such as "save failed" does not lose why it failed.
pub fn log_error(context: &str, error: &dyn std::fmt::Display) {
    let line = format!("{context}: {error}");
    #[cfg(test)]
    LOGGED.with(|logged| logged.borrow_mut().push(line.clone()));
    #[cfg(target_arch = "wasm32")]
    web_sys::console::error_1(&line.into());
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{line}");
}

#[cfg(test)]
thread_local! {
    static LOGGED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The lines `log_error` wrote on this test thread, oldest first.
#[cfg(test)]
pub fn take_logged() -> Vec<String> {
    LOGGED.with(|logged| std::mem::take(&mut *logged.borrow_mut()))
}

/// Milliseconds from the local clock, used to order mark changes in browser tabs.
pub fn change_time() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now().max(0.0) as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            })
    }
}

/// Distinguishes a reset from stale browser tabs that still hold old demo marks.
pub fn demo_generation() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        format!("{}-{}", change_time(), js_sys::Math::random())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::atomic::{AtomicU64, Ordering};

        static NEXT: AtomicU64 = AtomicU64::new(0);
        format!("{}-{}", change_time(), NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// Local hour and minute for the temporary time slot boundaries.
fn local_time() -> (u8, u8) {
    #[cfg(target_arch = "wasm32")]
    {
        let now = js_sys::Date::new_0();
        (now.get_hours() as u8, now.get_minutes() as u8)
    }
    #[cfg(target_os = "android")]
    {
        android::clock().map_or((0, 0), |clock| (clock.hour, clock.minute))
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        (0, 0)
    }
}

/// The current time slot, using the app's temporary clock boundaries.
pub fn local_slot() -> &'static str {
    let (hour, minute) = local_time();
    crate::state::current_slot(hour, minute)
}

/// Scrolls a visible time slot into view in the browser.
pub fn scroll_slot(slot: &str) {
    #[cfg(target_os = "android")]
    {
        let id = crate::ui::js_string(&format!("slot-{slot}"));
        let _ =
            dioxus::document::eval(&format!("document.getElementById({id})?.scrollIntoView();"));
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(element) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(&format!("slot-{slot}")))
    {
        element.scroll_into_view();
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let _ = slot;
}

/// Brings the current chip into view without moving the page down to the strip.
pub fn reveal_current_chip() {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    let _ = dioxus::document::eval(
        r#"
        const strip = document.querySelector(".slot-strip");
        const chip = strip?.querySelector('[data-current="true"]');
        if (chip) {
            const viewport = strip.getBoundingClientRect();
            const bounds = chip.getBoundingClientRect();
            if (bounds.left < viewport.left) {
                strip.scrollBy(bounds.left - viewport.left, 0);
            } else if (bounds.right > viewport.right) {
                strip.scrollBy(bounds.right - viewport.right, 0);
            }
        }
        "#,
    );
}

/// Restores the top after a new screen has rendered its content.
pub fn scroll_to_top() {
    #[cfg(target_os = "android")]
    let _ = dioxus::document::eval(
        "try { requestAnimationFrame(() => window.scrollTo(0, 0)); }
         catch (_) { window.scrollTo(0, 0); }",
    );
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        use wasm_bindgen::JsCast;

        let scrolling_window = window.clone();
        let callback = wasm_bindgen::closure::Closure::once_into_js(move || {
            scrolling_window.scroll_to_with_x_and_y(0.0, 0.0);
        });
        if window
            .request_animation_frame(callback.unchecked_ref())
            .is_err()
        {
            window.scroll_to_with_x_and_y(0.0, 0.0);
        }
    }
}

/// Opens the browser's modal dialog.
pub fn open_note_dialog() {
    #[cfg(target_os = "android")]
    let _ = dioxus::document::eval(
        "const dialog = document.getElementById('note-dialog');
         if (dialog instanceof HTMLDialogElement) {
             try {
                 dialog.showModal();
                 (document.querySelector('#note-picker input') || document.getElementById('note-text'))?.focus();
             } catch (error) { console.error(error); }
         }",
    );
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;

        if let Some(dialog) = note_dialog() {
            match dialog.show_modal() {
                Ok(()) => {
                    if let Ok(Some(first)) = dialog.query_selector("#note-picker input")
                        && let Some(input) = first.dyn_ref::<web_sys::HtmlElement>()
                    {
                        let _ = input.focus();
                    } else {
                        focus_element("note-text");
                    }
                }
                Err(error) => web_sys::console::error_1(&error),
            }
        }
    }
}

/// Closes the modal so the Note button can receive focus again.
pub fn close_note_dialog() {
    #[cfg(target_os = "android")]
    let _ = dioxus::document::eval(
        "const dialog = document.getElementById('note-dialog');
         if (dialog instanceof HTMLDialogElement) { dialog.close(); }",
    );
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(dialog) = note_dialog() {
            dialog.close();
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn note_dialog() -> Option<web_sys::HtmlDialogElement> {
    dialog_by_id("note-dialog")
}

#[cfg(target_arch = "wasm32")]
fn dialog_by_id(id: &str) -> Option<web_sys::HtmlDialogElement> {
    use wasm_bindgen::JsCast;

    web_sys::window()?
        .document()?
        .get_element_by_id(id)?
        .dyn_into::<web_sys::HtmlDialogElement>()
        .ok()
}

/// Opens a page `<dialog>` as a modal, so the page behind it takes no
/// clicks, keys or screen reader focus until it closes.
pub fn show_modal(id: &str) {
    #[cfg(target_os = "android")]
    {
        let id = crate::ui::js_string(id);
        let _ = dioxus::document::eval(&format!(
            "const dialog = document.getElementById({id});
             if (dialog instanceof HTMLDialogElement && !dialog.open) {{
                 try {{ dialog.showModal(); }} catch (error) {{ console.error(error); }}
             }}"
        ));
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(dialog) = dialog_by_id(id)
        && !dialog.open()
        && let Err(error) = dialog.show_modal()
    {
        web_sys::console::error_1(&error);
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let _ = id;
}

/// Closes a modal opened with `show_modal`.
pub fn close_modal(id: &str) {
    #[cfg(target_os = "android")]
    {
        let id = crate::ui::js_string(id);
        let _ = dioxus::document::eval(&format!(
            "const dialog = document.getElementById({id});
             if (dialog instanceof HTMLDialogElement) {{ dialog.close(); }}"
        ));
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(dialog) = dialog_by_id(id) {
        dialog.close();
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let _ = id;
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static FOCUS_RETURN: std::cell::RefCell<Option<web_sys::HtmlElement>> =
        const { std::cell::RefCell::new(None) };
}

/// Remembers the control that has focus before a modal takes it.
pub fn remember_focus() {
    #[cfg(target_os = "android")]
    let _ = dioxus::document::eval(
        "window.werdyFocusReturn = document.activeElement === document.body ? null : document.activeElement;",
    );
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;

        let document = web_sys::window().and_then(|window| window.document());
        let body = document.as_ref().and_then(web_sys::Document::body);
        let active = document
            .and_then(|document| document.active_element())
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
            .filter(|element| body.as_ref() != Some(element));
        FOCUS_RETURN.with(|slot| slot.replace(active));
    }
}

/// Drops the control remembered by `remember_focus` without focusing it.
pub fn forget_focus() {
    #[cfg(target_os = "android")]
    let _ = dioxus::document::eval("window.werdyFocusReturn = null;");
    #[cfg(target_arch = "wasm32")]
    FOCUS_RETURN.with(|slot| slot.replace(None));
}

/// Gives focus back to the control remembered by `remember_focus`. When
/// that control has left the page, focus goes to the element with id
/// `fallback`, so keyboard users never land at the top of the page.
pub fn restore_focus(fallback: &str) {
    #[cfg(target_os = "android")]
    {
        let fallback = crate::ui::js_string(fallback);
        let _ = dioxus::document::eval(&format!(
            "const back = window.werdyFocusReturn;
             window.werdyFocusReturn = null;
             if (back && back.isConnected) {{ back.focus(); }}
             else {{ document.getElementById({fallback})?.focus(); }}"
        ));
    }
    #[cfg(target_arch = "wasm32")]
    {
        let back = FOCUS_RETURN.with(|slot| slot.take());
        match back {
            Some(element) if element.is_connected() => {
                let _ = element.focus();
            }
            _ => focus_element(fallback),
        }
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let _ = fallback;
}

/// Focuses a page control after modal state changes.
pub fn focus_element(id: &str) {
    #[cfg(target_os = "android")]
    {
        let id = crate::ui::js_string(id);
        let _ = dioxus::document::eval(&format!("document.getElementById({id})?.focus();"));
    }
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;

        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id(id))
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let _ = id;
}

#[cfg(target_arch = "wasm32")]
pub use web::WatchHandle;

#[cfg(target_os = "android")]
pub use android::WatchHandle;

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub struct WatchHandle;

/// Matches the width where the week card becomes visible.
#[cfg(any(target_arch = "wasm32", target_os = "android", test))]
fn week_card_visible_at(width: f64) -> bool {
    width >= 840.0
}

/// Reads current width for the week card.
pub fn wide_layout() -> bool {
    #[cfg(target_os = "android")]
    {
        android::wide_layout()
    }
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.inner_width().ok())
            .and_then(|width| width.as_f64())
            .is_some_and(week_card_visible_at)
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        false
    }
}

/// Watches for a new day, saved changes, and viewport resize.
pub fn watch_changes(
    mode: DataMode,
    on_clock: impl FnMut() + 'static,
    on_storage: impl FnMut() + 'static,
    on_resize: impl FnMut() + 'static,
) -> WatchHandle {
    #[cfg(target_arch = "wasm32")]
    {
        web::watch_changes(mode.key(), on_clock, on_storage, on_resize)
    }
    #[cfg(target_os = "android")]
    {
        let _ = (mode, on_storage);
        android::watch_changes(on_clock, on_resize)
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        let _ = (mode, on_clock, on_storage, on_resize);
        WatchHandle
    }
}

#[cfg(test)]
mod tests {
    use werdy_calendar::{Date, Method, Place, fajr};
    use werdy_core::{Error, WerdyDay};
    use werdy_store::{Location, PrayerMethod, Settings};

    #[test]
    fn phone_offsets_move_local_clock_and_calendar_date() -> Result<(), Error> {
        // Same day, next day, previous day, and seconds before the epoch.
        for (seconds, offset, date, hour, minute) in [
            (43_230, 120, (1970, 1, 1), 14, 0),
            (43_230, 180, (1970, 1, 1), 15, 0),
            (43_230, -300, (1970, 1, 1), 7, 0),
            (82_740, 120, (1970, 1, 2), 0, 59),
            (3_540, -300, (1969, 12, 31), 19, 59),
            (-1, 0, (1969, 12, 31), 23, 59),
        ] {
            let (day, actual_hour, actual_minute) = super::local_clock_at(seconds, offset)?;
            assert_eq!(
                (day.date_parts(), actual_hour, actual_minute),
                (date, hour, minute)
            );
        }
        Ok(())
    }

    #[test]
    fn out_of_range_phone_clock_returns_error() {
        assert!(super::local_clock_at(i64::MAX, 180).is_err());
        assert!(super::local_clock_at(i64::MIN, -300).is_err());
    }

    #[test]
    fn demo_query_selects_only_demo_records_key() {
        assert_eq!(super::mode_from_query("?demo").key(), "werdy.demo.records");
        assert_eq!(
            super::mode_from_query("?demo=1").key(),
            "werdy.demo.records"
        );
        assert_eq!(
            super::mode_from_query("?other=1&demo=").key(),
            "werdy.demo.records"
        );
        assert_eq!(
            super::mode_from_query("?demography=1").key(),
            "werdy.records"
        );
        assert_eq!(super::mode_from_query("").key(), "werdy.records");
    }

    #[test]
    fn appearance_sits_next_to_the_records_of_each_mode() {
        assert_eq!(super::DataMode::Normal.appearance_key(), "werdy.appearance");
        assert_eq!(
            super::DataMode::Demo.appearance_key(),
            "werdy.demo.appearance"
        );
    }

    #[test]
    fn appearance_json_matches_what_index_html_reads() {
        // tests/start-appearance.test.mjs feeds this same text to index.html.
        assert_eq!(
            super::appearance_json("dark", "sky", "en"),
            r#"{"theme":"dark","palette":"sky","language":"en"}"#
        );
    }

    #[test]
    fn demo_query_never_allows_push_upload() {
        assert!(!super::push_upload_allowed(super::mode_from_query("?demo")));
        assert!(!super::push_upload_allowed(super::mode_from_query(
            "?demo=1"
        )));
        assert!(super::push_upload_allowed(super::mode_from_query("")));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn browser_unsubscribes_before_failed_server_forget() {
        let calls = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let browser_calls = calls.clone();
        let server_calls = calls.clone();
        let result = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("test runtime")
            .block_on(super::unsubscribe_then_forget(
                super::ForgetIntent::Settings,
                async move {
                    browser_calls.borrow_mut().push("browser unsubscribe");
                    Ok(())
                },
                move || async move {
                    server_calls.borrow_mut().push("server forget");
                    Err("server failed".to_owned())
                },
            ));
        assert_eq!(result, Err("server failed".to_owned()));
        assert_eq!(*calls.borrow(), ["browser unsubscribe", "server forget"]);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn account_delete_unsubscribes_without_server_forget() {
        let calls = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let browser_calls = calls.clone();
        let server_calls = calls.clone();
        let result = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("test runtime")
            .block_on(super::unsubscribe_then_forget(
                super::ForgetIntent::AccountDeleted,
                async move {
                    browser_calls.borrow_mut().push("browser unsubscribe");
                    Ok(())
                },
                move || async move {
                    server_calls.borrow_mut().push("server forget");
                    Ok(())
                },
            ));
        assert_eq!(result, Ok(()));
        assert_eq!(*calls.borrow(), ["browser unsubscribe"]);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn failed_initial_push_upload_does_not_mark_push_enabled() {
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let subscribe_events = events.clone();
        let upload_events = events.clone();
        let enable_events = events.clone();
        let result = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("test runtime")
            .block_on(super::subscribe_and_upload(
                move || async move {
                    subscribe_events.borrow_mut().push("subscribe");
                    Ok(Some("sub-1"))
                },
                move |_| async move {
                    upload_events.borrow_mut().push("upload");
                    Err("server offline".to_owned())
                },
                move || {
                    enable_events.borrow_mut().push("enable");
                    Ok(())
                },
            ));
        assert_eq!(result, Err("server offline".to_owned()));
        assert_eq!(*events.borrow(), ["subscribe", "upload"]);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn successful_initial_push_upload_marks_push_enabled() {
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let subscribe_events = events.clone();
        let upload_events = events.clone();
        let enable_events = events.clone();
        let result = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("test runtime")
            .block_on(super::subscribe_and_upload(
                move || async move {
                    subscribe_events.borrow_mut().push("subscribe");
                    Ok(Some("sub-1"))
                },
                move |subscription| async move {
                    assert_eq!(subscription, "sub-1");
                    upload_events.borrow_mut().push("upload");
                    Ok(())
                },
                move || {
                    enable_events.borrow_mut().push("enable");
                    Ok(())
                },
            ));
        assert_eq!(result, Ok(true));
        assert_eq!(*events.borrow(), ["subscribe", "upload", "enable"]);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn declined_push_permission_skips_upload_and_enable() {
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let upload_events = events.clone();
        let enable_events = events.clone();
        let result = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("test runtime")
            .block_on(super::subscribe_and_upload(
                || async { Ok(None::<&str>) },
                move |_| async move {
                    upload_events.borrow_mut().push("upload");
                    Ok(())
                },
                move || {
                    enable_events.borrow_mut().push("enable");
                    Ok(())
                },
            ));
        assert_eq!(result, Ok(false));
        assert!(events.borrow().is_empty());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn missing_subscription_recovers_before_failing() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("test runtime");
        let recovered = runtime.block_on(super::resolve_or_recover_subscription(
            || async { Ok(None::<&str>) },
            || async { Ok(Some("recovered-sub")) },
        ));
        assert_eq!(recovered, Ok("recovered-sub"));

        let missing = runtime.block_on(super::resolve_or_recover_subscription(
            || async { Ok(None::<&str>) },
            || async { Ok(None::<&str>) },
        ));
        assert_eq!(missing, Err("push subscription missing".to_owned()));

        let failed = runtime.block_on(super::resolve_or_recover_subscription(
            || async { Ok(None::<&str>) },
            || async { Err("permission revoked".to_owned()) },
        ));
        assert_eq!(failed, Err("permission revoked".to_owned()));
    }

    #[test]
    fn failed_unsubscribe_on_sign_out_does_not_restore_push_flag() {
        assert!(!super::restore_push_flag_after_failure(
            super::ForgetIntent::SignOut,
            false
        ));
        assert!(super::restore_push_flag_after_failure(
            super::ForgetIntent::Settings,
            false
        ));
    }

    #[test]
    fn account_delete_never_restores_push_flag() {
        assert!(!super::restore_push_flag_after_failure(
            super::ForgetIntent::AccountDeleted,
            false
        ));
        assert!(!super::restore_push_flag_after_failure(
            super::ForgetIntent::AccountDeleted,
            true
        ));
    }

    #[test]
    fn week_card_starts_at_expanded_breakpoint() {
        assert!(!super::week_card_visible_at(839.0));
        assert!(super::week_card_visible_at(840.0));
    }

    #[test]
    fn saudi_setting_uses_umm_al_qura_fajr() -> Result<(), Box<dyn std::error::Error>> {
        let settings = Settings {
            location: Location::new(
                Some("riyadh".to_owned()),
                Some("SA".to_owned()),
                24.71,
                46.67,
            ),
            prayer_method: PrayerMethod::UmmAlQura,
            ..Settings::default()
        };
        let time =
            super::fajr_with_offset_lookup(WerdyDay::new(2026, 1, 1)?, &settings, 180, |_| 180)?
                .ok_or("no Fajr")?;
        assert!(time.abs_diff(5 * 60 + 14) <= 2);
        Ok(())
    }

    #[test]
    fn spring_forward_uses_offset_at_fajr() -> Result<(), Box<dyn std::error::Error>> {
        let day = WerdyDay::new(2026, 3, 29)?;
        let settings = Settings {
            location: Location::new(Some("paris".to_owned()), Some("FR".to_owned()), 48.86, 2.35),
            ..Settings::default()
        };
        let old = super::fajr_with_offset_lookup(day, &settings, 60, |_| 60)?.ok_or("no Fajr")?;
        let shifted =
            super::fajr_with_offset_lookup(day, &settings, 60, |_| 120)?.ok_or("no Fajr")?;
        assert_eq!(shifted, old + 60);
        assert_eq!(
            super::day_for_with_offset_lookup(
                day,
                (shifted / 60) as u8,
                (shifted % 60) as u8,
                60,
                &settings,
                |_| 120
            )?,
            day
        );
        Ok(())
    }

    #[test]
    fn uploaded_fajr_boundary_stays_at_the_real_utc_instant_during_a_clock_change()
    -> Result<(), Box<dyn std::error::Error>> {
        let date = WerdyDay::new(2026, 3, 29)?;
        let utc_midnight = date.days_since_unix_epoch() * werdy_core::DAY_MILLIS;
        let change = utc_midnight / 1000 + 3600;
        let settings = Settings {
            location: Location::new(Some("paris".to_owned()), Some("FR".to_owned()), 48.86, 2.35),
            ..Settings::default()
        };
        let (calendar_date, place) =
            super::calendar_parts(date, 0, &settings)?.ok_or("no place")?;
        let utc_fajr =
            werdy_calendar::fajr(calendar_date, place, Method::from(settings.prayer_method))
                .map_err(|error| format!("{error:?}"))?;
        let actual =
            super::boundary_start(
                date,
                &settings,
                |seconds| {
                    if seconds < change { 60 } else { 120 }
                },
            )?;
        assert_eq!(
            actual,
            utc_midnight + i64::from(utc_fajr.minutes_since_midnight()) * 60_000
        );
        assert!(actual / 1000 > change);
        Ok(())
    }

    #[test]
    fn autumn_back_uses_offset_at_fajr() -> Result<(), Box<dyn std::error::Error>> {
        let day = WerdyDay::new(2026, 10, 25)?;
        let settings = Settings {
            location: Location::new(Some("paris".to_owned()), Some("FR".to_owned()), 48.86, 2.35),
            ..Settings::default()
        };
        let old = super::fajr_with_offset_lookup(day, &settings, 120, |_| 120)?.ok_or("no Fajr")?;
        let shifted =
            super::fajr_with_offset_lookup(day, &settings, 120, |_| 60)?.ok_or("no Fajr")?;
        assert_eq!(old, shifted + 60);
        assert_eq!(
            super::day_for_with_offset_lookup(
                day,
                (shifted / 60) as u8,
                (shifted % 60) as u8,
                120,
                &settings,
                |_| 60
            )?,
            day
        );
        Ok(())
    }

    #[test]
    fn cairo_day_rolls_at_computed_fajr() -> Result<(), Box<dyn std::error::Error>> {
        let day = WerdyDay::new(2026, 10, 27)?;
        let time = fajr(
            Date::new(2026, 10, 27).map_err(|error| format!("{error:?}"))?,
            Place::new(30.04, 31.24, 120).map_err(|error| format!("{error:?}"))?,
            Method::EgyptianGeneralAuthority,
        )
        .map_err(|error| format!("{error:?}"))?
        .minutes_since_midnight();
        let settings = Settings {
            location: Location::new(
                Some("cairo".to_owned()),
                Some("EG".to_owned()),
                30.04,
                31.24,
            ),
            prayer_method: PrayerMethod::EgyptianGeneralAuthority,
            ..Settings::default()
        };
        assert_eq!(
            super::day_for(
                day,
                ((time - 1) / 60) as u8,
                ((time - 1) % 60) as u8,
                120,
                &settings
            )?,
            day.previous()?
        );
        assert_eq!(
            super::day_for(day, (time / 60) as u8, (time % 60) as u8, 120, &settings)?,
            day
        );
        Ok(())
    }

    #[test]
    fn no_location_keeps_calendar_midnight() -> Result<(), Box<dyn std::error::Error>> {
        let day = WerdyDay::new(2026, 10, 27)?;
        assert_eq!(super::day_for(day, 1, 0, 120, &Settings::default())?, day);
        Ok(())
    }

    #[test]
    fn place_without_fajr_uses_midnight_boundary() -> Result<(), Box<dyn std::error::Error>> {
        let day = WerdyDay::new(2026, 6, 21)?;
        let settings = Settings {
            location: Location::new(
                Some("london".to_owned()),
                Some("GB".to_owned()),
                51.51,
                -0.13,
            ),
            ..Settings::default()
        };
        assert_eq!(super::day_for(day, 1, 0, 60, &settings)?, day);
        Ok(())
    }

    #[test]
    fn cached_offset_preserves_last_valid_timezone_on_lookup_failure() {
        let cache = std::sync::atomic::AtomicI32::new(super::UNSET_OFFSET);
        assert_eq!(super::resolve_cached_offset(None, &cache), 0);
        assert_eq!(super::resolve_cached_offset(Some(120), &cache), 120);
        assert_eq!(super::resolve_cached_offset(None, &cache), 120);
        assert_eq!(super::resolve_cached_offset(Some(999), &cache), 120);
        assert_eq!(super::resolve_cached_offset(Some(180), &cache), 180);
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn android_reminder_capability_helpers_return_none_off_android() {
        assert_eq!(super::reminder_bypass_dnd(), None);
        assert_eq!(super::reminder_exact_alarms(), None);
        super::open_reminder_channel_settings();
        super::open_exact_alarm_settings();
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;
    use std::rc::Rc;

    use wasm_bindgen::{JsCast, closure::Closure};
    use werdy_store::{OwnerData, Store, StoreError, from_json, to_json};

    pub struct WatchHandle {
        window: Option<web_sys::Window>,
        document: Option<web_sys::Document>,
        clock: Closure<dyn FnMut(web_sys::Event)>,
        storage: Closure<dyn FnMut(web_sys::StorageEvent)>,
        resize: Closure<dyn FnMut(web_sys::Event)>,
        _timer: Closure<dyn FnMut()>,
        interval: Option<i32>,
    }

    impl Drop for WatchHandle {
        fn drop(&mut self) {
            if let Some(window) = &self.window {
                let _ = window.remove_event_listener_with_callback(
                    "focus",
                    self.clock.as_ref().unchecked_ref(),
                );
                let _ = window.remove_event_listener_with_callback(
                    "storage",
                    self.storage.as_ref().unchecked_ref(),
                );
                let _ = window.remove_event_listener_with_callback(
                    "resize",
                    self.resize.as_ref().unchecked_ref(),
                );
                if let Some(interval) = self.interval {
                    window.clear_interval_with_handle(interval);
                }
            }
            if let Some(document) = &self.document {
                let _ = document.remove_event_listener_with_callback(
                    "visibilitychange",
                    self.clock.as_ref().unchecked_ref(),
                );
            }
        }
    }

    pub fn watch_changes(
        key: &'static str,
        on_clock: impl FnMut() + 'static,
        mut on_storage: impl FnMut() + 'static,
        mut on_resize: impl FnMut() + 'static,
    ) -> WatchHandle {
        let on_clock = Rc::new(RefCell::new(on_clock));
        let clock_event = on_clock.clone();
        let clock = Closure::wrap(
            Box::new(move |_: web_sys::Event| (clock_event.borrow_mut())()) as Box<dyn FnMut(_)>,
        );
        let storage = Closure::wrap(Box::new(move |event: web_sys::StorageEvent| {
            if event.key().as_deref() == Some(key) {
                on_storage();
            }
        }) as Box<dyn FnMut(_)>);
        let resize =
            Closure::wrap(Box::new(move |_: web_sys::Event| on_resize()) as Box<dyn FnMut(_)>);
        let timer = Closure::wrap(Box::new(move || (on_clock.borrow_mut())()) as Box<dyn FnMut()>);
        let window = web_sys::window();
        let document = window.as_ref().and_then(web_sys::Window::document);
        let interval = window.as_ref().and_then(|window| {
            let _ =
                window.add_event_listener_with_callback("focus", clock.as_ref().unchecked_ref());
            let _ = window
                .add_event_listener_with_callback("storage", storage.as_ref().unchecked_ref());
            let _ =
                window.add_event_listener_with_callback("resize", resize.as_ref().unchecked_ref());
            window
                .set_interval_with_callback_and_timeout_and_arguments_0(
                    timer.as_ref().unchecked_ref(),
                    60_000,
                )
                .ok()
        });
        if let Some(document) = &document {
            let _ = document.add_event_listener_with_callback(
                "visibilitychange",
                clock.as_ref().unchecked_ref(),
            );
        }
        WatchHandle {
            window,
            document,
            clock,
            storage,
            resize,
            _timer: timer,
            interval,
        }
    }

    /// Store backed by the browser's localStorage.
    pub struct LocalStore {
        key: &'static str,
        /// Another tab can change the key, so the text is read again each time.
        watch: werdy_store::TextWatch,
    }

    impl LocalStore {
        pub fn new(key: &'static str) -> Self {
            Self {
                key,
                watch: werdy_store::TextWatch::default(),
            }
        }

        fn read(&self) -> Result<Option<String>, StoreError> {
            storage()?
                .get_item(self.key)
                .map_err(|error| StoreError::Backend(format!("{error:?}")))
        }
    }

    fn storage() -> Result<web_sys::Storage, StoreError> {
        web_sys::window()
            .ok_or_else(|| StoreError::Backend("no window".to_owned()))?
            .local_storage()
            .map_err(|error| StoreError::Backend(format!("{error:?}")))?
            .ok_or_else(|| StoreError::Backend("no localStorage".to_owned()))
    }

    impl Store for LocalStore {
        fn load(&self) -> Result<Option<OwnerData>, StoreError> {
            self.read()?.as_deref().map(from_json).transpose()
        }

        fn save(&self, data: &OwnerData) -> Result<(), StoreError> {
            self.save_json(data, &to_json(data)?)
        }

        fn save_json(&self, _data: &OwnerData, json: &str) -> Result<(), StoreError> {
            storage()?
                .set_item(self.key, json)
                .map_err(|error| StoreError::Backend(format!("{error:?}")))?;
            self.watch.wrote(json);
            Ok(())
        }

        fn records_token(&self) -> Option<u64> {
            let text = self.read().ok()?;
            Some(self.watch.read(text.as_deref()))
        }

        fn saved_token(&self) -> Option<u64> {
            self.watch.saved()
        }
    }
}

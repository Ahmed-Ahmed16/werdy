//! The werdy app. Web first (ADR 0029); the same code later builds for Android.

#![forbid(unsafe_code)]

mod account;
mod adhkar;
mod cohort;
mod consistency_data;
mod demo;
mod editor_data;
mod i18n;
mod links;
mod location;
#[cfg(not(target_arch = "wasm32"))]
mod native_index;
#[cfg(any(test, target_os = "android"))]
mod phone_warnings;
mod platform;
#[cfg(test)]
mod pwa_check;
mod quran;
#[cfg(any(test, target_arch = "wasm32"))]
mod reminder_card;
#[cfg(any(test, target_os = "android", target_arch = "wasm32"))]
mod reminders;
mod sheet_view;
mod starter;
mod state;
mod ui;
mod whats_new;

#[cfg(test)]
mod style_check;

fn main() {
    // The Android webview opens a start page of our own, with the same splash
    // as the web (issue 440).
    #[cfg(feature = "mobile")]
    dioxus::LaunchBuilder::new()
        .with_cfg(dioxus::mobile::Config::new().with_custom_index(ui::native_start_page()))
        .launch(ui::App);
    // On the web, a saved value that outgrew localStorage lives in IndexedDB
    // and loads before the app reads it (#542).
    #[cfg(all(not(feature = "mobile"), target_arch = "wasm32"))]
    wasm_bindgen_futures::spawn_local(async {
        platform::storage_ready().await;
        dioxus::launch(ui::App);
    });
    #[cfg(all(not(feature = "mobile"), not(target_arch = "wasm32")))]
    dioxus::launch(ui::App);
}

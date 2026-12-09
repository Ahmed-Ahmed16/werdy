//! The werdy app. Web first (ADR 0029); the same code later builds for Android.

#![forbid(unsafe_code)]

mod account;
mod cohort;
mod consistency_data;
mod demo;
mod editor_data;
mod i18n;
mod links;
mod location;
#[cfg(any(test, target_os = "android"))]
mod phone_warnings;
mod platform;
#[cfg(test)]
mod pwa_check;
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
    dioxus::launch(ui::App);
}

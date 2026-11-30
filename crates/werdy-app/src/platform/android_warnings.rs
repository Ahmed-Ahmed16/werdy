//! Calls into the Kotlin flag warning job (`FlagAlerts.kt`). See
//! `crate::phone_warnings` for what is decided on the Rust side.
use crate::{
    account::config,
    i18n::{Language, Texts},
    phone_warnings::{self, PhoneStatus},
    reminders,
};

use super::android_bridge as bridge;

fn new_plugin() -> Result<bridge::FlagAlerts, String> {
    bridge::new_plugin("com.ahmedhossam.werdy.warnings.FlagAlerts")
        .map(bridge::FlagAlerts::from_global_ref)
}

fn jni_reply(reply: Result<String, String>) -> Result<String, String> {
    reply.inspect_err(|_| bridge::clear_exception())
}

pub(super) fn enable(token: &str) -> Result<(), String> {
    let json = phone_warnings::enable_payload(config::SUPABASE_URL, config::SUPABASE_KEY, token)?;
    reminders::ok_reply(&jni_reply(bridge::enableWarnings(&new_plugin()?, json))?)
}

pub(super) fn disable() -> Result<(), String> {
    reminders::ok_reply(&jni_reply(bridge::disableWarnings(&new_plugin()?))?)
}

pub(super) fn status() -> Result<PhoneStatus, String> {
    phone_warnings::status_reply(&jni_reply(bridge::warningStatus(&new_plugin()?))?)
}

/// Saves the notification texts in the app language, so a closed app still
/// posts them in the language the person chose.
pub(super) fn save_texts(texts: &Texts, language: Language) -> Result<(), String> {
    let json = serde_json::to_string(&phone_warnings::phone_texts(texts, language))
        .map_err(|error| error.to_string())?;
    reminders::ok_reply(&jni_reply(bridge::warningTexts(&new_plugin()?, json))?)
}

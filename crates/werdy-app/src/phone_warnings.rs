//! Flag warnings as Android notifications while the app is closed (#238).
//!
//! A JobScheduler job in Kotlin asks the server about every 30 minutes with a
//! device token, so no push service and no Google services are needed (#85).
//! This module holds the parts Rust decides: the texts the phone shows, the
//! message that turns the job on, and how bridge replies are read. The server
//! decides which warnings are new (`werdy_flag_device_poll`).

use serde::{Deserialize, Serialize};

use crate::i18n::{Language, Texts};

/// Texts the phone keeps so the job can post a notification without Rust.
#[derive(Debug, PartialEq, Serialize)]
pub struct PhoneTexts {
    pub channel_name: String,
    pub title: String,
    pub student: String,
    pub watcher: String,
}

/// A watcher notification never names the student; the name stays in the app.
pub fn phone_texts(texts: &Texts, language: Language) -> PhoneTexts {
    PhoneTexts {
        channel_name: texts.get(language, "flag-warning-settings", &[]),
        title: texts.get(language, "flag-phone-title", &[]),
        student: texts.get(language, "flag-warning-student", &[]),
        watcher: texts.get(language, "flag-warning-watcher", &[]),
    }
}

#[derive(Serialize)]
struct Enable<'a> {
    url: &'a str,
    key: &'a str,
    token: &'a str,
}

/// The message that saves the device token and starts the job. The token
/// must be the 64 hex characters the server makes.
pub fn enable_payload(url: &str, key: &str, token: &str) -> Result<String, String> {
    if !url.starts_with("https://") {
        return Err("warning server address must use https".into());
    }
    if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("invalid warning device token".into());
    }
    serde_json::to_string(&Enable { url, key, token }).map_err(|error| error.to_string())
}

/// Whether the job runs on this phone and whether Android lets it notify.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PhoneStatus {
    pub enabled: bool,
    pub allowed: bool,
}

#[derive(Deserialize)]
struct StatusReply {
    enabled: Option<bool>,
    allowed: Option<bool>,
    error: Option<String>,
}

pub fn status_reply(json: &str) -> Result<PhoneStatus, String> {
    let reply: StatusReply = serde_json::from_str(json).map_err(|error| error.to_string())?;
    if let Some(error) = reply.error {
        return Err(error);
    }
    match (reply.enabled, reply.allowed) {
        (Some(enabled), Some(allowed)) => Ok(PhoneStatus { enabled, allowed }),
        _ => Err("Android did not return warning status".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn arabic_texts_come_first_and_keep_the_student_name_out() {
        let texts = Texts::load();
        let arabic = phone_texts(&texts, Language::Arabic);
        assert_eq!(arabic.title, "وِردي");
        assert_eq!(arabic.channel_name, "تنبيهات نقص التسجيل");
        assert_eq!(arabic.student, "تسجيل بعض الأيام الأخيرة ناقص. راجع وردك.");
        assert_eq!(arabic.watcher, "تسجيل أحد الطلاب ناقص. راجع صفحة الدعم.");
        let english = phone_texts(&texts, Language::English);
        assert_eq!(english.title, "werdy");
        assert_eq!(
            english.watcher,
            "A student is missing marks. Check Support."
        );
    }

    #[test]
    fn texts_reach_the_phone_with_the_field_names_kotlin_reads() {
        let json = serde_json::to_value(phone_texts(&Texts::load(), Language::English)).unwrap();
        for field in ["channel_name", "title", "student", "watcher"] {
            assert!(
                json[field].as_str().is_some_and(|text| !text.is_empty()),
                "{field}"
            );
        }
    }

    #[test]
    fn enable_payload_carries_server_and_token() {
        let json =
            enable_payload("https://example.supabase.co", "sb_publishable_x", TOKEN).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["url"], "https://example.supabase.co");
        assert_eq!(value["key"], "sb_publishable_x");
        assert_eq!(value["token"], TOKEN);
    }

    #[test]
    fn enable_payload_refuses_a_bad_token_or_plain_http() {
        assert!(enable_payload("https://a.co", "k", "short").is_err());
        assert!(enable_payload("https://a.co", "k", &"g".repeat(64)).is_err());
        assert!(enable_payload("http://a.co", "k", TOKEN).is_err());
    }

    #[test]
    fn status_reply_reads_state_and_errors() {
        assert_eq!(
            status_reply(r#"{"enabled":true,"allowed":false}"#),
            Ok(PhoneStatus {
                enabled: true,
                allowed: false
            })
        );
        assert_eq!(status_reply(r#"{"error":"boom"}"#), Err("boom".into()));
        assert!(status_reply(r#"{"ok":true}"#).is_err());
        assert!(status_reply("not json").is_err());
    }
}

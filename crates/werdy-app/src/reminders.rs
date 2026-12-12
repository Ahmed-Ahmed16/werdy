//! Notification payloads and local time conversion, independent of Android.
use fluent_bundle::FluentValue;
use serde::Serialize;
use werdy_core::WerdyDay;
#[cfg(any(test, target_os = "android"))]
use werdy_reminders::Notification;
use werdy_reminders::{Plan, Target};
#[cfg(any(test, target_os = "android"))]
use werdy_store::DeedName;
use werdy_store::{ClockTime, OwnerData};

use crate::i18n::{Language, Texts};

#[derive(Debug, Serialize)]
#[cfg(any(test, target_os = "android"))]
pub struct Alarm {
    pub id: String,
    pub epoch_millis: i64,
    pub title: String,
    pub body: String,
    /// A prayer reminder's picture: the sky at that hour in the owner's
    /// palette, drawn by `cargo xtask icons` as `notify_<palette>_<prayer>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[cfg(any(test, target_os = "android"))]
pub struct Picture {
    pub palette: &'static str,
    pub prayer: String,
}

#[cfg(any(test, target_os = "android"))]
fn picture(owner: &OwnerData, target: &Target) -> Option<Picture> {
    match target {
        // The five prayers carry a sky picture.
        Target::Slot(slot) if werdy_core::Prayer::from_slot(slot).is_some() => Some(Picture {
            palette: owner.settings.palette.code(),
            prayer: slot.0.clone(),
        }),
        _ => None,
    }
}

#[derive(Debug, Serialize)]
#[cfg(any(test, target_os = "android"))]
pub struct Payload {
    pub channel_name: String,
    pub notifications: Vec<Alarm>,
}

#[derive(Debug, Serialize)]
#[cfg(any(test, target_arch = "wasm32"))]
pub struct PushReminder {
    pub id: String,
    pub send_at_ms: i64,
    pub title: String,
    pub body: String,
    pub topic: String,
}

/// Builds a server replacement with prayer names and the streak nudge only,
/// never deed names or counts.
#[cfg(any(test, target_arch = "wasm32"))]
pub fn web_batch(
    owner: &OwnerData,
    plan: &Plan,
    texts: &Texts,
    epoch_at: impl Fn(WerdyDay, u16) -> Result<Option<i64>, String>,
) -> Result<Vec<PushReminder>, String> {
    let language = Language::from_code(&owner.settings.language);
    let mut batch = Vec::new();
    for notice in &plan.notifications {
        if notice.target == Target::Streak {
            let Some(send_at_ms) = epoch_at(notice.date, notice.minute)? else {
                continue;
            };
            batch.push(PushReminder {
                id: notice.id.clone(),
                send_at_ms,
                title: texts.get(language, "streak-reminder-title", &[]),
                body: texts.get(language, "streak-reminder-body", &[]),
                topic: push_topic("streak", &notice.id),
            });
            continue;
        }
        let Target::Slot(slot) = &notice.target else {
            continue;
        };
        if werdy_core::Prayer::from_slot(slot).is_none() {
            continue;
        }
        let Some(send_at_ms) = epoch_at(notice.date, notice.minute)? else {
            continue;
        };
        let prayer = slot_name(owner, notice.werdy_day, slot, texts, language);
        batch.push(PushReminder {
            id: notice.id.clone(),
            send_at_ms,
            title: texts.get(language, "reminders-push-title", &[]),
            body: texts.get(
                language,
                "reminders-push-body",
                &[("prayer", FluentValue::from(prayer))],
            ),
            topic: push_topic(&slot.0, &notice.id),
        });
    }
    if let Some(last) = batch.last_mut() {
        let notice = plan
            .notifications
            .iter()
            .find(|notice| notice.id == last.id)
            .ok_or_else(|| "missing final reminder".to_owned())?;
        last.body = match &notice.target {
            Target::Slot(slot) => {
                let prayer = slot_name(owner, notice.werdy_day, slot, texts, language);
                texts.get(
                    language,
                    "reminders-push-last",
                    &[("prayer", FluentValue::from(prayer))],
                )
            }
            Target::Streak => texts.get(language, "streak-reminder-push-last", &[]),
            Target::Deed(_) => return Err("missing final prayer".to_owned()),
        };
    }
    Ok(batch)
}

/// The last reminder batch sent for this tab's push subscription, so a save
/// that leaves every web reminder as it was sends nothing (#447).
#[cfg(any(test, target_arch = "wasm32"))]
#[derive(Debug, Default)]
pub struct SentBatch(Option<u64>);

#[cfg(any(test, target_arch = "wasm32"))]
impl SentBatch {
    /// Names one upload: the account, the subscription and every reminder.
    pub fn key(generation: u64, endpoint: &str, batch: &[PushReminder]) -> Option<u64> {
        use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
        let text = serde_json::to_string(&(generation, endpoint, batch)).ok()?;
        Some(BuildHasherDefault::<DefaultHasher>::default().hash_one(text))
    }

    /// Whether this upload is the one the server got last from this tab.
    pub fn is_sent(&self, key: Option<u64>) -> bool {
        key.is_some() && self.0 == key
    }

    /// Notes an upload the server accepted.
    pub fn sent(&mut self, key: Option<u64>) {
        self.0 = key;
    }

    /// The server's copy changed another way, so the next upload goes out.
    pub fn forget(&mut self) {
        self.0 = None;
    }
}

/// The name of a reminder's slot, as the sheet names that section on the
/// day: on a Friday whose Dhuhr section is the Jumuah section, the Dhuhr
/// reminder says Jumuah (decision 0066).
#[cfg(any(test, target_arch = "wasm32", target_os = "android"))]
fn slot_name(
    owner: &OwnerData,
    day: WerdyDay,
    slot: &werdy_core::SlotKey,
    texts: &Texts,
    language: Language,
) -> String {
    let jumuah =
        werdy_core::Prayer::Dhuhr.is_slot(slot) && crate::starter::jumuah_section_on(owner, day);
    texts.get(
        language,
        &crate::sheet_view::section_name_key(slot, jumuah),
        &[],
    )
}

#[cfg(any(test, target_arch = "wasm32"))]
fn push_topic(prayer: &str, id: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let hash = id.bytes().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    });
    let bytes = hash.to_be_bytes();
    let mut output = String::with_capacity(prayer.len() + 12);
    output.push_str(prayer);
    output.push('-');
    for chunk in bytes.chunks(3) {
        let value = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        output.push(ALPHABET[((value >> 18) & 63) as usize] as char);
        output.push(ALPHABET[((value >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            output.push(ALPHABET[((value >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            output.push(ALPHABET[(value & 63) as usize] as char);
        }
    }
    output
}

/// Omits notifications in a clock gap. Other conversion errors remain errors.
#[cfg(any(test, target_os = "android"))]
pub fn payload(
    owner: &OwnerData,
    plan: &Plan,
    texts: &Texts,
    epoch_at: impl Fn(WerdyDay, u16) -> Result<Option<i64>, String>,
) -> Result<Payload, String> {
    let language = Language::from_code(&owner.settings.language);
    let mut notifications = Vec::new();
    for notice in &plan.notifications {
        let Some(epoch_millis) = epoch_at(notice.date, notice.minute)? else {
            continue;
        };
        let (title, body) = notification_text(owner, notice, texts);
        notifications.push(Alarm {
            id: notice.id.clone(),
            epoch_millis,
            title,
            body,
            picture: picture(owner, &notice.target),
        });
    }
    Ok(Payload {
        channel_name: texts.get(language, "reminders-title", &[]),
        notifications,
    })
}

#[cfg(any(test, target_os = "android"))]
fn notification_text(owner: &OwnerData, notice: &Notification, texts: &Texts) -> (String, String) {
    let language = Language::from_code(&owner.settings.language);
    let name = match &notice.target {
        Target::Slot(slot) => slot_name(owner, notice.werdy_day, slot, texts, language),
        Target::Deed(id) => deed_name(owner, *id, texts),
        Target::Streak => {
            return (
                texts.get(language, "streak-reminder-title", &[]),
                texts.get(language, "streak-reminder-body", &[]),
            );
        }
    };
    let mut names: Vec<_> = notice
        .deeds
        .iter()
        .take(3)
        .map(|id| short(&deed_name(owner, *id, texts), 60))
        .collect();
    if notice.deeds.len() > 3 {
        names.push(texts.get_with_digits(
            language,
            owner.settings.digits,
            "reminders-more",
            &[("count", FluentValue::from((notice.deeds.len() - 3) as i64))],
        ));
    }
    let separator = texts.get(language, "reminders-list-separator", &[]);
    let title = texts.get(
        language,
        "reminders-notification-title",
        &[("name", FluentValue::from(short(&name, 80)))],
    );
    let body = texts.get(
        language,
        "reminders-notification-body",
        &[("deeds", FluentValue::from(names.join(&separator)))],
    );
    (title, body)
}

#[cfg(any(test, target_os = "android"))]
fn deed_name(owner: &OwnerData, id: werdy_core::DeedId, texts: &Texts) -> String {
    let language = Language::from_code(&owner.settings.language);
    match owner.names.get(&id) {
        Some(DeedName::Text(name)) => name.clone(),
        Some(DeedName::Key(key)) => {
            texts.get_with_digits(language, owner.settings.digits, key, &[])
        }
        None => texts.get(language, "deeds-name-unavailable", &[]),
    }
}

#[cfg(any(test, target_os = "android"))]
fn short(text: &str, limit: usize) -> String {
    let mut chars = text.chars();
    let mut short: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        short.push('…');
    }
    short
}

pub fn parse_time(text: &str) -> Option<ClockTime> {
    let (hour, minute) = text.split_once(':')?;
    ClockTime::new(hour.parse().ok()?, minute.parse().ok()?).ok()
}

pub fn time_value(time: ClockTime) -> String {
    format!("{:02}:{:02}", time.minutes() / 60, time.minutes() % 60)
}

#[cfg(test)]
mod tests;

#[derive(serde::Deserialize)]
#[cfg(any(test, target_os = "android"))]
struct Reply {
    ok: Option<bool>,
    allowed: Option<bool>,
    enabled: Option<bool>,
    #[serde(rename = "bypassDnd")]
    bypass_dnd: Option<bool>,
    #[serde(rename = "exactAlarms")]
    exact_alarms: Option<bool>,
    #[serde(rename = "hasChannels")]
    has_channels: Option<bool>,
    error: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg(any(test, target_os = "android"))]
pub struct DeviceCapabilities {
    pub enabled: bool,
    pub allowed: bool,
    pub bypass_dnd: Option<bool>,
    pub exact_alarms: Option<bool>,
}

#[cfg(any(test, target_os = "android"))]
fn reply(json: &str) -> Result<Reply, String> {
    let reply: Reply = serde_json::from_str(json).map_err(|error| error.to_string())?;
    if let Some(error) = reply.error {
        return Err(error);
    }
    Ok(reply)
}

#[cfg(any(test, target_os = "android"))]
pub fn ok_reply(json: &str) -> Result<(), String> {
    if reply(json)?.ok == Some(true) {
        Ok(())
    } else {
        Err("Android did not accept reminder operation".into())
    }
}

#[cfg(any(test, target_os = "android"))]
pub fn device_capabilities_reply(json: &str) -> Result<DeviceCapabilities, String> {
    let reply = reply(json)?;
    let (enabled, allowed) = reply
        .enabled
        .zip(reply.allowed)
        .ok_or_else(|| "Android did not return the reminder setting and permission".to_owned())?;
    let bypass_dnd = if reply.has_channels == Some(false) {
        None
    } else {
        reply.bypass_dnd
    };
    Ok(DeviceCapabilities {
        enabled,
        allowed,
        bypass_dnd,
        exact_alarms: reply.exact_alarms,
    })
}

#[cfg(any(test, target_os = "android"))]
pub fn device_status_reply(json: &str) -> Result<(bool, bool), String> {
    let status = device_capabilities_reply(json)?;
    Ok((status.enabled, status.allowed))
}

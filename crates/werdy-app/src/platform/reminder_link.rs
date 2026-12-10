use werdy_core::SlotKey;

fn reminder_value(part: &str) -> Option<&str> {
    let (key, value) = part.split_once('=').unwrap_or((part, ""));
    (key == "reminder").then_some(value)
}

pub(super) fn reminder_from_query(query: &str) -> Option<SlotKey> {
    let mut values = query
        .strip_prefix('?')
        .unwrap_or(query)
        .split('&')
        .filter_map(reminder_value);
    let prayer = values.next()?;
    if values.next().is_some() {
        return None;
    }
    reminder_prayer(prayer)
}

pub(crate) fn reminder_prayer(prayer: &str) -> Option<SlotKey> {
    match prayer {
        "fajr" | "dhuhr" | "asr" | "maghrib" | "isha" => Some(SlotKey(prayer.to_owned())),
        _ => None,
    }
}

pub(super) fn address_without_reminder(path: &str, query: &str, hash: &str) -> Option<String> {
    let parts = query.strip_prefix('?').unwrap_or(query).split('&');
    if !parts.clone().any(|part| reminder_value(part).is_some()) {
        return None;
    }
    let kept: Vec<_> = parts
        .filter(|part| reminder_value(part).is_none())
        .collect();
    Some(if kept.is_empty() {
        format!("{path}{hash}")
    } else {
        format!("{path}?{}{hash}", kept.join("&"))
    })
}

#[cfg(test)]
mod tests {
    use super::{SlotKey, address_without_reminder, reminder_from_query};

    #[test]
    fn only_one_exact_prayer_reminder_is_accepted() {
        for prayer in ["fajr", "dhuhr", "asr", "maghrib", "isha"] {
            let query = format!("?demo&reminder={prayer}&share=example");
            assert_eq!(
                reminder_from_query(&query),
                Some(SlotKey(prayer.to_owned()))
            );
        }
        for query in [
            "",
            "?Reminder=fajr",
            "?reminder=Fajr",
            "?reminder=morning",
            "?reminder=%66ajr",
            "?reminder=fajr=",
            "?reminder=",
            "?reminder",
            "?reminder=fajr&reminder=fajr",
            "?reminder=dhuhr&reminder=asr",
            "?reminder&reminder=fajr",
        ] {
            assert_eq!(reminder_from_query(query), None, "{query}");
        }
    }

    #[test]
    fn cleaning_a_reminder_keeps_the_other_query_parts_and_hash() {
        assert_eq!(
            address_without_reminder(
                "/werdy/",
                "?demo&reminder=fajr&share=a%2Bb&reminder&other=reminder&Reminder=asr",
                "#today",
            ),
            Some("/werdy/?demo&share=a%2Bb&other=reminder&Reminder=asr#today".to_owned())
        );
        assert_eq!(
            address_without_reminder("/werdy/", "?reminder=unknown", "#today"),
            Some("/werdy/#today".to_owned())
        );
        assert_eq!(
            address_without_reminder("/werdy/", "?demo&other=reminder", "#today"),
            None
        );
    }
}

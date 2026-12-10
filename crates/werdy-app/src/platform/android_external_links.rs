#[cfg(target_os = "android")]
use super::android_bridge as bridge;

const OPEN_ERROR: &str = "Could not open external link";

#[cfg(target_os = "android")]
pub(super) fn open(url: &str) -> Result<(), String> {
    let reference = bridge::new_plugin("com.ahmedhossam.werdy.links.ExternalLinks")?;
    let plugin = bridge::ExternalLinks::from_global_ref(reference);
    let reply = bridge::openUrl(&plugin, url.to_owned()).map_err(|_| {
        bridge::clear_exception();
        OPEN_ERROR.to_owned()
    })?;
    open_url_reply(&reply)
}

fn open_url_reply(reply: &str) -> Result<(), String> {
    let opened = serde_json::from_str::<serde_json::Value>(reply)
        .is_ok_and(|reply| reply["ok"].as_bool() == Some(true));
    if opened {
        Ok(())
    } else {
        Err(OPEN_ERROR.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::open_url_reply;

    #[test]
    fn confirms_only_successful_launches() {
        assert_eq!(open_url_reply(r#"{"ok":true}"#), Ok(()));

        for reply in [
            r#"{"ok":false}"#,
            r#"{"error":"Could not open https://example.org/private"}"#,
            "invalid reply",
        ] {
            assert_eq!(
                open_url_reply(reply),
                Err("Could not open external link".to_owned())
            );
        }
    }
}

//! The home screen icon follows the palette on Android (decision 0071). The
//! manifest has one launcher entry per palette, written by `cargo xtask icons`;
//! the Kotlin side turns on the chosen one when werdy leaves the screen.

#[cfg(target_os = "android")]
use super::android_bridge as bridge;
use werdy_store::Palette;

const CHANGE_ERROR: &str = "Could not change the app icon";

#[cfg(target_os = "android")]
pub(super) fn use_palette(palette: Palette) -> Result<(), String> {
    use std::sync::Mutex;

    // The look effect runs on every theme or language change too; only a new
    // palette needs a call.
    static LAST: Mutex<Option<Palette>> = Mutex::new(None);
    let mut last = LAST.lock().map_err(|_| CHANGE_ERROR.to_owned())?;
    if *last == Some(palette) {
        return Ok(());
    }
    let reference = bridge::new_plugin("com.ahmedhossam.werdy.launcher.LauncherIcon")?;
    let plugin = bridge::LauncherIcon::from_global_ref(reference);
    let reply = bridge::usePalette(&plugin, request(palette)).map_err(|_| {
        bridge::clear_exception();
        CHANGE_ERROR.to_owned()
    })?;
    change_reply(&reply)?;
    *last = Some(palette);
    Ok(())
}

/// The request for the Kotlin side: the wanted palette and every palette, the
/// default first, so it knows which entries to turn off.
fn request(palette: Palette) -> String {
    let palettes: Vec<&str> = Palette::ALL.iter().map(|palette| palette.code()).collect();
    serde_json::json!({ "palette": palette.code(), "palettes": palettes }).to_string()
}

fn change_reply(reply: &str) -> Result<(), String> {
    let changed = serde_json::from_str::<serde_json::Value>(reply)
        .is_ok_and(|reply| reply["ok"].as_bool() == Some(true));
    if changed {
        Ok(())
    } else {
        Err(CHANGE_ERROR.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::{change_reply, request};
    use werdy_store::Palette;

    const MANIFEST: &str = include_str!("../../assets/icon/AndroidManifest.xml");

    #[test]
    fn request_names_the_palette_and_every_palette_default_first() {
        let sky = Palette::from_code("sky").expect("sky palette");
        let sent: serde_json::Value = serde_json::from_str(&request(sky)).unwrap();
        assert_eq!(sent["palette"], "sky");
        assert_eq!(
            sent["palettes"],
            serde_json::json!(["gold", "fajr", "green", "cream", "sky", "gray"])
        );
        assert_eq!(sent["palettes"][0], Palette::default().code());
    }

    #[test]
    fn every_palette_has_a_launcher_entry_and_only_the_default_starts_on() {
        for &palette in Palette::ALL {
            let entry = format!(
                "android:name=\"com.ahmedhossam.werdy.icon.{}\"",
                palette.code()
            );
            let start = MANIFEST
                .find(&entry)
                .unwrap_or_else(|| panic!("no launcher entry for {palette:?}"));
            let tag = &MANIFEST[start..start + MANIFEST[start..].find('>').unwrap()];
            let on = palette == Palette::default();
            assert!(
                tag.contains(&format!("android:enabled=\"{on}\"")),
                "{palette:?} should start {}",
                if on { "on" } else { "off" }
            );
        }
    }

    #[test]
    fn confirms_only_accepted_changes() {
        assert_eq!(change_reply(r#"{"ok":true}"#), Ok(()));
        for reply in [r#"{"ok":false}"#, r#"{"error":"x"}"#, "not json"] {
            assert_eq!(
                change_reply(reply),
                Err("Could not change the app icon".to_owned())
            );
        }
    }
}

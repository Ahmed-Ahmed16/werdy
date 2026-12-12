//! Colour palettes (issue #443). `data/palettes.toml` defines every palette
//! once; `cargo xtask palettes` turns it into `palettes.gen.rs`, which this
//! module includes. Adding a palette never touches this file.

use std::fmt;
use std::hash::{Hash, Hasher};

use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize, Serializer};

/// One palette as the data file defines it.
#[derive(Debug, Eq, PartialEq)]
pub struct PaletteSpec {
    /// The saved and synced code, such as `gold`.
    pub code: &'static str,
    /// The English name the design docs use.
    pub name: &'static str,
    /// The three sample colours Settings shows beside the label.
    pub swatch: [&'static str; 3],
    /// The `bg` token in the light and the dark theme: the canvas colour the
    /// browser shows around the app and while it starts.
    pub background: (&'static str, &'static str),
    /// Light value of each token in [`TOKEN_NAMES`], in the same order.
    pub light: &'static [&'static str],
    /// Dark value of each token in [`TOKEN_NAMES`], in the same order.
    pub dark: &'static [&'static str],
}

impl PaletteSpec {
    /// Every token as `(name, light, dark)`.
    pub fn tokens(
        &self,
    ) -> impl Iterator<Item = (&'static str, &'static str, &'static str)> + use<> {
        TOKEN_NAMES
            .iter()
            .zip(self.light)
            .zip(self.dark)
            .map(|((name, light), dark)| (*name, *light, *dark))
    }
}

/// Colour family, independent of the light or dark theme. Saved and synced
/// as its code. A code this build does not know is refused, so sync keeps
/// a newer device's palette row unread until an update knows it.
#[derive(Clone, Copy)]
pub struct Palette(&'static PaletteSpec);

include!("palettes.gen.rs");

impl Palette {
    /// The palette saved under `code`, if this build knows it.
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|palette| palette.code() == code)
    }

    /// The saved and synced code, such as `gold`.
    pub fn code(self) -> &'static str {
        self.0.code
    }

    /// Everything the data file says about this palette.
    pub fn spec(self) -> &'static PaletteSpec {
        self.0
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl PartialEq for Palette {
    fn eq(&self, other: &Self) -> bool {
        self.code() == other.code()
    }
}

impl Eq for Palette {}

impl Hash for Palette {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.code().hash(state);
    }
}

impl fmt::Debug for Palette {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Palette").field(&self.code()).finish()
    }
}

impl Serialize for Palette {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.code())
    }
}

impl<'de> Deserialize<'de> for Palette {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = String::deserialize(deserializer)?;
        Self::from_code(&code).ok_or_else(|| de::Error::unknown_variant(&code, CODES))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn every_palette_has_a_unique_code_the_server_accepts() {
        assert_eq!(Palette::ALL.len(), CODES.len());
        for (index, palette) in Palette::ALL.iter().enumerate() {
            let code = palette.code();
            assert_eq!(CODES[index], code);
            assert!((1..=32).contains(&code.len()), "{code}");
            assert!(code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'));
            assert_eq!(Palette::from_code(code), Some(*palette));
            assert_eq!(
                Palette::ALL
                    .iter()
                    .filter(|other| other.code() == code)
                    .count(),
                1
            );
        }
    }

    #[test]
    fn every_palette_sets_every_token_and_its_background() {
        for palette in Palette::ALL {
            let spec = palette.spec();
            assert_eq!(spec.light.len(), TOKEN_NAMES.len(), "{}", spec.code);
            assert_eq!(spec.dark.len(), TOKEN_NAMES.len(), "{}", spec.code);
            let bg = spec.tokens().find(|(name, ..)| *name == "bg").unwrap();
            assert_eq!(spec.background, (bg.1, bg.2));
        }
    }

    #[test]
    fn the_default_is_gold() {
        assert_eq!(Palette::default().code(), "gold");
    }

    #[test]
    fn the_server_migration_accepts_the_same_codes() {
        let migration =
            include_str!("../../../supabase/migrations/20261212010000_palette_any_code.sql");
        assert!(migration.contains("'^[a-z_]{1,32}$'"));
        // The flat validator (#451) sorts after that migration and must keep
        // the same rule.
        let flat = include_str!(
            "../../../supabase/migrations/20261212100200_palette_any_code_flat.sql"
        );
        assert!(flat.contains("'^[a-z_]{1,32}$'"));
    }

    #[test]
    fn unknown_codes_are_refused_like_an_unknown_enum_variant() {
        let error = serde_json::from_str::<Palette>("\"purple\"").unwrap_err();
        assert!(
            error.to_string().contains("unknown variant `purple`"),
            "{error}"
        );
        assert!(serde_json::from_str::<Palette>("7").is_err());
        assert!(serde_json::from_str::<Palette>("null").is_err());
    }
}

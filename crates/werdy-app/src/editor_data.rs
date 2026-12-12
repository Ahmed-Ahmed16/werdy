//! Choices for the deed editor come from the checked catalog and range data.

use serde::Deserialize;
use std::sync::OnceLock;
use werdy_core::HijriRange;

#[derive(Clone, Deserialize)]
pub struct RangeChoice {
    pub key: String,
    month: Option<u8>,
    first_day: u8,
    last_day: u8,
}

impl RangeChoice {
    pub fn range(&self) -> Result<HijriRange, werdy_core::Error> {
        HijriRange::new(self.month, self.first_day, self.last_day)
    }
}

/// The Hijri range choices, read from their JSON once and then reused.
pub fn ranges() -> Result<&'static [RangeChoice], &'static serde_json::Error> {
    static RANGES: OnceLock<Result<Vec<RangeChoice>, serde_json::Error>> = OnceLock::new();
    RANGES
        // ___ The takbir end day is 13 in the draft. Owner must confirm it.
        .get_or_init(|| {
            serde_json::from_str(include_str!("../../../data/editor-hijri-ranges.json"))
        })
        .as_ref()
        .map(Vec::as_slice)
}

pub fn catalog() -> Result<&'static werdy_data::Catalog, &'static werdy_data::Error> {
    static CATALOG: OnceLock<Result<werdy_data::Catalog, werdy_data::Error>> = OnceLock::new();
    CATALOG.get_or_init(werdy_data::builtin).as_ref()
}

#[cfg(test)]
mod tests {
    #[test]
    fn checked_catalog_is_reused() -> Result<(), Box<dyn std::error::Error>> {
        let first = super::catalog()?;
        let second = super::catalog()?;
        assert!(std::ptr::eq(first, second));
        Ok(())
    }

    #[test]
    fn range_choices_are_read_once() -> Result<(), Box<dyn std::error::Error>> {
        assert!(std::ptr::eq(super::ranges()?, super::ranges()?));
        Ok(())
    }

    #[test]
    fn editor_ranges_are_valid_catalog_choices() -> Result<(), Box<dyn std::error::Error>> {
        let catalog = werdy_data::builtin()?;
        for choice in super::ranges()? {
            assert!(catalog.hijri_ranges.contains(&choice.key));
            choice.range()?;
        }
        Ok(())
    }
}

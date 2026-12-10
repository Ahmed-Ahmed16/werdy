/// Weight of a due deed, from one through five.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "u8"))]
pub struct Weight(u8);

impl Weight {
    /// Weight used when a rule has no stored weight.
    pub const DEFAULT: Self = Self(1);

    #[cfg(feature = "serde")]
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::DEFAULT
    }

    /// Checks that a weight is in the range from one through five.
    pub fn new(value: u8) -> Result<Self, crate::Error> {
        match value {
            1..=5 => Ok(Self(value)),
            _ => Err(crate::Error::InvalidWeight),
        }
    }

    /// Returns the number of points possible for one due day.
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl Default for Weight {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl TryFrom<u8> for Weight {
    type Error = crate::Error;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

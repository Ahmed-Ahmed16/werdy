//! The amount of a count or a target, exact to a hundredth (#530).

use crate::Fraction;

/// A whole number of hundredths, so 20.5 is 2050. The largest is `u32::MAX`
/// whole, the limit counts had before decimals. It shows as `20` or `20.5`.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Amount(u64);

impl Amount {
    /// Nothing.
    pub const ZERO: Self = Self(0);
    /// The largest amount.
    pub const MAX: Self = Self::whole(u32::MAX);

    /// A whole number.
    pub const fn whole(number: u32) -> Self {
        Self(number as u64 * 100)
    }

    /// An amount from hundredths, or `None` above `MAX`.
    pub fn from_hundredths(hundredths: u64) -> Option<Self> {
        (hundredths <= Self::MAX.0).then_some(Self(hundredths))
    }

    /// The amount in hundredths.
    pub fn hundredths(self) -> u64 {
        self.0
    }

    /// The number, when the amount is whole.
    pub fn as_whole(self) -> Option<u32> {
        self.0
            .is_multiple_of(100)
            .then(|| u32::try_from(self.0 / 100).ok())
            .flatten()
    }

    /// Reads a typed amount: ASCII, Arabic Indic or Persian digits, with `.`,
    /// `,` or `٫` as the decimal mark, so `.5` and `20.` are fine. `None` for
    /// anything else, an amount above `MAX`, or more than two places, which are
    /// never rounded (so `1,000` is not read as 1).
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (whole, places) = text.split_once(['.', ',', '٫']).unwrap_or((text, ""));
        if whole.is_empty() && places.is_empty() {
            return None;
        }
        let padding = std::iter::repeat_n('0', 2_usize.checked_sub(places.chars().count())?);
        let mut digits = whole.chars().chain(places.chars()).chain(padding);
        let hundredths = digits.try_fold(0_u64, |total, digit| {
            let zero = match digit {
                '0'..='9' => '0',
                '٠'..='٩' => '٠',
                '۰'..='۹' => '۰',
                _ => return None,
            };
            let value = u32::from(digit) - u32::from(zero);
            total.checked_mul(10)?.checked_add(u64::from(value))
        })?;
        Self::from_hundredths(hundredths)
    }

    /// Whether this amount has at most `places` decimal places.
    pub fn fits(self, places: u8) -> bool {
        self.0.is_multiple_of(step(places))
    }

    /// Half of this amount, rounded half up to `places` decimal places: at
    /// least one step and never above this amount.
    pub fn half(self, places: u8) -> Self {
        Fraction::from_ratio(1, 2).map_or(self, |half| self.part(half, places))
    }

    /// Adds, stopping at `MAX`.
    pub fn saturating_add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0).min(Self::MAX.0))
    }

    /// Takes away, stopping at zero.
    pub fn saturating_sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }

    /// `fraction` of this amount, rounded half up to `places` decimal places
    /// (none, one or two): at least one step and never above this amount.
    pub(crate) fn part(self, fraction: Fraction, places: u8) -> Self {
        let step = u128::from(step(places));
        // Stored fraction parts can use all 128 bits, so both are shortened
        // until the product fits. Real marks are far smaller and stay exact.
        let shift = (u128::BITS - fraction.denominator().leading_zeros()).saturating_sub(64);
        let numerator = fraction.numerator() >> shift;
        let denominator = (fraction.denominator() >> shift) * step;
        let steps = (numerator * u128::from(self.0) * 2 + denominator) / (denominator * 2);
        let part = steps.max(1) * step;
        u64::try_from(part).map_or(self, |part| Self(part.min(self.0)))
    }
}

/// The hundredths in one step of `places` decimal places.
fn step(places: u8) -> u64 {
    match places {
        0 => 100,
        1 => 10,
        _ => 1,
    }
}

impl From<u32> for Amount {
    fn from(number: u32) -> Self {
        Self::whole(number)
    }
}

/// Exact, with up to two decimal places, trailing zeros dropped and no
/// thousands separator.
impl std::fmt::Display for Amount {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (whole, rest) = (self.0 / 100, self.0 % 100);
        match rest {
            0 => write!(formatter, "{whole}"),
            rest if rest % 10 == 0 => write!(formatter, "{whole}.{}", rest / 10),
            rest => write!(formatter, "{whole}.{rest:02}"),
        }
    }
}

//! Reading an amount as a person, a data file or an import writes it.

use werdy_core::Amount;

fn amount(value: u64) -> Amount {
    hundredths(value).unwrap_or_else(|| unreachable!())
}

fn hundredths(value: u64) -> Option<Amount> {
    Amount::from_hundredths(value)
}

#[test]
fn every_digit_set_and_mark_reads_the_same_amount() {
    for (text, expected) in [
        ("20.5", 2050),
        ("20,5", 2050),
        ("20٫5", 2050),
        ("٢٠٫٥", 2050),
        ("۲۰٫۵", 2050),
        ("٢0.۵", 2050),
        (" 20.50 ", 2050),
        ("20.33", 2033),
        ("0.01", 1),
        (".5", 50),
        ("20.", 2000),
        ("0", 0),
        ("007", 700),
        ("4294967295", 429_496_729_500),
    ] {
        assert_eq!(Amount::parse(text), hundredths(expected), "{text:?}");
    }
}

#[test]
fn anything_else_is_refused_and_never_rounded() {
    let long = "9".repeat(1_000);
    for text in [
        "",
        "   ",
        ".",
        "20.333",
        "20.500",
        "1,000",
        "1.000,5",
        "1.2.3",
        "-1",
        "+1",
        "1 5",
        "20.5 pages",
        "two",
        "1e3",
        "½",
        "4294967295.01",
        "4294967296",
        long.as_str(),
    ] {
        assert_eq!(Amount::parse(text), None, "{text:?}");
    }
}

#[test]
fn a_unit_says_which_amounts_it_can_hold() {
    for (hundredths, places, fits) in [
        (2000, 0, true),
        (2050, 0, false),
        (2050, 1, true),
        (2055, 1, false),
        (2055, 2, true),
        // No unit has more than two, so more reads as two.
        (2055, 9, true),
    ] {
        assert_eq!(
            amount(hundredths).fits(places),
            fits,
            "{hundredths} {places}"
        );
    }
}

#[test]
fn half_is_rounded_half_up_to_the_places_of_the_unit() {
    for (whole, places, half) in [
        (100, 2, 50),
        (2050, 2, 1025),
        (1, 2, 1),
        (30, 1, 20),
        (50, 1, 30),
        (300, 0, 200),
        (500, 0, 300),
        (0, 2, 0),
    ] {
        assert_eq!(amount(whole).half(places), amount(half), "{whole} {places}");
    }
}

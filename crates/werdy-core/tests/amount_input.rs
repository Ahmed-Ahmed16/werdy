//! Reading an amount as a person, a data file or an import writes it.

use werdy_core::Amount;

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

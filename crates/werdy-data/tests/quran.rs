use werdy_core::{Amount, HalfAyahs, Mushaf, PageHalf, QURAN_HALF_AYAHS};
use werdy_data::quran::{BeforeWay, Error, Quran, builtin, parse};

const MUSHAF: &str = include_str!("../../../data/quran-mushaf.toml");
const PAGE: &str = include_str!("../../../data/quran-page.toml");

#[allow(clippy::expect_used)]
fn shipped() -> Quran {
    builtin().expect("the shipped Quran data loads")
}

/// How many pages one stretch of half ayahs comes to, in hundredths.
fn hundredths(mushaf: &Mushaf, stretch: Option<std::ops::Range<u32>>) -> u64 {
    mushaf.amount(&HalfAyahs::new(stretch)).hundredths()
}

#[test]
fn the_shipped_mushaf_has_the_totals_of_the_medina_print() {
    let quran = shipped();
    let mushaf = &quran.mushaf;
    assert_eq!(quran.surahs.len(), 114);
    assert_eq!(mushaf.surah_count(), 114);
    assert_eq!(mushaf.juz_count(), 30);
    assert_eq!(mushaf.page_count(), 604);
    assert_eq!(
        quran.surahs.iter().map(|surah| surah.ayahs).sum::<u32>(),
        6236
    );
    assert_eq!(quran.credit.name, "Tanzil.info");
    assert_eq!(quran.credit.licence, "CC BY");
}

#[test]
fn every_page_and_half_page_of_the_shipped_mushaf_comes_out_exact() {
    let mushaf = shipped().mushaf;
    for page in 1..=604 {
        assert_eq!(hundredths(&mushaf, mushaf.page(page)), 100, "page {page}");
        for half in [PageHalf::First, PageHalf::Second] {
            let half = mushaf.half_page(page, half);
            assert_eq!(hundredths(&mushaf, half), 50, "page {page}");
        }
        // No half ayah is too small to count.
        for half in mushaf.page(page).into_iter().flatten() {
            assert!(hundredths(&mushaf, Some(half..half + 1)) > 0, "page {page}");
        }
    }
}

#[test]
fn surahs_and_juz_of_the_shipped_mushaf_add_up() {
    let mushaf = shipped().mushaf;
    let surahs = (1..=114).map(|surah| hundredths(&mushaf, mushaf.surah(surah)));
    assert_eq!(surahs.sum::<u64>(), 60_400);
    // An Naas, Al Mulk and the last juz, as issue #530 gives them.
    assert_eq!(hundredths(&mushaf, mushaf.surah(114)), 40);
    assert_eq!(hundredths(&mushaf, mushaf.surah(67)), 221);
    assert_eq!(
        hundredths(&mushaf, mushaf.juz(30)),
        Amount::whole(23).hundredths()
    );
    // The bound a saved or synced range is checked against.
    assert_eq!(mushaf.juz(30).map(|juz| juz.end), Some(QURAN_HALF_AYAHS));
}

#[test]
fn the_shipped_page_offers_three_ways_to_say_what_was_memorised_before() {
    assert_eq!(
        shipped().page.before_ways,
        [BeforeWay::Ends, BeforeWay::Juz, BeforeWay::Surahs]
    );
}

/// The shipped files with one line of one of them changed.
fn broken(mushaf: (&str, &str), page: (&str, &str)) -> Result<Quran, Error> {
    let catalog = werdy_data::builtin().map_err(Error::Starters)?;
    let change = |text: &str, (from, to): (&str, &str)| {
        // `lines` drops the `\r` of a CRLF checkout.
        let text: String = text.lines().map(|line| format!("{line}\n")).collect();
        assert!(text.contains(from), "nothing to change: {from}");
        text.replacen(from, to, 1)
    };
    parse(&change(MUSHAF, mushaf), &change(PAGE, page), &catalog)
}

#[test]
fn a_mushaf_file_that_does_not_add_up_is_refused() {
    let same = ("", "");
    for (change, expected) in [
        (("[1, 1], [2, 1],", "[1, 1],"), Error::Total("pages")),
        (("ayahs = 7,", "ayahs = 8,"), Error::Total("ayahs")),
        (("[1, 1], [2, 142],", "[1, 1], [2, 300],"), Error::Layout),
        (
            ("name_en = \"Al-Faatiha\"", "name_en = \" \""),
            Error::EmptyName(1),
        ),
    ] {
        assert_eq!(broken(change, same), Err(expected), "{change:?}");
    }
}

#[test]
fn page_choices_that_do_not_hold_together_are_refused() {
    let same = ("", "");
    for (change, expected) in [
        (
            ("\"log\", \"progress\"", "\"log\", \"log\""),
            Error::Repeated("cards"),
        ),
        (
            ("[\"page\", \"surah\", \"juz\"]", "[]"),
            Error::Empty("log_units"),
        ),
        (
            ("[\"ends\", \"juz\", \"surahs\"]", "[]"),
            Error::Empty("before_ways"),
        ),
        (
            ("\"juz\", \"surahs\"]", "\"juz\", \"juz\"]"),
            Error::Repeated("before_ways"),
        ),
        (
            ("default_new = \"0.5\"", "default_new = \"3\""),
            Error::Default("default_new"),
        ),
        (
            ("default_revise = \"20\"", "default_revise = \"typed\""),
            Error::Default("default_revise"),
        ),
        (
            (
                "default_direction = \"from_naas\"",
                "default_direction = \"up\"",
            ),
            Error::Default("default_direction"),
        ),
        (
            ("key = \"from_faatiha\"", "key = \"from_naas\""),
            Error::Repeated("directions"),
        ),
        (
            ("fresh_days = [7, 30]", "fresh_days = [30, 7]"),
            Error::FreshDays,
        ),
        (
            ("reading = \"quran_reading\"", "reading = \"quran_read\""),
            Error::UnknownDeed("quran_read".to_owned()),
        ),
    ] {
        assert_eq!(broken(same, change), Err(expected), "{change:?}");
    }
    // An amount that is not one is refused while the file is read.
    for amount in ["\"0\"", "\"0.125\"", "\"some\"", "0.5"] {
        let change = (
            "\"none\", \"0.5\"",
            &*format!("\"none\", {amount}, \"0.5\""),
        );
        assert!(
            matches!(broken(same, change), Err(Error::Parse(_))),
            "{amount}"
        );
    }
}

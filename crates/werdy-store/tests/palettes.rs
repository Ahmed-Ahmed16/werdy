use werdy_store::Palette;

/// The position of a palette in `Palette::ALL`. A new palette fails to
/// compile here until it is added to the list too.
fn position(palette: Palette) -> usize {
    match palette {
        Palette::Gold => 0,
        Palette::Fajr => 1,
        Palette::Green => 2,
        Palette::Cream => 3,
        Palette::Sky => 4,
        Palette::Gray => 5,
    }
}

#[test]
fn every_palette_is_listed_once_in_order() {
    for (index, palette) in Palette::ALL.into_iter().enumerate() {
        assert_eq!(position(palette), index, "{palette:?} is out of place");
    }
}

#[test]
fn the_default_palette_comes_first() {
    assert_eq!(Palette::ALL[0], Palette::default());
}

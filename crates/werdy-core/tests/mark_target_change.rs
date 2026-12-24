use werdy_core::{Amount, Fraction, Mark, Target, convert_mark_for_target};

#[test]
fn target_form_change_preserves_done_and_partial_values() -> Result<(), Box<dyn std::error::Error>>
{
    let target = Target::new(5, "pages")?;
    assert_eq!(
        convert_mark_for_target(Mark::Done, None, Some(&target), 0),
        Mark::Count(Amount::whole(5))
    );
    assert_eq!(
        convert_mark_for_target(Mark::Count(Amount::whole(5)), Some(&target), None, 0),
        Mark::Done
    );
    assert_eq!(
        convert_mark_for_target(Mark::Count(Amount::whole(2)), Some(&target), None, 0),
        Mark::partial_without_target()
    );
    assert_eq!(
        convert_mark_for_target(Mark::partial_without_target(), None, Some(&target), 0),
        Mark::Count(Amount::whole(3))
    );
    assert_eq!(
        convert_mark_for_target(Mark::Partial(Fraction::ZERO), None, Some(&target), 0),
        Mark::Missed
    );
    Ok(())
}

fn pages(hundredths: u64) -> Result<Target, Box<dyn std::error::Error>> {
    let amount = Amount::from_hundredths(hundredths).ok_or("amount above the maximum")?;
    Ok(Target::new(amount, "pages")?)
}

#[test]
fn a_partial_becomes_its_share_of_the_target_at_the_units_places()
-> Result<(), Box<dyn std::error::Error>> {
    // (part, of, target hundredths, places, count hundredths)
    for (part, of, target, places, count) in [
        (1, 2, 100, 2, 50),
        (1, 2, 2050, 2, 1025),
        (1, 3, 100, 2, 33),
        (2, 3, 100, 2, 67),
        (1, 8, 100, 2, 13),
        (1, 8, 100, 1, 10),
        // At least one step.
        (1, 1000, 100, 2, 1),
        (1, 1000, 500, 0, 100),
        // Half up in whole steps.
        (1, 2, 100, 0, 100),
        (1, 2, 500, 0, 300),
        // Never above the target, even when one step is.
        (1, 2, 50, 0, 50),
        (1, 1, 2050, 0, 2050),
    ] {
        let partial = Mark::Partial(Fraction::from_ratio(part, of)?);
        let converted = convert_mark_for_target(partial, None, Some(&pages(target)?), places);
        let expected = Amount::from_hundredths(count).ok_or("amount above the maximum")?;
        assert_eq!(
            converted,
            Mark::Count(expected),
            "{part}/{of} of {target} at {places} places"
        );
    }
    Ok(())
}

#[test]
fn a_partial_with_huge_parts_converts_without_overflow() -> Result<(), Box<dyn std::error::Error>> {
    let almost_all = Mark::Partial(Fraction::from_ratio(u128::MAX - 1, u128::MAX)?);
    let target = Target::new(u32::MAX, "pages")?;

    for places in [0, 1, 2, u8::MAX] {
        assert_eq!(
            convert_mark_for_target(almost_all, None, Some(&target), places),
            Mark::Count(Amount::MAX)
        );
    }
    Ok(())
}

#[test]
fn decimal_amounts_change_form_like_whole_ones() -> Result<(), Box<dyn std::error::Error>> {
    let target = pages(2050)?;
    let count = |hundredths| Amount::from_hundredths(hundredths).map(Mark::Count);
    assert_eq!(
        Some(convert_mark_for_target(Mark::Done, None, Some(&target), 0)),
        count(2050)
    );
    for (hundredths, mark) in [
        (0, Mark::Missed),
        (1, Mark::partial_without_target()),
        (2049, Mark::partial_without_target()),
        (2050, Mark::Done),
    ] {
        let counted = count(hundredths).ok_or("amount above the maximum")?;
        assert_eq!(
            convert_mark_for_target(counted, Some(&target), None, 0),
            mark
        );
    }
    Ok(())
}

use werdy_core::{DAY_MILLIS, WerdyDay, day_boundaries, estimated_finished_days};

#[test]
fn boundary_window_uses_each_fajr_instant_and_the_configured_length()
-> Result<(), Box<dyn std::error::Error>> {
    let friday = WerdyDay::new(2026, 4, 24)?;
    let saturday = friday.next()?;
    let sunday = saturday.next()?;
    // 04:00 at UTC+02 on Thursday and UTC+03 on Friday, then Fajr shifts earlier.
    let thursday = friday.previous()?;
    let fajr = [
        (thursday, 1_776_909_600_000),
        (friday, 1_776_992_400_000),
        (saturday, 1_777_078_680_000),
        (sunday, 1_777_164_960_000),
    ];
    let start = |day| {
        fajr.iter()
            .find_map(|(date, time)| (*date == day).then_some(*time))
            .ok_or(werdy_core::Error::InvalidDate)
    };

    let short = day_boundaries(thursday, 1, start)?;
    let long = day_boundaries(thursday, 3, start)?;
    assert_eq!(short, long[..1]);
    assert_eq!(
        long.iter()
            .map(|row| (row.day, row.start_ms, row.end_ms))
            .collect::<Vec<_>>(),
        [
            (thursday, 1_776_909_600_000, 1_776_992_400_000),
            (friday, 1_776_992_400_000, 1_777_078_680_000),
            (saturday, 1_777_078_680_000, 1_777_164_960_000),
        ],
    );
    Ok(())
}

#[test]
fn estimates_finish_exactly_at_each_elapsed_utc_day_after_the_last_fajr() {
    let last_end = 1_776_992_400_000;
    assert_eq!(
        estimated_finished_days(last_end, last_end + DAY_MILLIS - 1),
        0
    );
    assert_eq!(estimated_finished_days(last_end, 1_777_078_800_000), 1);
    assert_eq!(estimated_finished_days(last_end, 1_777_165_200_000), 2);
}

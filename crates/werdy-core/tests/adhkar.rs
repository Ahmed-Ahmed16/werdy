use werdy_core::{ListDhikr, ListProgress, without_tashkil};

fn dhikr(key: &str, target: u32) -> ListDhikr {
    ListDhikr {
        key: key.to_owned(),
        target,
        required: true,
        open: false,
    }
}

/// One of the hundreds, which a list does not need.
fn optional(key: &str) -> ListDhikr {
    ListDhikr {
        required: false,
        ..dhikr(key, 100)
    }
}

fn taps(progress: &mut ListProgress, list: &[ListDhikr], key: &str, times: u32) {
    for _ in 0..times {
        progress.tap(list, key);
    }
}

#[test]
fn a_tap_counts_up_and_stops_at_the_target() {
    for target in [1, 3, 4, 7, 10, 100] {
        let list = [dhikr("a", target)];
        let mut progress = ListProgress::default();
        for tap in 1..=target {
            assert!(!progress.is_read(&list[0]), "{target}: before tap {tap}");
            progress.tap(&list, "a");
            assert_eq!(progress.count(&list[0]), tap, "{target}");
        }
        assert!(progress.is_read(&list[0]));
        let reached = progress.clone();
        progress.tap(&list, "a");
        assert_eq!(progress, reached, "{target}: a tap at the target");
    }
}

#[test]
fn the_circle_marks_a_whole_dhikr_and_gives_back_the_earlier_count() {
    let list = [dhikr("a", 7)];
    let mut progress = ListProgress::default();
    taps(&mut progress, &list, "a", 2);
    progress.toggle_read(&list, "a");
    assert_eq!(progress.count(&list[0]), 7);
    progress.toggle_read(&list, "a");
    assert_eq!(progress.count(&list[0]), 2);
}

#[test]
fn unchecking_a_dhikr_counted_to_the_end_sets_it_to_zero() {
    let list = [dhikr("a", 3)];
    let mut progress = ListProgress::default();
    taps(&mut progress, &list, "a", 3);
    progress.toggle_read(&list, "a");
    assert_eq!(progress.count(&list[0]), 0);
}

#[test]
fn undo_takes_back_one_tap_check_or_uncheck_and_goes_to_that_dhikr() {
    let list = [dhikr("a", 7), dhikr("b", 3)];
    let mut progress = ListProgress::default();
    assert!(!progress.can_undo());
    assert_eq!(progress.undo(&list), None);

    taps(&mut progress, &list, "a", 2);
    let tapped = progress.clone();
    progress.toggle_read(&list, "a");
    let checked = progress.clone();
    progress.toggle_read(&list, "a");
    progress.tap(&list, "b");
    assert!(progress.can_undo());

    assert_eq!(progress.undo(&list).as_deref(), Some("b"));
    assert_eq!(progress.count(&list[1]), 0, "the tap on b");
    assert_eq!(progress.undo(&list).as_deref(), Some("a"));
    assert_eq!(progress.count(&list[0]), 7, "the uncheck");
    assert_eq!(progress.undo(&list).as_deref(), Some("a"));
    assert_eq!(progress.count(&list[0]), 2, "the check");
    assert_eq!(progress.undo(&list).as_deref(), Some("a"));
    assert_eq!(progress.count(&list[0]), 1, "the second tap");

    // Undoing an uncheck also brings back the count the circle remembered.
    let mut again = checked;
    again.toggle_read(&list, "a");
    again.undo(&list);
    again.toggle_read(&list, "a");
    assert_eq!(again.count(&list[0]), tapped.count(&list[0]));
}

#[test]
fn a_dhikr_that_left_the_list_is_ignored() {
    let both = [dhikr("a", 3), dhikr("gone", 3)];
    let mut progress = ListProgress::default();
    progress.tap(&both, "a");
    progress.tap(&both, "gone");

    let list = [dhikr("a", 3)];
    let before = progress.clone();
    progress.tap(&list, "gone");
    progress.toggle_read(&list, "gone");
    assert_eq!(progress, before);
    assert_eq!(progress.undo(&list).as_deref(), Some("a"));
    assert_eq!(progress.count(&list[0]), 0);
    assert!(!progress.can_undo());
}

#[test]
fn progress_reads_over_the_required_dhikr_only() {
    let mut list = [dhikr("a", 1), dhikr("b", 3), optional("h")];
    let mut progress = ListProgress::default();
    assert_eq!(progress.read_and_total(&list), (0, 2));
    progress.tap(&list, "a");
    taps(&mut progress, &list, "h", 100);
    assert_eq!(progress.read_and_total(&list), (1, 2));
    assert!(!progress.is_finished(&list));
    progress.toggle_read(&list, "b");
    assert!(progress.is_finished(&list), "the hundreds are not needed");

    // The data may require them later.
    list[2].required = true;
    assert_eq!(progress.read_and_total(&list), (3, 3));
    progress.toggle_read(&list, "h");
    assert_eq!(progress.read_and_total(&list), (2, 3));
    assert!(!progress.is_finished(&list));
}

/// Three dhikr a list needs and two of the hundreds, at one end or the other.
fn lists_with_hundreds() -> [Vec<ListDhikr>; 2] {
    let needed = [dhikr("a", 1), dhikr("b", 3), dhikr("c", 1)];
    let hundreds = [optional("h1"), optional("h2")];
    [
        [needed.as_slice(), hundreds.as_slice()].concat(),
        [hundreds.as_slice(), needed.as_slice()].concat(),
    ]
}

fn with_read(list: &[ListDhikr], keys: &[&str]) -> ListProgress {
    let mut progress = ListProgress::default();
    for key in keys {
        progress.toggle_read(list, key);
    }
    progress
}

#[test]
fn the_next_dhikr_after_a_reached_one() {
    // (reached, also read, next)
    let cases: [(&str, &[&str], Option<&str>); 9] = [
        ("a", &[], Some("b")),
        ("a", &["b"], Some("c")),
        // Wraps to the start.
        ("c", &[], Some("a")),
        ("b", &["c"], Some("a")),
        // Never into the hundreds.
        ("c", &["a", "b"], None),
        // From a hundred, the other hundred first, wrapping too.
        ("h1", &[], Some("h2")),
        ("h2", &[], Some("h1")),
        ("h2", &["h1", "a"], Some("b")),
        ("h1", &["h2", "a", "b", "c"], None),
    ];
    for list in lists_with_hundreds() {
        for (reached, read, next) in cases {
            let mut progress = with_read(&list, read);
            progress.toggle_read(&list, reached);
            assert_eq!(
                progress.next_after(&list, reached),
                next,
                "after {reached} with {read:?} read, {} first",
                list[0].key
            );
        }
    }
}

#[test]
fn continue_opens_the_last_touched_dhikr_or_the_next_one() {
    for list in lists_with_hundreds() {
        let mut progress = ListProgress::default();
        assert_eq!(progress.resume(&list), Some("a"), "nothing read yet");

        progress.tap(&list, "b");
        assert_eq!(progress.resume(&list), Some("b"), "b is not read");
        taps(&mut progress, &list, "b", 2);
        assert_eq!(progress.resume(&list), Some("c"), "b is read");

        progress.tap(&list, "h2");
        assert_eq!(progress.resume(&list), Some("h2"), "a hundred too");

        progress.undo(&list);
        assert_eq!(progress.resume(&list), Some("h2"), "undo goes there");
        progress.undo(&list);
        assert_eq!(progress.resume(&list), Some("b"), "undo goes there");
    }
}

#[test]
fn continue_has_nothing_to_open_when_the_list_is_read() {
    let [list, _] = lists_with_hundreds();
    let progress = with_read(&list, &["a", "b", "c"]);
    assert_eq!(progress.resume(&list), None);
    // A list that lost the dhikr touched last starts from its first unread.
    assert_eq!(progress.resume(&[dhikr("d", 1)]), Some("d"));
}

#[test]
fn the_plain_form_drops_the_tashkil_and_the_kashida_and_nothing_else() {
    // Each of U+064B to U+0652, U+0670 and the kashida U+0640 after a letter.
    let marked = "\u{628}\u{64B}\u{62A}\u{64C}\u{62B}\u{64D}\u{62C}\u{64E}\u{62D}\u{64F}\
                  \u{62E}\u{650}\u{62F}\u{651}\u{630}\u{652}\u{631}\u{670}\u{640}\u{632}";
    assert_eq!(
        without_tashkil(marked),
        "\u{628}\u{62A}\u{62B}\u{62C}\u{62D}\u{62E}\u{62F}\u{630}\u{631}\u{632}"
    );
    // The neighbours of those ranges, hamza forms and punctuation all stay.
    let kept =
        "\u{622}\u{623}\u{625}\u{649}\u{629} \u{63F}\u{641}\u{653}\u{654}\u{655}\u{671}\u{60C}.";
    assert_eq!(without_tashkil(kept), kept);
}

#[test]
fn check_all_is_the_same_as_tapping_every_unread_circle() {
    let list = [dhikr("a", 7), dhikr("b", 1), dhikr("c", 3)];
    let mut tapped = ListProgress::default();
    taps(&mut tapped, &list, "a", 2);
    tapped.toggle_read(&list, "b");
    let mut all = tapped.clone();

    tapped.toggle_read(&list, "a");
    tapped.toggle_read(&list, "c");
    all.check_all(&list);

    for line in &list {
        assert_eq!(all.count(line), line.target, "{}", line.key);
    }
    // A circle gives the same earlier count back either way.
    for key in ["a", "b", "c"] {
        tapped.toggle_read(&list, key);
        all.toggle_read(&list, key);
    }
    for line in &list {
        assert_eq!(all.count(line), tapped.count(line), "{}", line.key);
    }
}

#[test]
fn one_undo_takes_back_all_of_a_check_all_and_nothing_before_it() {
    let list = [dhikr("a", 100), dhikr("b", 3), dhikr("c", 1)];
    let mut progress = ListProgress::default();
    taps(&mut progress, &list, "a", 40);
    taps(&mut progress, &list, "b", 1);
    let before: Vec<u32> = list.iter().map(|line| progress.count(line)).collect();

    progress.check_all(&list);
    assert_eq!(progress.undo(&list).as_deref(), Some("a"));

    let after: Vec<u32> = list.iter().map(|line| progress.count(line)).collect();
    assert_eq!(after, before);
    assert_eq!(progress.undo(&list).as_deref(), Some("b"));
    assert_eq!(progress.count(&list[1]), 0);
}

/// One of the hundreds, which may be said more than its target.
fn open_hundred(key: &str) -> ListDhikr {
    ListDhikr {
        required: false,
        open: true,
        ..dhikr(key, 100)
    }
}

#[test]
fn an_open_dhikr_counts_past_its_target_and_is_read_from_the_target_on() {
    let list = [dhikr("a", 3), open_hundred("h")];
    let mut progress = ListProgress::default();
    for _ in 0..137 {
        progress.tap(&list, "h");
    }
    assert_eq!(progress.total(&list[1]), 137);
    assert_eq!(progress.count(&list[1]), 100, "count stops at the target");
    assert!(progress.is_read(&list[1]));
    assert!(progress.is_beyond(&list[1]));
    // A dhikr that is not open still stops at its target.
    for _ in 0..5 {
        progress.tap(&list, "a");
    }
    assert_eq!(progress.total(&list[0]), 3);
    assert!(!progress.is_beyond(&list[0]));
}

#[test]
fn an_open_dhikr_at_its_target_is_read_but_not_beyond() {
    let list = [open_hundred("h")];
    let mut progress = ListProgress::default();
    for _ in 0..100 {
        progress.tap(&list, "h");
    }
    assert!(progress.is_read(&list[0]));
    assert!(!progress.is_beyond(&list[0]));
}

#[test]
fn undo_takes_back_one_tap_past_the_target() {
    let list = [open_hundred("h")];
    let mut progress = ListProgress::default();
    for _ in 0..102 {
        progress.tap(&list, "h");
    }
    assert_eq!(progress.undo(&list).as_deref(), Some("h"));
    assert_eq!(progress.total(&list[0]), 101);
    progress.undo(&list);
    assert_eq!(progress.total(&list[0]), 100);
    assert!(!progress.is_beyond(&list[0]));
}

#[test]
fn the_circle_unmarks_an_open_dhikr_said_past_its_target() {
    let list = [open_hundred("h")];
    let mut progress = ListProgress::default();
    for _ in 0..120 {
        progress.tap(&list, "h");
    }
    progress.toggle_read(&list, "h");
    assert_eq!(progress.total(&list[0]), 0);
    assert!(!progress.is_read(&list[0]));
}

#[test]
fn undo_keeps_only_the_latest_steps_so_a_long_count_stays_small() {
    let list = vec![open_hundred("h")];
    let mut progress = ListProgress::default();
    for _ in 0..1000 {
        progress.tap(&list, "h");
    }
    assert_eq!(progress.total(&list[0]), 1000);
    let mut undone = 0;
    while progress.undo(&list).is_some() {
        undone += 1;
    }
    assert_eq!(undone, ListProgress::MAX_STEPS);
    assert_eq!(
        progress.total(&list[0]),
        1000 - ListProgress::MAX_STEPS as u32
    );
}

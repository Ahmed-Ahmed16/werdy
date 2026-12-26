//! One visit to a list: each action is checked against the day on screen,
//! applied to the phone record and saved.

use werdy_core::{ListDhikr, ListProgress, WerdyDay};
use werdy_data::adhkar::Adhkar;
use werdy_store::{AdhkarPhone, AdhkarPrefs, AdhkarRecord};

/// The largest of the five text sizes, counted from 0.
pub const LAST_TEXT_STEP: u8 = 4;

/// What the screen reader is told.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Said {
    Count { count: u32, target: u32 },
    Finished,
    NewDay,
}

/// A list as one action sees it.
#[derive(Clone, Copy)]
pub struct Listing<'a> {
    pub key: &'a str,
    /// In shown order.
    pub dhikr: &'a [ListDhikr],
}

/// What the open screen holds.
#[derive(Clone, Debug)]
pub struct Reading {
    /// The werdy day on screen.
    pub day: WerdyDay,
    pub record: AdhkarRecord,
    /// The store refused the last save.
    pub unsaved: bool,
    /// The day turned while the screen was open.
    pub new_day: bool,
    /// The last thing to say, with a number that changes each time, so the
    /// same words are said again.
    pub said: (u64, Option<Said>),
    /// The reached dhikr that waits to move on, and its ticket.
    pause: Option<(u64, String)>,
}

impl Reading {
    pub fn open(phone: &AdhkarPhone, today: WerdyDay) -> Self {
        Self {
            day: today,
            record: phone.load(today),
            unsaved: false,
            new_day: false,
            said: (0, None),
            pause: None,
        }
    }

    /// What has been read of a list.
    pub fn progress(&self, list: &str) -> ListProgress {
        self.record.lists.get(list).cloned().unwrap_or_default()
    }

    /// Whether the tashkil shows.
    pub fn tashkil(&self, data: &Adhkar) -> bool {
        self.record.prefs.tashkil.unwrap_or(data.tashkil_on)
    }

    /// Which text size shows, from 0 to [`LAST_TEXT_STEP`].
    pub fn text_step(&self, data: &Adhkar) -> u8 {
        let chosen = self.record.prefs.text_step.unwrap_or(data.text_step);
        chosen.min(LAST_TEXT_STEP)
    }

    /// Starts again if `today` is not the day on screen. Says whether it did.
    pub fn turn_to(&mut self, phone: &AdhkarPhone, today: WerdyDay) -> bool {
        if self.day == today {
            return false;
        }
        self.day = today;
        self.record = phone.load(today);
        self.pause = None;
        self.new_day = true;
        self.say(Said::NewDay);
        true
    }

    /// Counts once, unless a reached dhikr is waiting to move on. When this
    /// tap reaches the count, returns the ticket to move on with. An open
    /// dhikr counts on past its target and never moves on by itself, so a
    /// person can say it as many times as they like.
    pub fn tap(
        &mut self,
        phone: &AdhkarPhone,
        today: WerdyDay,
        list: Listing<'_>,
        key: &str,
    ) -> Option<u64> {
        if self.pause.is_some() {
            return None;
        }
        let dhikr = list.dhikr.iter().find(|dhikr| dhikr.key == key)?;
        let was_read = self.progress(list.key).is_read(dhikr);
        let was_finished = self.progress(list.key).is_finished(list.dhikr);
        if (was_read && !dhikr.open)
            || !self.step(phone, today, list, |progress| progress.tap(list.dhikr, key))
        {
            return None;
        }
        self.tell(list, dhikr, was_finished);
        if dhikr.open || !self.progress(list.key).is_read(dhikr) {
            return None;
        }
        let ticket = self.said.0;
        self.pause = Some((ticket, key.to_owned()));
        Some(ticket)
    }

    /// The circle of one line of the list.
    pub fn check(&mut self, phone: &AdhkarPhone, today: WerdyDay, list: Listing<'_>, key: &str) {
        let Some(dhikr) = list.dhikr.iter().find(|dhikr| dhikr.key == key) else {
            return;
        };
        let was_finished = self.progress(list.key).is_finished(list.dhikr);
        self.pause = None;
        if self.step(phone, today, list, |progress| {
            progress.toggle_read(list.dhikr, key);
        }) {
            self.tell(list, dhikr, was_finished);
        }
    }

    /// Marks every unread dhikr of `part`, a part of the list on screen, in
    /// one write.
    pub fn check_all(
        &mut self,
        phone: &AdhkarPhone,
        today: WerdyDay,
        list: Listing<'_>,
        part: &[ListDhikr],
    ) {
        let Some(last) = part.last() else {
            return;
        };
        let was_finished = self.progress(list.key).is_finished(list.dhikr);
        self.pause = None;
        if self.step(phone, today, list, |progress| progress.check_all(part)) {
            self.tell(list, last, was_finished);
        }
    }

    /// Takes back the last step and returns the key of its dhikr.
    pub fn undo(
        &mut self,
        phone: &AdhkarPhone,
        today: WerdyDay,
        list: Listing<'_>,
    ) -> Option<String> {
        self.pause = None;
        let mut undone = None;
        if !self.step(phone, today, list, |progress| {
            undone = progress.undo(list.dhikr);
        }) {
            return None;
        }
        let key = undone?;
        let dhikr = list.dhikr.iter().find(|dhikr| dhikr.key == key)?;
        // Taking a step back never finishes a list.
        self.tell(list, dhikr, true);
        Some(key)
    }

    /// Changes the tashkil or the text size.
    pub fn choose(
        &mut self,
        phone: &AdhkarPhone,
        today: WerdyDay,
        change: impl FnOnce(&mut AdhkarPrefs),
    ) {
        self.change(phone, today, |record| change(&mut record.prefs));
    }

    /// Ends the pause of `ticket`. Returns where to go when the reached
    /// dhikr is still the open one: the next dhikr, or the list for `None`.
    pub fn move_on(
        &mut self,
        list: Listing<'_>,
        ticket: u64,
        open: Option<&str>,
    ) -> Option<Option<String>> {
        let (_, reached) = self.pause.take_if(|(waiting, _)| *waiting == ticket)?;
        if open != Some(reached.as_str()) {
            return None;
        }
        let next = self.progress(list.key).next_after(list.dhikr, &reached);
        Some(next.map(str::to_owned))
    }

    /// Forgets a waiting move.
    pub fn stop_move(&mut self) {
        self.pause = None;
    }

    /// Opens a counter. The person has seen the new day by then, so closing
    /// the counter goes back to its line and not to the top.
    pub fn open_counter(&mut self) {
        self.stop_move();
        self.new_day = false;
    }

    /// One step on a list, unless the day turned.
    fn step(
        &mut self,
        phone: &AdhkarPhone,
        today: WerdyDay,
        list: Listing<'_>,
        step: impl FnOnce(&mut ListProgress),
    ) -> bool {
        self.change(phone, today, |record| {
            step(record.lists.entry(list.key.to_owned()).or_default());
        })
    }

    /// Applies and saves one change. It is dropped when `today` is not the
    /// day on screen.
    fn change(
        &mut self,
        phone: &AdhkarPhone,
        today: WerdyDay,
        change: impl FnOnce(&mut AdhkarRecord),
    ) -> bool {
        if self.turn_to(phone, today) {
            return false;
        }
        let (record, saved) = phone.update(today, change);
        self.record = record;
        self.unsaved = saved.is_err();
        self.new_day = false;
        true
    }

    /// Tells the count of `dhikr`, or that this step finished the list.
    fn tell(&mut self, list: Listing<'_>, dhikr: &ListDhikr, was_finished: bool) {
        let progress = self.progress(list.key);
        self.say(if !was_finished && progress.is_finished(list.dhikr) {
            Said::Finished
        } else {
            Said::Count {
                count: progress.total(dhikr),
                target: dhikr.target,
            }
        });
    }

    fn say(&mut self, said: Said) {
        self.said = (self.said.0 + 1, Some(said));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use werdy_store::{MemoryText, StoreError, TextStore};

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn today() -> Result<WerdyDay, werdy_core::Error> {
        WerdyDay::new(2026, 12, 24)
    }

    fn dhikr(key: &str, target: u32, required: bool) -> ListDhikr {
        ListDhikr {
            key: key.to_owned(),
            target,
            required,
            open: false,
        }
    }

    /// Two needed dhikr, said twice and once, and one optional hundred.
    fn lines() -> Vec<ListDhikr> {
        vec![
            dhikr("a", 2, true),
            dhikr("b", 1, true),
            dhikr("h", 100, false),
        ]
    }

    fn list(dhikr: &[ListDhikr]) -> Listing<'_> {
        Listing {
            key: "morning",
            dhikr,
        }
    }

    fn count(reading: &Reading, lines: &[ListDhikr], at: usize) -> u32 {
        reading.progress("morning").count(&lines[at])
    }

    fn memory_phone() -> (Rc<MemoryText>, AdhkarPhone) {
        let store = Rc::new(MemoryText::default());
        (store.clone(), AdhkarPhone::new(store))
    }

    #[test]
    fn an_open_hundred_counts_past_its_target_and_does_not_move_on() -> TestResult {
        let (_store, phone) = memory_phone();
        let lines = vec![
            dhikr("a", 1, true),
            ListDhikr {
                open: true,
                ..dhikr("h", 100, false)
            },
        ];
        let mut reading = Reading::open(&phone, today()?);
        for _ in 0..101 {
            assert_eq!(reading.tap(&phone, today()?, list(&lines), "h"), None);
        }
        assert_eq!(reading.progress("morning").total(&lines[1]), 101);
        assert!(reading.progress("morning").is_beyond(&lines[1]));
        assert_eq!(
            reading.said.1,
            Some(Said::Count {
                count: 101,
                target: 100
            })
        );
        Ok(())
    }

    #[test]
    fn a_tap_counts_is_told_and_is_saved() -> TestResult {
        let (store, phone) = memory_phone();
        let lines = lines();
        let mut reading = Reading::open(&phone, today()?);

        assert_eq!(reading.tap(&phone, today()?, list(&lines), "a"), None);

        assert_eq!(count(&reading, &lines, 0), 1);
        assert_eq!(
            reading.said.1,
            Some(Said::Count {
                count: 1,
                target: 2
            })
        );
        let reopened = Reading::open(&AdhkarPhone::new(store), today()?);
        assert_eq!(count(&reopened, &lines, 0), 1);
        Ok(())
    }

    #[test]
    fn a_reached_dhikr_ignores_taps_until_it_moves_on() -> TestResult {
        let (_, phone) = memory_phone();
        let lines = lines();
        let mut reading = Reading::open(&phone, today()?);
        reading.tap(&phone, today()?, list(&lines), "a");

        let ticket = reading.tap(&phone, today()?, list(&lines), "a");
        let ticket = ticket.ok_or("the reached count gave no ticket")?;
        reading.tap(&phone, today()?, list(&lines), "b");
        assert_eq!(count(&reading, &lines, 1), 0, "a tap in the pause counted");

        let next = reading.move_on(list(&lines), ticket, Some("a"));
        assert_eq!(next, Some(Some("b".to_owned())));
        reading.tap(&phone, today()?, list(&lines), "b");
        assert_eq!(count(&reading, &lines, 1), 1);
        Ok(())
    }

    #[test]
    fn a_waiting_move_is_dropped_by_undo_or_by_leaving() -> TestResult {
        let lines = lines();
        for leave_by_undo in [true, false] {
            let (_, phone) = memory_phone();
            let mut reading = Reading::open(&phone, today()?);
            reading.tap(&phone, today()?, list(&lines), "a");
            let ticket = reading.tap(&phone, today()?, list(&lines), "a");
            let ticket = ticket.ok_or("no ticket")?;

            let open = if leave_by_undo {
                let undone = reading.undo(&phone, today()?, list(&lines));
                assert_eq!(undone.as_deref(), Some("a"));
                assert_eq!(count(&reading, &lines, 0), 1);
                Some("a")
            } else {
                None
            };

            assert_eq!(reading.move_on(list(&lines), ticket, open), None);
        }
        Ok(())
    }

    #[test]
    fn an_action_on_another_day_is_dropped_and_the_list_starts_again() -> TestResult {
        let (_, phone) = memory_phone();
        let lines = lines();
        let mut reading = Reading::open(&phone, today()?);
        reading.tap(&phone, today()?, list(&lines), "a");
        let tomorrow = today()?.next()?;

        assert_eq!(reading.tap(&phone, tomorrow, list(&lines), "a"), None);

        assert_eq!(reading.day, tomorrow);
        assert!(reading.new_day);
        assert_eq!(reading.said.1, Some(Said::NewDay));
        assert_eq!(count(&reading, &lines, 0), 0, "the dropped tap counted");

        reading.tap(&phone, tomorrow, list(&lines), "a");
        assert!(!reading.new_day);
        assert_eq!(count(&reading, &lines, 0), 1);
        Ok(())
    }

    #[test]
    fn opening_a_counter_ends_the_new_day_without_a_count() -> TestResult {
        let (_, phone) = memory_phone();
        let mut reading = Reading::open(&phone, today()?);
        assert!(reading.turn_to(&phone, today()?.next()?));

        reading.open_counter();

        assert!(!reading.new_day, "closing it would lose the line");
        Ok(())
    }

    #[test]
    fn the_circle_marks_a_whole_dhikr_and_the_finished_list_is_told() -> TestResult {
        let (_, phone) = memory_phone();
        let lines = lines();
        let mut reading = Reading::open(&phone, today()?);

        reading.check(&phone, today()?, list(&lines), "a");
        assert_eq!(count(&reading, &lines, 0), 2);
        assert_eq!(
            reading.said.1,
            Some(Said::Count {
                count: 2,
                target: 2
            })
        );
        reading.check(&phone, today()?, list(&lines), "b");
        assert_eq!(reading.said.1, Some(Said::Finished));
        reading.check(&phone, today()?, list(&lines), "b");
        assert_eq!(count(&reading, &lines, 1), 0);
        Ok(())
    }

    #[test]
    fn check_all_marks_only_the_part_it_is_given_and_undo_gives_it_back() -> TestResult {
        let (store, phone) = memory_phone();
        let lines = lines();
        let mut reading = Reading::open(&phone, today()?);
        reading.tap(&phone, today()?, list(&lines), "a");

        reading.check_all(&phone, today()?, list(&lines), &lines[..2]);

        assert_eq!(reading.said.1, Some(Said::Finished));
        let reopened = Reading::open(&AdhkarPhone::new(store), today()?);
        let counts = [0, 1, 2].map(|at| count(&reopened, &lines, at));
        assert_eq!(counts, [2, 1, 0], "the hundred was left alone");
        reading.undo(&phone, today()?, list(&lines));
        let counts = [0, 1, 2].map(|at| count(&reading, &lines, at));
        assert_eq!(counts, [1, 0, 0]);
        Ok(())
    }

    /// A store that reads nothing and refuses every write while `full` is set.
    struct Full {
        inner: MemoryText,
        full: Cell<bool>,
    }

    impl TextStore for Full {
        fn read(&self) -> Result<Option<String>, StoreError> {
            self.inner.read()
        }

        fn write(&self, text: &str) -> Result<(), StoreError> {
            if self.full.get() {
                return Err(StoreError::Backend("full".to_owned()));
            }
            self.inner.write(text)
        }

        fn remove(&self) -> Result<(), StoreError> {
            self.inner.remove()
        }
    }

    #[test]
    fn a_refused_save_warns_and_counting_goes_on() -> TestResult {
        let store = Rc::new(Full {
            inner: MemoryText::default(),
            full: Cell::new(true),
        });
        let phone = AdhkarPhone::new(store.clone());
        let lines = lines();
        let mut reading = Reading::open(&phone, today()?);

        reading.tap(&phone, today()?, list(&lines), "h");
        reading.tap(&phone, today()?, list(&lines), "h");
        assert!(reading.unsaved);
        assert_eq!(count(&reading, &lines, 2), 2);

        store.full.set(false);
        reading.tap(&phone, today()?, list(&lines), "h");
        assert!(!reading.unsaved);
        Ok(())
    }

    #[test]
    fn tashkil_and_text_size_are_the_persons_choice_else_the_datas() -> TestResult {
        let data = super::super::data().ok_or("no adhkar")?;
        let (_, phone) = memory_phone();
        let mut reading = Reading::open(&phone, today()?);
        assert_eq!(reading.tashkil(data), data.tashkil_on);
        assert_eq!(reading.text_step(data), data.text_step);

        reading.choose(&phone, today()?, |prefs| {
            prefs.tashkil = Some(!data.tashkil_on);
            prefs.text_step = Some(9);
        });
        assert_eq!(reading.tashkil(data), !data.tashkil_on);
        assert_eq!(reading.text_step(data), LAST_TEXT_STEP, "a bad size");
        Ok(())
    }
}

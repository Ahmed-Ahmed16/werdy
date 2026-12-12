//! Reports and summaries for the day on screen, each built once per change.

use std::rc::Rc;

use werdy_core::{
    Error, Period, Report, Score, ScoreBands, TodaySummary, build_report, finished_day_summary,
    score, today_summary,
};

use super::AppState;

impl AppState {
    /// Returns done, partial and open or missed counts for the day on screen.
    pub fn summary(&self) -> TodaySummary {
        if self.is_today() {
            return self.summary_today();
        }
        let key = (self.data.revision(), self.viewing);
        self.derived.summary_past.get(key, || {
            finished_day_summary(
                &self.data.deeds,
                &self.data.marks,
                self.viewing,
                &self.data.settings.calendar,
            )
        })
    }

    /// Today's live counts, even when the sheet is viewing a past day.
    pub fn summary_today(&self) -> TodaySummary {
        let key = (self.data.revision(), self.today);
        self.derived.summary_today.get(key, || {
            today_summary(
                &self.data.deeds,
                &self.data.marks,
                self.today,
                &self.data.settings.calendar,
            )
        })
    }

    /// Core score for the viewed finished day. Today has no score.
    pub fn viewing_score(&self) -> Result<Option<Score>, Error> {
        if self.is_today() {
            return Ok(None);
        }
        let key = (self.data.revision(), self.viewing, self.today);
        self.derived.viewing_score.get(key, || {
            score(&self.data.records(), &[self.viewing], self.today).map(Some)
        })
    }

    /// Builds the selected report from saved records before it is rendered.
    /// The latest week is the same report as the week beside the sheet, so
    /// both share one copy.
    pub fn report(&self) -> Result<Rc<Report>, Error> {
        let (period, steps_back) = (self.report_period, self.report_steps_back);
        if (period, steps_back) == (Period::Week, 0) {
            return self.recent_week();
        }
        let key = (self.data.revision(), self.today, period, steps_back);
        self.derived
            .report
            .get(key, || self.build_report(period, steps_back))
    }

    /// Latest finished week for the summary beside the daily sheet.
    pub fn recent_week(&self) -> Result<Rc<Report>, Error> {
        let key = (self.data.revision(), self.today);
        self.derived
            .recent_week
            .get(key, || self.build_report(Period::Week, 0))
    }

    pub(super) fn build_report(
        &self,
        period: Period,
        steps_back: usize,
    ) -> Result<Rc<Report>, Error> {
        build_report(
            &self.data.records(),
            period,
            steps_back,
            self.today,
            ScoreBands::default(),
        )
        .map(Rc::new)
    }

    /// Overall score for the finished period immediately before the selected one.
    pub fn previous_report_score(&self) -> Result<Score, Error> {
        let (period, steps_back) = (self.report_period, self.report_steps_back);
        let key = (self.data.revision(), self.today, period, steps_back);
        self.derived.previous_score.get(key, || {
            let days = period.days(self.today, steps_back.saturating_add(1));
            score(&self.data.records(), &days, self.today)
        })
    }

    /// Selects a period and returns to its latest window.
    pub fn select_report_period(&mut self, period: Period) {
        self.report_period = period;
        self.report_steps_back = 0;
    }

    /// Moves one whole period into the past.
    pub fn show_previous_period(&mut self) {
        self.report_steps_back = self.report_steps_back.saturating_add(1);
    }

    /// Moves one whole period toward yesterday, stopping at the latest window.
    pub fn show_next_period(&mut self) {
        self.report_steps_back = self.report_steps_back.saturating_sub(1);
    }
}

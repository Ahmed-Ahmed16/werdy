#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;
use werdy_core::{
    DayBoundary, DayBoundaryPlan, FlagProgress, FlagSettings, FlagState, WerdyDay, flag_progress,
    flag_progress_through,
};
use werdy_sync::{Batch, WatchView};

/// A scan gap longer than this replays only its latest days.
const REPLAY_DAYS: i64 = 62;

/// At most this many day ends are stored: a full replay plus the longest
/// upload window (366 days) fits.
const KEPT_BOUNDARIES: usize = 450;

#[derive(Deserialize)]
struct ScanInput {
    under_logged_percent: u8,
    flag_run_days: u16,
    now_ms: i64,
    plan: Option<DayBoundaryPlan>,
}

impl ScanInput {
    fn parse(payload: &str) -> Result<(Self, FlagSettings), String> {
        let input: Self = serde_json::from_str(payload).map_err(|_| "invalid flag scan input")?;
        let settings = FlagSettings::new(input.under_logged_percent, input.flag_run_days)
            .map_err(|error| error.to_string())?;
        Ok((input, settings))
    }

    fn judged_with(&self) -> JudgedWith {
        JudgedWith {
            under_logged_percent: self.under_logged_percent,
            flag_run_days: self.flag_run_days,
        }
    }
}

/// The flag settings a replay judged its days with.
#[derive(Clone, Copy, Deserialize, PartialEq, Serialize)]
struct JudgedWith {
    under_logged_percent: u8,
    flag_run_days: u16,
}

/// What a scan at the end of `finished_day` would have seen.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
struct Assessment {
    finished_day: Option<WerdyDay>,
    run_start: Option<WerdyDay>,
    qualified_day: Option<WerdyDay>,
}

impl Assessment {
    fn from_progress(progress: FlagProgress, run_days: u16) -> Result<Self, String> {
        let run_start = progress
            .run_start
            .filter(|_| progress.state == FlagState::Flagged);
        let qualified_day = run_start
            .filter(|_| !progress.run_may_continue)
            .map(|start| {
                WerdyDay::from_unix_days(start.days_since_unix_epoch() + i64::from(run_days) - 1)
            })
            .transpose()
            .map_err(|error| error.to_string())?;
        Ok(Self {
            finished_day: progress.latest_finished_day,
            run_start,
            qualified_day,
        })
    }
}

/// Saved progress through the days a scan gap hid. `through` is the last day
/// already judged, with the settings it was judged under. A replay saved
/// before settings were stored has none.
#[derive(Clone, Deserialize, Serialize)]
struct ReplayState {
    through: WerdyDay,
    steps: Vec<Assessment>,
    #[serde(default)]
    settings: Option<JudgedWith>,
}

/// What the worker stored for this student, as returned by the server.
/// Unknown keys are ignored, so a worker rolled back to this build still
/// resumes after a later migration adds a key. Builds before this rule
/// reject unknown keys: rolling back to one of those after `boundaries`
/// was stored first needs `boundaries` cleared on the server.
#[derive(Deserialize)]
struct Saved {
    checkpoint: Option<String>,
    base_day: Option<WerdyDay>,
    replay: Option<ReplayState>,
    /// Day ends from earlier uploads that a later replay may still need.
    #[serde(default)]
    boundaries: Option<Vec<DayBoundary>>,
}

#[derive(Clone)]
struct Replay {
    state: ReplayState,
    plan: DayBoundaryPlan,
    settings: FlagSettings,
    run_days: u16,
    /// Earliest day worth judging, so a long gap stays bounded.
    first: WerdyDay,
    /// The latest finished day at the scan's `now`.
    last: WerdyDay,
}

/// Earlier day ends that the new upload no longer holds, followed by the
/// new upload, so a day keeps the end it had when it was uploaded.
fn known_boundaries(kept: Vec<DayBoundary>, plan: Option<&DayBoundaryPlan>) -> Vec<DayBoundary> {
    let Some(plan) = plan else {
        return kept;
    };
    let window = plan.boundaries.first().map(|row| row.day);
    let mut known: Vec<_> = kept
        .into_iter()
        .filter(|row| window.is_some_and(|first| row.day < first))
        .collect();
    known.extend(plan.boundaries.iter().copied());
    known
}

impl Replay {
    /// Judges each day after `through` up to `day` with the records as they stand.
    fn observe(&mut self, view: &WatchView, day: WerdyDay) -> Result<(), String> {
        let day = day.min(self.last);
        while self.state.through < day {
            let next = self
                .state
                .through
                .next()
                .map_err(|error| error.to_string())?;
            self.state.through = next;
            if next < self.first {
                continue;
            }
            let progress = flag_progress_through(
                &view.records().records(),
                Some(&self.plan),
                self.settings,
                Some(next),
            )
            .map_err(|error| error.to_string())?;
            push_step(
                &mut self.state.steps,
                Assessment::from_progress(progress, self.run_days)?,
            );
        }
        Ok(())
    }
}

/// Only flagged days matter to the warning rule. A day that only extends the
/// previous step replaces it, which keeps the list short and the result equal.
fn push_step(steps: &mut Vec<Assessment>, step: Assessment) {
    if step.run_start.is_none() {
        return;
    }
    if let Some(previous) = steps.last_mut()
        && previous.run_start == step.run_start
        && previous.qualified_day == step.qualified_day
    {
        *previous = step;
        return;
    }
    steps.push(step);
}

/// One student's stream, read and scored with the same rules as Support.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
#[derive(Clone)]
pub struct FlagScan {
    view: WatchView,
    /// The latest day the last completed scan judged, kept with the checkpoint.
    base_day: Option<WerdyDay>,
    replay: Option<Replay>,
    /// Day ends from this and earlier uploads, oldest first.
    known: Vec<DayBoundary>,
    /// False while the view is the stored checkpoint, unchanged.
    changed: bool,
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl FlagScan {
    /// A first scan reads the whole stream and judges only the latest day.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(constructor))]
    pub fn new() -> Result<FlagScan, String> {
        Ok(Self {
            view: WatchView::new().map_err(|error| error.to_string())?,
            base_day: None,
            replay: None,
            known: Vec::new(),
            changed: true,
        })
    }

    /// Continues from the stored checkpoint, or from the first change when
    /// there is none or this build cannot read it. Once a scan has judged a
    /// day (`base_day`), later days are judged one by one as later changes
    /// arrive, as a scan at the end of each day would have done. A student
    /// warned before checkpoints existed starts from the last flagged day.
    /// Days judged under other flag settings are judged again from the
    /// first change.
    pub fn resume(saved: &str, input: &str) -> Result<FlagScan, String> {
        let saved: Saved = serde_json::from_str(saved).map_err(|_| "invalid flag checkpoint")?;
        let (input, settings) = ScanInput::parse(input)?;
        let judged_with = input.judged_with();
        let had_replay = saved.replay.is_some();
        let stored_replay = saved
            .replay
            .filter(|stored| stored.settings == Some(judged_with));
        let start_over = had_replay && stored_replay.is_none();
        let restored = saved
            .checkpoint
            .as_deref()
            .filter(|_| !start_over)
            .and_then(|checkpoint| WatchView::restore(checkpoint).ok());
        // A replay can keep its judged days only with the view that judged them.
        let stored_replay = stored_replay.filter(|_| restored.is_some());
        let mut scan = Self::new()?;
        if let Some(view) = restored {
            scan.view = view;
            scan.changed = false;
        }
        scan.base_day = saved.base_day;
        scan.known = known_boundaries(saved.boundaries.unwrap_or_default(), input.plan.as_ref());
        let (Some(base_day), Some(plan)) = (saved.base_day, input.plan) else {
            return Ok(scan);
        };
        let last = plan
            .latest_finished(input.now_ms)
            .map_err(|error| error.to_string())?
            .unwrap_or(base_day);
        // Each stored day records what a scan at its end saw. Day numbers do
        // not depend on the plan, so the days stay when a new window arrives.
        let state = match stored_replay {
            Some(stored) => ReplayState {
                through: stored.through.max(base_day),
                steps: stored.steps,
                settings: Some(judged_with),
            },
            None => ReplayState {
                through: base_day,
                steps: Vec::new(),
                settings: Some(judged_with),
            },
        };
        let first = WerdyDay::from_unix_days(last.days_since_unix_epoch() - REPLAY_DAYS + 1)
            .map_err(|error| error.to_string())?;
        scan.replay = Some(Replay {
            state,
            plan,
            settings,
            run_days: input.flag_run_days,
            first,
            last,
        });
        Ok(scan)
    }

    pub fn cursor(&self) -> String {
        self.view.cursor().to_string()
    }

    /// Reads a raw JSON response so JavaScript never rounds sequence or operation ids.
    /// Bad input leaves the scan untouched.
    pub fn apply_page(&mut self, payload: &str) -> Result<(), String> {
        let batch: Batch = serde_json::from_str(payload).map_err(|_| "invalid flag stream page")?;
        if self.replay.is_none() {
            // The view keeps itself unchanged on bad input.
            self.view.apply(batch).map_err(|error| error.to_string())?;
            self.changed = true;
            return Ok(());
        }
        let mut staged = self.clone();
        staged.apply_batch(batch)?;
        staged.changed = true;
        *self = staged;
        Ok(())
    }

    /// The stream state to store. It holds no plan, so it stays valid when the plan changes.
    pub fn checkpoint(&self) -> Result<String, String> {
        self.view.save().map_err(|error| error.to_string())
    }

    /// False when the view is still the stored checkpoint, so the worker
    /// need not send it back.
    pub fn checkpoint_changed(&self) -> bool {
        self.changed
    }

    /// What to store with the checkpoint: the base day, the days judged
    /// since and the day ends a later replay may need, as
    /// `{"base_day": .., "replay": .., "boundaries": ..}`.
    pub fn progress(&self) -> Result<String, String> {
        // Days after the base day may be judged again: a settings change
        // restarts a paused replay from there.
        let judged = self.base_day;
        let earliest = self.replay.as_ref().map(|replay| replay.first);
        let boundaries: Vec<_> = self
            .known
            .iter()
            .filter(|row| judged.is_none_or(|day| row.day > day))
            .filter(|row| earliest.is_none_or(|day| row.day >= day))
            .collect();
        // The newest rows matter most. The server refuses more than 500.
        let boundaries = &boundaries[boundaries.len().saturating_sub(KEPT_BOUNDARIES)..];
        serde_json::to_string(&serde_json::json!({
            "base_day": self.base_day,
            "replay": self.replay.as_ref().map(|replay| &replay.state),
            "boundaries": (!boundaries.is_empty()).then_some(boundaries),
        }))
        .map_err(|_| "could not encode the flag progress".to_owned())
    }

    /// The latest day only, as a scan without a checkpoint sees it.
    pub fn assess(&self, payload: &str) -> Result<String, String> {
        let (input, settings) = ScanInput::parse(payload)?;
        serde_json::to_string(&self.latest(&input, settings)?)
            .map_err(|_| "could not encode the flag assessment".to_owned())
    }

    /// Every day to judge, oldest first. The last entry sets the checkpoint day.
    pub fn finish(&self, payload: &str) -> Result<String, String> {
        let (input, settings) = ScanInput::parse(payload)?;
        let mut latest = self.latest(&input, settings)?;
        let mut steps = Vec::new();
        if let Some(replay) = &self.replay {
            let mut replay = replay.clone();
            // No later change arrived, so the days before the latest one
            // looked as the records look now.
            if let Some(before) = latest.finished_day.and_then(|day| day.previous().ok()) {
                replay.observe(&self.view, before)?;
            }
            if latest.finished_day < Some(replay.state.through) {
                // A new window can reopen a day. Keep the judged days and
                // wait for that day to finish before judging it again.
                latest = Assessment {
                    finished_day: Some(replay.state.through),
                    run_start: None,
                    qualified_day: None,
                };
            }
            steps = replay.state.steps;
        }
        steps.push(latest);
        serde_json::to_string(&steps).map_err(|_| "could not encode the flag steps".to_owned())
    }
}

impl FlagScan {
    fn latest(&self, input: &ScanInput, settings: FlagSettings) -> Result<Assessment, String> {
        let progress = flag_progress(
            &self.view.records().records(),
            input.plan.as_ref(),
            settings,
            input.now_ms,
        )
        .map_err(|error| error.to_string())?;
        Assessment::from_progress(progress, input.flag_run_days)
    }

    /// Splits the page where a day ends between two changes, and judges the
    /// days that ended before the later change arrived.
    fn apply_batch(&mut self, batch: Batch) -> Result<(), String> {
        let Some(replay) = self.replay.as_mut() else {
            return self.view.apply(batch).map_err(|error| error.to_string());
        };
        let mut chunk = Vec::new();
        for row in batch.changes {
            let stamp = row.stamp();
            let at = i64::try_from(stamp.received_at).map_err(|_| "invalid change time")?;
            let finished = replay
                .plan
                .finished_by(at, &self.known)
                .map_err(|error| error.to_string())?;
            if let Some(day) = finished
                && day > replay.state.through
            {
                if let Some(cursor) = chunk
                    .last()
                    .map(|row: &werdy_sync::BatchRow| row.stamp().sequence)
                {
                    let changes = std::mem::take(&mut chunk);
                    self.view
                        .apply(Batch { changes, cursor })
                        .map_err(|error| error.to_string())?;
                }
                replay.observe(&self.view, day)?;
            }
            chunk.push(row);
        }
        self.view
            .apply(Batch {
                changes: chunk,
                cursor: batch.cursor,
            })
            .map_err(|error| error.to_string())
    }
}

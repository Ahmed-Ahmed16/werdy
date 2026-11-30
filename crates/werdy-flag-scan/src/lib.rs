#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;
use werdy_core::{DayBoundaryPlan, FlagSettings, FlagState, WerdyDay, flag_progress};
use werdy_sync::{Batch, WatchView};

#[derive(Deserialize)]
struct ScanInput {
    under_logged_percent: u8,
    flag_run_days: u16,
    now_ms: i64,
    plan: Option<DayBoundaryPlan>,
}

#[derive(Serialize)]
struct Assessment {
    finished_day: Option<WerdyDay>,
    run_start: Option<WerdyDay>,
    qualified_day: Option<WerdyDay>,
}

/// One student's stream, read and scored with the same rules as Support.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct FlagScan {
    view: WatchView,
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl FlagScan {
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(constructor))]
    pub fn new() -> Result<FlagScan, String> {
        Ok(Self {
            view: WatchView::new().map_err(|error| error.to_string())?,
        })
    }

    pub fn cursor(&self) -> String {
        self.view.cursor().to_string()
    }

    /// Reads a raw JSON response so JavaScript never rounds sequence or operation ids.
    pub fn apply_page(&mut self, payload: &str) -> Result<(), String> {
        let batch: Batch = serde_json::from_str(payload).map_err(|_| "invalid flag stream page")?;
        self.view.apply(batch).map_err(|error| error.to_string())
    }

    pub fn assess(&self, payload: &str) -> Result<String, String> {
        let input: ScanInput =
            serde_json::from_str(payload).map_err(|_| "invalid flag scan input")?;
        let settings = FlagSettings::new(input.under_logged_percent, input.flag_run_days)
            .map_err(|error| error.to_string())?;
        let progress = flag_progress(
            &self.view.records().records(),
            input.plan.as_ref(),
            settings,
            input.now_ms,
        )
        .map_err(|error| error.to_string())?;
        let run_start = progress
            .run_start
            .filter(|_| progress.state == FlagState::Flagged);
        let qualified_day = run_start
            .filter(|_| !progress.run_may_continue)
            .map(|start| {
                WerdyDay::from_unix_days(
                    start.days_since_unix_epoch() + i64::from(input.flag_run_days) - 1,
                )
            })
            .transpose()
            .map_err(|error| error.to_string())?;
        serde_json::to_string(&Assessment {
            finished_day: progress.latest_finished_day,
            run_start,
            qualified_day,
        })
        .map_err(|_| "could not encode the flag assessment".to_owned())
    }
}

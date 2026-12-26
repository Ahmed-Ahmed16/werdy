//! The location request, and the chosen place and prayer method.

use werdy_store::{Location, PrayerMethod};

use super::{AppState, EditorError};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum LocationRequestState {
    #[default]
    Idle,
    Finding(u64, Option<PrayerMethod>),
    Failed(&'static str),
}

/// Keeps a late browser answer from replacing a place chosen by the owner.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LocationRequest {
    pub(super) last_id: u64,
    pub(super) state: LocationRequestState,
}

impl LocationRequest {
    pub fn start(&mut self) -> Option<u64> {
        if self.is_finding() {
            return None;
        }
        self.last_id = self.last_id.wrapping_add(1);
        self.state = LocationRequestState::Finding(self.last_id, None);
        Some(self.last_id)
    }

    pub fn is_finding(&self) -> bool {
        matches!(self.state, LocationRequestState::Finding(_, _))
    }

    pub fn is_current(&self, id: u64) -> bool {
        matches!(self.state, LocationRequestState::Finding(current, _) if current == id)
    }

    pub fn succeed(&mut self, id: u64) -> bool {
        if !self.is_current(id) {
            return false;
        }
        self.state = LocationRequestState::Idle;
        true
    }

    pub fn fail(&mut self, id: u64) -> bool {
        self.fail_with(id, "location-error")
    }

    pub fn fail_to_save(&mut self, id: u64) -> bool {
        self.fail_with(id, "location-save-error")
    }

    pub(super) fn fail_with(&mut self, id: u64, key: &'static str) -> bool {
        if !self.is_current(id) {
            return false;
        }
        self.state = LocationRequestState::Failed(key);
        true
    }

    pub fn cancel(&mut self) {
        self.state = LocationRequestState::Idle;
    }

    pub fn save_error(&mut self) {
        self.state = LocationRequestState::Failed("location-save-error");
    }

    pub fn error_key(&self) -> Option<&'static str> {
        match self.state {
            LocationRequestState::Failed(key) => Some(key),
            _ => None,
        }
    }
}

impl AppState {
    pub fn set_location(&mut self, location: Location) -> Result<(), EditorError> {
        let method = crate::location::method_for_country(location.country.as_deref().unwrap_or(""))
            .map_err(|_| EditorError::RuleChange)?;
        if !self.data.setup.first_run_complete && location.city_key.is_some() {
            self.data.setup.first_run.location_choice = werdy_store::LocationChoice::Manual;
            self.first_run_dirty = true;
        }
        self.data.settings.prayer_method = method;
        self.pending_settings.prayer_method = Some(method);
        self.pending_settings.location = Some(Some(location.clone()));
        self.data.settings.location = Some(location);
        Ok(())
    }

    pub fn accept_location(&mut self, id: u64, location: Location) -> Result<bool, EditorError> {
        let LocationRequestState::Finding(current, method) = self.location_request.state else {
            return Ok(false);
        };
        if current != id {
            return Ok(false);
        }
        self.set_location(location)?;
        self.location_request.succeed(id);
        if let Some(method) = method {
            self.set_prayer_method(method);
        }
        Ok(true)
    }

    pub fn set_prayer_method(&mut self, method: PrayerMethod) {
        if let LocationRequestState::Finding(_, chosen) = &mut self.location_request.state {
            *chosen = Some(method);
        }
        self.data.settings.prayer_method = method;
        self.pending_settings.prayer_method = Some(method);
    }

    pub fn clear_location(&mut self) {
        self.location_request.cancel();
        self.data.settings.location = None;
        self.pending_settings.location = Some(None);
    }
}

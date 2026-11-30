use serde::{Deserialize, Serialize};

use super::{PushSubscription, SupabaseBackend, TimeRequest};
use crate::SyncError;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FlagWarning {
    pub id: String,
    pub mine: bool,
    pub email: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FlagWarnings {
    pub available: bool,
    pub enabled: bool,
    pub warnings: Vec<FlagWarning>,
}

#[derive(Serialize)]
struct Preference {
    enabled: bool,
}

#[derive(Serialize)]
struct Dismiss<'a> {
    warning_id: &'a str,
}

#[derive(Serialize)]
struct Subscribe<'a> {
    subscription: &'a PushSubscription,
}

impl SupabaseBackend {
    pub async fn flag_warnings(&self) -> Result<FlagWarnings, SyncError> {
        self.rpc("werdy_flag_warnings", &TimeRequest {}).await
    }

    pub async fn set_flag_warnings(&self, enabled: bool) -> Result<FlagWarnings, SyncError> {
        self.rpc("werdy_flag_warning_preference", &Preference { enabled })
            .await
    }

    pub async fn dismiss_flag_warning(&self, warning_id: &str) -> Result<FlagWarnings, SyncError> {
        self.rpc("werdy_flag_warning_dismiss", &Dismiss { warning_id })
            .await
    }

    /// Registers this phone for background warning checks and returns its
    /// device token. Only the token's hash is kept on the server.
    pub async fn flag_device_register(&self) -> Result<String, SyncError> {
        self.rpc("werdy_flag_device_register", &TimeRequest {})
            .await
    }

    pub async fn flag_push_subscribe(
        &self,
        subscription: &PushSubscription,
    ) -> Result<(), SyncError> {
        self.rpc_void("werdy_flag_push_subscribe", &Subscribe { subscription })
            .await
    }

    pub async fn push_stop_reminders(&self, endpoint: &str) -> Result<(), SyncError> {
        self.rpc_void("werdy_push_stop_reminders", &super::PushForget { endpoint })
            .await
    }

    pub async fn flag_push_registered(&self, endpoint: &str) -> Result<bool, SyncError> {
        self.rpc(
            "werdy_flag_push_registered",
            &super::PushForget { endpoint },
        )
        .await
    }
}

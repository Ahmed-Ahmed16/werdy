//! Why sync data was refused, as types.
//!
//! Each reason prints the exact text `SyncError::Invalid` held when it was a
//! string, so logs and the JavaScript worker see the same words. Code that
//! needs to react to one reason matches its variant, never its text.

use std::fmt;

/// A row's content breaks a rule every row must keep.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RowError {
    /// "archive period is empty or reversed"
    ArchivePeriodReversed,
    /// "could not encode deed note"
    DeedNoteEncoding,
    /// "dated rule removal is not supported"
    DatedRuleRemoval,
    /// "deed has no initial rule"
    NoInitialRule,
    /// "deed name exceeds 1024 bytes"
    DeedNameTooLong,
    /// "deed note exceeds sync row size"
    DeedNoteTooLarge,
    /// "deed sequence is zero"
    DeedSequenceZero,
    /// "duplicate or deleted local deed"
    DuplicateLocalDeed,
    /// "initial rule differs from creation day"
    InitialRuleDay,
    /// "invalid deed note"
    DeedNote,
    /// "mark references unknown deed"
    MarkUnknownDeed,
    /// "note id is zero"
    NoteIdZero,
    /// "note text contains a zero character"
    NoteTextZeroCharacter,
    /// "operation id is zero"
    OperationIdZero,
    /// "orphan mark or conflicting tombstone"
    OrphanMark,
    /// "rule references unknown deed"
    RuleUnknownDeed,
    /// "setting missing from snapshot"
    SettingMissing,
    /// "starter deed aliases need distinct ids"
    StarterAliasSameIds,
    /// "note text exceeds 8192 bytes"
    NoteTextTooLong,
    /// "install id must be 1 to 128 ASCII letters, digits or underscores"
    InstallId,
    /// "deed name key must be 1 to 128 bytes"
    DeedNameKey,
    /// "starter key must be 1 to 128 bytes"
    StarterKey,
    /// "category key must be 1 to 128 bytes"
    CategoryKey,
    /// "slot key must be 1 to 128 bytes"
    SlotKey,
    /// "target unit key must be 1 to 128 bytes"
    TargetUnitKey,
    /// "chosen set key must be 1 to 128 bytes"
    ChosenSetKey,
    /// "invalid Quran log"
    QuranLog,
    /// "direction key must be 1 to 128 bytes"
    QuranDirection,
}

impl RowError {
    /// The text this reason had before it was a type.
    pub fn text(self) -> &'static str {
        match self {
            Self::ArchivePeriodReversed => "archive period is empty or reversed",
            Self::DeedNoteEncoding => "could not encode deed note",
            Self::DatedRuleRemoval => "dated rule removal is not supported",
            Self::NoInitialRule => "deed has no initial rule",
            Self::DeedNameTooLong => "deed name exceeds 1024 bytes",
            Self::DeedNoteTooLarge => "deed note exceeds sync row size",
            Self::DeedSequenceZero => "deed sequence is zero",
            Self::DuplicateLocalDeed => "duplicate or deleted local deed",
            Self::InitialRuleDay => "initial rule differs from creation day",
            Self::DeedNote => "invalid deed note",
            Self::MarkUnknownDeed => "mark references unknown deed",
            Self::NoteIdZero => "note id is zero",
            Self::NoteTextZeroCharacter => "note text contains a zero character",
            Self::OperationIdZero => "operation id is zero",
            Self::OrphanMark => "orphan mark or conflicting tombstone",
            Self::RuleUnknownDeed => "rule references unknown deed",
            Self::SettingMissing => "setting missing from snapshot",
            Self::StarterAliasSameIds => "starter deed aliases need distinct ids",
            Self::NoteTextTooLong => "note text exceeds 8192 bytes",
            Self::InstallId => "install id must be 1 to 128 ASCII letters, digits or underscores",
            Self::DeedNameKey => "deed name key must be 1 to 128 bytes",
            Self::StarterKey => "starter key must be 1 to 128 bytes",
            Self::CategoryKey => "category key must be 1 to 128 bytes",
            Self::SlotKey => "slot key must be 1 to 128 bytes",
            Self::TargetUnitKey => "target unit key must be 1 to 128 bytes",
            Self::ChosenSetKey => "chosen set key must be 1 to 128 bytes",
            Self::QuranLog => "invalid Quran log",
            Self::QuranDirection => "direction key must be 1 to 128 bytes",
        }
    }
}

impl fmt::Display for RowError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.text())
    }
}

/// A cohort watcher's operation does something only the student may do, or is badly formed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WatcherError {
    /// "a deed note must name each covered deed once"
    NoteDeedRepeated,
    /// "a watcher can not delete a deed, archive it"
    DeleteDeed,
    /// "a watcher can not delete a note"
    DeleteNote,
    /// "a watcher can not merge deeds"
    MergeDeeds,
    /// "a watcher can not touch the student's own deeds"
    StudentDeed,
    /// "a watcher can not write marks"
    WriteMarks,
    /// "a watcher can not write settings"
    WriteSettings,
    /// "deed author and lock are supplied by the server"
    AuthorOrLock,
    /// "first rule must start on the creation day"
    FirstRuleDay,
    /// "notes belong to one student"
    NoteStudents,
    /// "watcher batch exceeds 256 operations"
    BatchTooLarge,
    /// "watcher operations use a cohort install"
    Install,
}

impl WatcherError {
    /// The text this reason had before it was a type.
    pub fn text(self) -> &'static str {
        match self {
            Self::NoteDeedRepeated => "a deed note must name each covered deed once",
            Self::DeleteDeed => "a watcher can not delete a deed, archive it",
            Self::DeleteNote => "a watcher can not delete a note",
            Self::MergeDeeds => "a watcher can not merge deeds",
            Self::StudentDeed => "a watcher can not touch the student's own deeds",
            Self::WriteMarks => "a watcher can not write marks",
            Self::WriteSettings => "a watcher can not write settings",
            Self::AuthorOrLock => "deed author and lock are supplied by the server",
            Self::FirstRuleDay => "first rule must start on the creation day",
            Self::NoteStudents => "notes belong to one student",
            Self::BatchTooLarge => "watcher batch exceeds 256 operations",
            Self::Install => "watcher operations use a cohort install",
        }
    }
}

impl fmt::Display for WatcherError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.text())
    }
}

/// The pull or push stream, or the engine's own state, does not line up.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreamError {
    /// "cursor is ahead of server"
    CursorAhead,
    /// "accepted row index out of range"
    AcceptedIndex,
    /// "background sync belongs to another state"
    ForeignBackground,
    /// "collision belongs to another state"
    ForeignCollision,
    /// "conflicting deed identity"
    DeedIdentity,
    /// "new install matches current install"
    SameInstall,
    /// "phone clock moved backwards during sample"
    ClockBackwards,
    /// "pull cursor moved backwards"
    CursorBackwards,
    /// "pull cursor skipped changes"
    CursorSkipped,
    /// "pull stream is incomplete or out of order"
    OutOfOrder,
    /// "push acknowledged a different operation"
    AckOtherOperation,
    /// "push acknowledged an unreadable operation"
    AckUnreadable,
    /// "push receipt differs from pull stream"
    ReceiptDiffers,
    /// "server stamp has two values"
    StampTwoValues,
    /// "server stamp outside cursor"
    StampOutsideCursor,
    /// "incomplete push acknowledgement"
    IncompleteAck,
}

impl StreamError {
    /// The text this reason had before it was a type.
    pub fn text(self) -> &'static str {
        match self {
            Self::CursorAhead => "cursor is ahead of server",
            Self::AcceptedIndex => "accepted row index out of range",
            Self::ForeignBackground => "background sync belongs to another state",
            Self::ForeignCollision => "collision belongs to another state",
            Self::DeedIdentity => "conflicting deed identity",
            Self::SameInstall => "new install matches current install",
            Self::ClockBackwards => "phone clock moved backwards during sample",
            Self::CursorBackwards => "pull cursor moved backwards",
            Self::CursorSkipped => "pull cursor skipped changes",
            Self::OutOfOrder => "pull stream is incomplete or out of order",
            Self::AckOtherOperation => "push acknowledged a different operation",
            Self::AckUnreadable => "push acknowledged an unreadable operation",
            Self::ReceiptDiffers => "push receipt differs from pull stream",
            Self::StampTwoValues => "server stamp has two values",
            Self::StampOutsideCursor => "server stamp outside cursor",
            Self::IncompleteAck => "incomplete push acknowledgement",
        }
    }
}

impl fmt::Display for StreamError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.text())
    }
}

/// A server reply, a saved session or a sync setting could not be read or used.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReplyError {
    /// "Supabase URL must be a secure project origin"
    InsecureUrl,
    /// "Supabase requires a public publishable key"
    NotPublishableKey,
    /// "invalid RPC path"
    RpcPath,
    /// "invalid Supabase RPC response"
    RpcResponse,
    /// "invalid Supabase URL"
    SupabaseUrl,
    /// "invalid access token"
    AccessToken,
    /// "invalid credential header"
    CredentialHeader,
    /// "invalid sync URL"
    SyncUrl,
    /// "invalid Google credential"
    GoogleCredential,
    /// "invalid saved session"
    SavedSession,
    /// "invalid session expiry"
    SessionExpiry,
    /// "missing session expiry"
    MissingSessionExpiry,
    /// "refreshed session changed owner"
    SessionOwnerChanged,
    /// "invalid personal code reply"
    PersonalCodeReply,
    /// "invalid watch page"
    WatchPage,
    /// "invalid sync page"
    SyncPage,
}

impl ReplyError {
    /// The text this reason had before it was a type.
    pub fn text(self) -> &'static str {
        match self {
            Self::InsecureUrl => "Supabase URL must be a secure project origin",
            Self::NotPublishableKey => "Supabase requires a public publishable key",
            Self::RpcPath => "invalid RPC path",
            Self::RpcResponse => "invalid Supabase RPC response",
            Self::SupabaseUrl => "invalid Supabase URL",
            Self::AccessToken => "invalid access token",
            Self::CredentialHeader => "invalid credential header",
            Self::SyncUrl => "invalid sync URL",
            Self::GoogleCredential => "invalid Google credential",
            Self::SavedSession => "invalid saved session",
            Self::SessionExpiry => "invalid session expiry",
            Self::MissingSessionExpiry => "missing session expiry",
            Self::SessionOwnerChanged => "refreshed session changed owner",
            Self::PersonalCodeReply => "invalid personal code reply",
            Self::WatchPage => "invalid watch page",
            Self::SyncPage => "invalid sync page",
        }
    }
}

impl fmt::Display for ReplyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.text())
    }
}

/// The caller's own input was refused before any request was sent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputError {
    /// "invalid email"
    Email,
    /// "sync batch exceeds 1024 operations"
    BatchTooLarge,
    /// "invalid id"
    Id,
    /// "note required"
    NoteRequired,
    /// "deed note required"
    DeedNoteRequired,
    /// "unknown role"
    UnknownRole,
    /// "invalid watch limit"
    WatchLimit,
    /// "share request refused": a typed code longer than 32 bytes. The
    /// text is what the server gives for a wrong code, so the screen
    /// treats both alike.
    CodeTooLong,
}

impl InputError {
    /// The text this reason had before it was a type.
    pub fn text(self) -> &'static str {
        match self {
            Self::Email => "invalid email",
            Self::BatchTooLarge => "sync batch exceeds 1024 operations",
            Self::Id => "invalid id",
            Self::NoteRequired => "note required",
            Self::DeedNoteRequired => "deed note required",
            Self::UnknownRole => "unknown role",
            Self::WatchLimit => "invalid watch limit",
            Self::CodeTooLong => "share request refused",
        }
    }
}

impl fmt::Display for InputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.text())
    }
}

/// The server refused a request: it was cancelled, expired or answered elsewhere.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// "account delete refused"
    AccountDelete,
    /// "cohort request refused"
    CohortRequest,
    /// "share request refused"
    ShareRequest,
}

impl Refusal {
    /// The text this reason had before it was a type.
    pub fn text(self) -> &'static str {
        match self {
            Self::AccountDelete => "account delete refused",
            Self::CohortRequest => "cohort request refused",
            Self::ShareRequest => "share request refused",
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.text())
    }
}

/// The app's own saved sync state could not be read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LocalError {
    /// "invalid sync checkpoint"
    Checkpoint,
    /// "invalid synced records"
    SyncedRecords,
    /// "account changed": the signed in account changed during the step.
    AccountChanged,
    /// serde could not read or write saved state. Holds serde's own message,
    /// since its error type cannot be cloned or compared.
    Json(String),
}

impl fmt::Display for LocalError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Checkpoint => "invalid sync checkpoint",
            Self::SyncedRecords => "invalid synced records",
            Self::AccountChanged => "account changed",
            Self::Json(reason) => reason,
        })
    }
}

/// Why sync data was refused. See the module docs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InvalidReason {
    Row(RowError),
    Watcher(WatcherError),
    Stream(StreamError),
    Reply(ReplyError),
    Input(InputError),
    Refused(Refusal),
    Local(LocalError),
    /// A row broke a rule of the deed model, for example a rule change
    /// before the deed began.
    Core(werdy_core::Error),
    /// A row could not be stored in the records.
    Store(werdy_store::StoreError),
}

impl fmt::Display for InvalidReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Row(reason) => reason.fmt(formatter),
            Self::Watcher(reason) => reason.fmt(formatter),
            Self::Stream(reason) => reason.fmt(formatter),
            Self::Reply(reason) => reason.fmt(formatter),
            Self::Input(reason) => reason.fmt(formatter),
            Self::Refused(reason) => reason.fmt(formatter),
            Self::Local(reason) => reason.fmt(formatter),
            Self::Core(error) => error.fmt(formatter),
            Self::Store(error) => error.fmt(formatter),
        }
    }
}

impl From<RowError> for InvalidReason {
    fn from(reason: RowError) -> Self {
        Self::Row(reason)
    }
}

impl From<WatcherError> for InvalidReason {
    fn from(reason: WatcherError) -> Self {
        Self::Watcher(reason)
    }
}

impl From<StreamError> for InvalidReason {
    fn from(reason: StreamError) -> Self {
        Self::Stream(reason)
    }
}

impl From<ReplyError> for InvalidReason {
    fn from(reason: ReplyError) -> Self {
        Self::Reply(reason)
    }
}

impl From<Refusal> for InvalidReason {
    fn from(reason: Refusal) -> Self {
        Self::Refused(reason)
    }
}

impl From<werdy_core::Error> for InvalidReason {
    fn from(error: werdy_core::Error) -> Self {
        Self::Core(error)
    }
}

impl From<werdy_store::StoreError> for InvalidReason {
    fn from(error: werdy_store::StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<InputError> for InvalidReason {
    fn from(reason: InputError) -> Self {
        Self::Input(reason)
    }
}

impl From<LocalError> for InvalidReason {
    fn from(reason: LocalError) -> Self {
        Self::Local(reason)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every reason keeps the exact text it had as a string.
    #[test]
    fn each_reason_prints_its_old_text() {
        let cases: &[(InvalidReason, &str)] = &[
            (InputError::Email.into(), "invalid email"),
            (
                InputError::BatchTooLarge.into(),
                "sync batch exceeds 1024 operations",
            ),
            (InputError::Id.into(), "invalid id"),
            (InputError::NoteRequired.into(), "note required"),
            (InputError::DeedNoteRequired.into(), "deed note required"),
            (InputError::UnknownRole.into(), "unknown role"),
            (InputError::WatchLimit.into(), "invalid watch limit"),
            (InputError::CodeTooLong.into(), "share request refused"),
            (LocalError::Checkpoint.into(), "invalid sync checkpoint"),
            (LocalError::SyncedRecords.into(), "invalid synced records"),
            (LocalError::AccountChanged.into(), "account changed"),
            (
                LocalError::Json("expected value".into()).into(),
                "expected value",
            ),
            (
                werdy_core::Error::NoteTooLong.into(),
                "note text exceeds 8192 bytes",
            ),
            (
                RowError::ArchivePeriodReversed.into(),
                "archive period is empty or reversed",
            ),
            (
                RowError::DeedNoteEncoding.into(),
                "could not encode deed note",
            ),
            (
                RowError::DatedRuleRemoval.into(),
                "dated rule removal is not supported",
            ),
            (RowError::NoInitialRule.into(), "deed has no initial rule"),
            (
                RowError::DeedNameTooLong.into(),
                "deed name exceeds 1024 bytes",
            ),
            (
                RowError::DeedNoteTooLarge.into(),
                "deed note exceeds sync row size",
            ),
            (RowError::DeedSequenceZero.into(), "deed sequence is zero"),
            (
                RowError::DuplicateLocalDeed.into(),
                "duplicate or deleted local deed",
            ),
            (
                RowError::InitialRuleDay.into(),
                "initial rule differs from creation day",
            ),
            (RowError::DeedNote.into(), "invalid deed note"),
            (
                RowError::MarkUnknownDeed.into(),
                "mark references unknown deed",
            ),
            (RowError::NoteIdZero.into(), "note id is zero"),
            (
                RowError::NoteTextZeroCharacter.into(),
                "note text contains a zero character",
            ),
            (RowError::OperationIdZero.into(), "operation id is zero"),
            (
                RowError::OrphanMark.into(),
                "orphan mark or conflicting tombstone",
            ),
            (
                RowError::RuleUnknownDeed.into(),
                "rule references unknown deed",
            ),
            (
                RowError::SettingMissing.into(),
                "setting missing from snapshot",
            ),
            (
                RowError::StarterAliasSameIds.into(),
                "starter deed aliases need distinct ids",
            ),
            (
                RowError::NoteTextTooLong.into(),
                "note text exceeds 8192 bytes",
            ),
            (
                RowError::InstallId.into(),
                "install id must be 1 to 128 ASCII letters, digits or underscores",
            ),
            (
                RowError::DeedNameKey.into(),
                "deed name key must be 1 to 128 bytes",
            ),
            (
                RowError::StarterKey.into(),
                "starter key must be 1 to 128 bytes",
            ),
            (
                RowError::CategoryKey.into(),
                "category key must be 1 to 128 bytes",
            ),
            (RowError::SlotKey.into(), "slot key must be 1 to 128 bytes"),
            (
                RowError::TargetUnitKey.into(),
                "target unit key must be 1 to 128 bytes",
            ),
            (
                RowError::ChosenSetKey.into(),
                "chosen set key must be 1 to 128 bytes",
            ),
            (RowError::QuranLog.into(), "invalid Quran log"),
            (
                RowError::QuranDirection.into(),
                "direction key must be 1 to 128 bytes",
            ),
            (
                WatcherError::NoteDeedRepeated.into(),
                "a deed note must name each covered deed once",
            ),
            (
                WatcherError::DeleteDeed.into(),
                "a watcher can not delete a deed, archive it",
            ),
            (
                WatcherError::DeleteNote.into(),
                "a watcher can not delete a note",
            ),
            (
                WatcherError::MergeDeeds.into(),
                "a watcher can not merge deeds",
            ),
            (
                WatcherError::StudentDeed.into(),
                "a watcher can not touch the student's own deeds",
            ),
            (
                WatcherError::WriteMarks.into(),
                "a watcher can not write marks",
            ),
            (
                WatcherError::WriteSettings.into(),
                "a watcher can not write settings",
            ),
            (
                WatcherError::AuthorOrLock.into(),
                "deed author and lock are supplied by the server",
            ),
            (
                WatcherError::FirstRuleDay.into(),
                "first rule must start on the creation day",
            ),
            (
                WatcherError::NoteStudents.into(),
                "notes belong to one student",
            ),
            (
                WatcherError::BatchTooLarge.into(),
                "watcher batch exceeds 256 operations",
            ),
            (
                WatcherError::Install.into(),
                "watcher operations use a cohort install",
            ),
            (StreamError::CursorAhead.into(), "cursor is ahead of server"),
            (
                StreamError::AcceptedIndex.into(),
                "accepted row index out of range",
            ),
            (
                StreamError::ForeignBackground.into(),
                "background sync belongs to another state",
            ),
            (
                StreamError::ForeignCollision.into(),
                "collision belongs to another state",
            ),
            (
                StreamError::DeedIdentity.into(),
                "conflicting deed identity",
            ),
            (
                StreamError::SameInstall.into(),
                "new install matches current install",
            ),
            (
                StreamError::ClockBackwards.into(),
                "phone clock moved backwards during sample",
            ),
            (
                StreamError::CursorBackwards.into(),
                "pull cursor moved backwards",
            ),
            (
                StreamError::CursorSkipped.into(),
                "pull cursor skipped changes",
            ),
            (
                StreamError::OutOfOrder.into(),
                "pull stream is incomplete or out of order",
            ),
            (
                StreamError::AckOtherOperation.into(),
                "push acknowledged a different operation",
            ),
            (
                StreamError::AckUnreadable.into(),
                "push acknowledged an unreadable operation",
            ),
            (
                StreamError::ReceiptDiffers.into(),
                "push receipt differs from pull stream",
            ),
            (
                StreamError::StampTwoValues.into(),
                "server stamp has two values",
            ),
            (
                StreamError::StampOutsideCursor.into(),
                "server stamp outside cursor",
            ),
            (
                StreamError::IncompleteAck.into(),
                "incomplete push acknowledgement",
            ),
            (
                ReplyError::InsecureUrl.into(),
                "Supabase URL must be a secure project origin",
            ),
            (
                ReplyError::NotPublishableKey.into(),
                "Supabase requires a public publishable key",
            ),
            (ReplyError::RpcPath.into(), "invalid RPC path"),
            (
                ReplyError::RpcResponse.into(),
                "invalid Supabase RPC response",
            ),
            (ReplyError::SupabaseUrl.into(), "invalid Supabase URL"),
            (ReplyError::AccessToken.into(), "invalid access token"),
            (
                ReplyError::CredentialHeader.into(),
                "invalid credential header",
            ),
            (ReplyError::SyncUrl.into(), "invalid sync URL"),
            (
                ReplyError::GoogleCredential.into(),
                "invalid Google credential",
            ),
            (ReplyError::SavedSession.into(), "invalid saved session"),
            (ReplyError::SessionExpiry.into(), "invalid session expiry"),
            (
                ReplyError::MissingSessionExpiry.into(),
                "missing session expiry",
            ),
            (
                ReplyError::SessionOwnerChanged.into(),
                "refreshed session changed owner",
            ),
            (
                ReplyError::PersonalCodeReply.into(),
                "invalid personal code reply",
            ),
            (ReplyError::WatchPage.into(), "invalid watch page"),
            (ReplyError::SyncPage.into(), "invalid sync page"),
            (Refusal::AccountDelete.into(), "account delete refused"),
            (Refusal::CohortRequest.into(), "cohort request refused"),
            (Refusal::ShareRequest.into(), "share request refused"),
        ];
        let store = werdy_store::StoreError::Backend("disk full".into());
        assert_eq!(
            InvalidReason::from(store.clone()).to_string(),
            store.to_string()
        );
        for (reason, text) in cases {
            assert_eq!(reason.to_string(), *text);
            assert_eq!(
                crate::SyncError::Invalid(reason.clone()).to_string(),
                format!("invalid sync data: {text}")
            );
        }
    }
}

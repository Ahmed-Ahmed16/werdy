use std::{cell::RefCell, rc::Rc};

use super::icons::{LineIcon, line};
use dioxus::prelude::*;
use werdy_sync::WatcherOps;

use super::{cohort::CohortHandle, context::use_i18n};
use crate::{
    account::{
        runtime::{AccountHandle, AccountView},
        sharing,
    },
    cohort::live::{LiveCohorts, Request, Snapshot, error_key},
};

mod notes;
pub(super) use notes::StudentNotes;

type Live = Rc<RefCell<LiveCohorts>>;

pub fn use_live_cohorts() {
    let handle = use_context::<CohortHandle>();
    let account = use_context::<AccountHandle>();
    let status = use_context::<Signal<AccountView>>();
    let mut support_ui = use_context::<Signal<super::cohort::SupportUi>>();
    let mut state = use_context::<Signal<crate::state::AppState>>();
    use_effect(move || {
        let generation = status.read().generation;
        let Some(live) = &handle.live else {
            return;
        };
        if !live.borrow_mut().set_generation(generation) {
            return;
        }
        support_ui.set(super::cohort::SupportUi::default());
        let on_support = state.peek().screen == crate::state::Screen::SupportDashboard;
        if on_support {
            state.write().show_screen(crate::state::Screen::Sheet);
        }
        handle.notify();
        if generation.is_some() {
            let ops = account
                .0
                .account
                .borrow()
                .session
                .as_ref()
                .map(|_| WatcherOps::new());
            match ops {
                Some(Ok(ops)) => {
                    live.borrow_mut().ops = Some(ops);
                    run_with_store(handle.clone(), account.0.clone(), Request::Load);
                }
                _ => {
                    live.borrow_mut().error = Some("support-error");
                    handle.notify();
                }
            }
        }
    });
}

pub fn run(handle: CohortHandle, request: Request) {
    try_run(handle, request);
}

/// Like [`run`], and says whether the request started.
pub fn try_run(handle: CohortHandle, request: Request) -> bool {
    let account = consume_context::<AccountHandle>();
    run_with_store(handle, account.0, request)
}

/// Starts a cohort request. Returns false when it could not start: busy,
/// another write waiting, or no live data for this account.
fn run_with_store(
    handle: CohortHandle,
    store: Rc<crate::account::AccountStore>,
    request: Request,
) -> bool {
    let Some(live) = handle.live.clone() else {
        return false;
    };
    let generation = store.account.borrow().generation;
    if live.borrow().busy
        || live.borrow().generation != Some(generation)
        || live
            .borrow()
            .pending
            .as_ref()
            .is_some_and(|pending| pending.is_retryable_write() && pending != &request)
    {
        return false;
    }
    {
        let mut live = live.borrow_mut();
        live.busy = true;
        live.error = None;
        live.pending = Some(request.clone());
        if matches!(request, Request::Redeem(_)) {
            live.joined = false;
        }
        if matches!(request, Request::Invite(_)) {
            live.invite = None;
        }
    }
    handle.notify();
    dioxus::dioxus_core::spawn_forever(async move {
        if !super::sharing::wait_for_sync(&store, generation).await {
            return;
        }
        store.account.borrow_mut().sharing_busy = true;
        let flight = super::sharing::Flight(store.clone(), generation);
        let reply = sharing::execute(
            &store,
            &sharing::Request::Cohort(request.clone()),
            generation,
        )
        .await;
        if store.account.borrow().generation != generation
            || live.borrow().generation != Some(generation)
        {
            return;
        }
        let reload = receive(&live, generation, &request, reply);
        handle.notify();
        drop(flight);
        if reload {
            run_with_store(handle, store, Request::Load);
        }
    });
    true
}

fn receive(
    live: &Live,
    generation: u64,
    request: &Request,
    reply: Result<sharing::Reply, werdy_sync::SyncError>,
) -> bool {
    let mut live = live.borrow_mut();
    if live.generation != Some(generation) {
        return false;
    }
    live.busy = false;
    match reply {
        Ok(sharing::Reply::Cohort(reply)) => {
            live.pending = None;
            live.error = None;
            match reply {
                crate::account::cohort::Reply::Loaded(snapshot) => {
                    live.snapshot = snapshot;
                    live.loaded = true;
                }
                crate::account::cohort::Reply::Invite(invite) => {
                    if let Request::Invite(cohort) = request {
                        live.invite = Some((cohort.clone(), invite));
                    }
                }
                crate::account::cohort::Reply::Changed => {
                    if matches!(request, Request::Redeem(_)) {
                        live.joined = true;
                    }
                    if let Request::SaveDeedNote { student, .. } = request {
                        live.discard_note_draft(student);
                    }
                    return true;
                }
            }
        }
        Err(werdy_sync::SyncError::Http(409))
            if matches!(
                request,
                Request::ArchiveNote(..)
                    | Request::SaveDeedNote { .. }
                    | Request::EditStarter { .. }
            ) =>
        {
            live.pending = None;
            live.error = Some("support-note-refresh");
        }
        Err(werdy_sync::SyncError::Http(409))
            if matches!(
                request,
                Request::Push(crate::cohort::DeedScope::Student(_), _)
            ) =>
        {
            live.pending = None;
            live.error = Some("support-add-already-tracked");
        }
        Err(error) => {
            use werdy_sync::SyncError;
            live.error = Some(error_key(&error));
            let retry_write = request.is_retryable_write()
                && matches!(
                    error,
                    SyncError::Backend(_) | SyncError::Http(408 | 429 | 500..=599)
                );
            if !retry_write {
                live.pending = None;
            }
            if matches!(error, SyncError::Http(401 | 403)) {
                live.snapshot = Snapshot::default();
                live.loaded = false;
                live.invite = None;
            } else if matches!(request, Request::Load) && !live.snapshot.cohorts.is_empty() {
                live.error = Some("support-refresh-failed");
            }
        }
        _ => {
            live.pending = None;
            live.error = Some("support-error");
        }
    }
    false
}

#[component]
pub fn LiveStatus() -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    handle.subscribe();
    let Some(live) = handle.current_live() else {
        return rsx! {};
    };
    let live = live.borrow();
    let error = live.error;
    let busy = live.busy;
    let retry = live.pending.clone().unwrap_or(Request::Load);
    let retry_handle = handle.clone();
    rsx! {
        if busy { p { role: "status", {i18n.t("support-loading")} } }
        if let Some(error) = error {
            p { role: "alert", class: "cohort-error", {i18n.t(error)} }
            button { class: "secondary-button", disabled: busy, onclick: move |_| run(retry_handle.clone(), retry.clone()), {i18n.t("support-retry")} }
        }
    }
}

#[component]
pub fn AssignStudent(cohort: String) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    handle.subscribe();
    let mut selected = use_signal(String::new);
    let Some(live) = handle.current_live() else {
        return rsx! {};
    };
    let live = live.borrow();
    let candidates = live
        .snapshot
        .assignment_candidates
        .get(&cohort)
        .cloned()
        .unwrap_or_default();
    let busy = live.busy || live.pending.is_some();
    let assignment = live.snapshot.assignment(&cohort, &selected());
    let disabled = busy || assignment.is_none();
    let visible_selection = if assignment.is_some() {
        selected()
    } else {
        String::new()
    };
    drop(live);
    let assign_handle = handle.clone();

    rsx! {
        section { class: "cohort-card", aria_labelledby: "support-assign-title",
            h2 { id: "support-assign-title", class: "cohort-card-title", {i18n.t("support-assign-title")} }
            if candidates.is_empty() {
                p { class: "cohort-caption", {i18n.t("support-assign-empty")} }
            } else {
                form { onsubmit: move |event| {
                    event.prevent_default();
                    if let Some(request) = assignment.clone() {
                        run(assign_handle.clone(), request);
                    }
                },
                    label { class: "editor-label", r#for: "support-assign-student", {i18n.t("support-assign-student")} }
                    select { id: "support-assign-student", class: "editor-input", value: "{visible_selection}", disabled: busy,
                        onchange: move |event| selected.set(event.value()),
                        option { value: "", {i18n.t("support-assign-pick")} }
                        for student in candidates {
                            option { key: "{student.id}", value: "{student.id}",
                                {student.email.clone().unwrap_or_else(|| student.id.clone())}
                            }
                        }
                    }
                    button { r#type: "submit", class: "primary-button", disabled, {i18n.t("support-assign-add")} }
                }
            }
            button {
                class: "secondary-button",
                disabled: busy,
                onclick: move |_| run(handle.clone(), Request::Load),
                {i18n.t("support-assign-refresh")}
            }
        }
    }
}

#[component]
pub fn InviteButton(cohort: String) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    handle.subscribe();
    let mut copied = use_signal(|| None::<bool>);
    let Some(live) = handle.current_live() else {
        return rsx! {};
    };
    let busy = {
        let live = live.borrow();
        live.busy || live.pending.is_some()
    };
    let invite = live
        .borrow()
        .invite
        .clone()
        .filter(|(id, _)| id == &cohort)
        .map(|(_, invite)| invite);
    let create_handle = handle.clone();
    rsx! {
        section { class: "cohort-card",
            button { class: "secondary-button", disabled: busy, onclick: move |_| { copied.set(None); run(create_handle.clone(), Request::Invite(cohort.clone())); }, {i18n.t("support-invite-create")} }
            if let Some(invite) = invite {
                label { r#for: "cohort-invite-code", {i18n.t("support-invite-code")} }
                input { id: "cohort-invite-code", class: "cohort-invite-code", readonly: true, dir: "ltr", value: "{invite.code}" }
                if let Some(date) = crate::account::runtime::display_time(invite.expires_at) {
                    p { {i18n.t_with("support-invite-expires", &[("date", fluent_bundle::FluentValue::from(date))])} }
                } else {
                    p { {i18n.t("support-invite-expiry-unavailable")} }
                }
                button { class: "secondary-button", onclick: move |_| {
                    let code = invite.code.clone();
                    spawn(async move { copied.set(Some(super::sharing::copy_code(code).await)); });
                }, {i18n.t("support-invite-copy")} }
                if let Some(copied) = copied() {
                    p { role: "status", {i18n.t(if copied { "support-invite-copied" } else { "support-invite-copy-failed" })} }
                }
            }
        }
    }
}

#[component]
pub fn RedeemCard() -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    handle.subscribe();
    let mut code = use_signal(String::new);
    let Some(live) = handle.current_live() else {
        return rsx! {};
    };
    let busy = {
        let live = live.borrow();
        live.busy || live.pending.is_some()
    };
    let joined = live.borrow().joined;
    let redeem_handle = handle.clone();
    rsx! {
        section { class: "settings-card", aria_labelledby: "support-mentor-title",
            h2 { id: "support-mentor-title", class: "card-title", LineIcon { path: line::PEOPLE } {i18n.t("support-mentor-title")} }
            form { onsubmit: move |event| {
                event.prevent_default();
                run(redeem_handle.clone(), Request::Redeem(code().trim().to_owned()));
            },
                label { r#for: "support-mentor-code", {i18n.t("support-invite-code")} }
                input { id: "support-mentor-code", class: "editor-input", dir: "ltr", value: "{code}", maxlength: 32, disabled: busy, oninput: move |event| code.set(event.value()) }
                button { r#type: "submit", class: "primary-button", disabled: busy || code().trim().is_empty(), {i18n.t("support-invite-join")} }
            }
            if joined { p { role: "status", {i18n.t("support-invite-joined")} } }
            LiveStatus {}
            button { class: "secondary-button", disabled: busy, onclick: move |_| run(handle.clone(), Request::Load), {i18n.t("support-reload")} }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::account::cohort::Reply;
    use werdy_sync::{Cohort, SyncError};

    fn live() -> Live {
        Rc::new(RefCell::new(LiveCohorts {
            generation: Some(7),
            busy: true,
            snapshot: Snapshot {
                cohorts: vec![Cohort {
                    id: "c".into(),
                    name: "Group".into(),
                    watchers: vec![],
                    students: vec![],
                }],
                ..Snapshot::default()
            },
            ..LiveCohorts::default()
        }))
    }

    fn archive_request() -> Request {
        let day = werdy_core::WerdyDay::new(2026, 11, 30).unwrap();
        let note = werdy_core::DayNote::new("Rest", werdy_core::ExcuseCredit::None, day).unwrap();
        let mut ops = WatcherOps::new().unwrap();
        Request::ArchiveNote("student".into(), Box::new(ops.note(day, note).unwrap()))
    }

    fn save_note_request() -> Request {
        let Request::ArchiveNote(_, operation) = archive_request() else {
            panic!("archive request changed shape");
        };
        Request::SaveDeedNote {
            student: "student".into(),
            operation,
            expected_cursor: 3,
            edit: false,
        }
    }

    fn draft() -> crate::cohort::live::SupportNoteDraft {
        draft_for("student")
    }

    fn draft_for(student: &str) -> crate::cohort::live::SupportNoteDraft {
        crate::cohort::live::SupportNoteDraft {
            student: student.into(),
            day: werdy_core::WerdyDay::new(2026, 11, 30).unwrap(),
            original: None,
            text: "Travelled".into(),
            credit: werdy_core::ExcuseCredit::Half,
            deeds: vec![werdy_core::DeedId(4)],
        }
    }

    #[test]
    fn cursor_conflict_keeps_supports_typed_note_draft() {
        let live = live();
        let request = save_note_request();
        live.borrow_mut().pending = Some(request.clone());
        live.borrow_mut().keep_note_draft(draft());

        assert!(!receive(&live, 7, &request, Err(SyncError::Http(409))));
        assert_eq!(live.borrow().note_draft("student"), Some(&draft()));
        assert_eq!(live.borrow().error, Some("support-note-refresh"));

        // The refresh that follows does not drop the draft either.
        live.borrow_mut().busy = true;
        assert!(!receive(
            &live,
            7,
            &Request::Load,
            Ok(sharing::Reply::Cohort(Reply::Loaded(Snapshot::default())))
        ));
        assert_eq!(live.borrow().note_draft("student"), Some(&draft()));
    }

    #[test]
    fn a_saved_note_clears_only_that_students_draft() {
        let live = live();
        let request = save_note_request();
        live.borrow_mut().pending = Some(request.clone());
        live.borrow_mut().keep_note_draft(draft());
        live.borrow_mut().keep_note_draft(draft_for("other"));

        assert!(receive(
            &live,
            7,
            &request,
            Ok(sharing::Reply::Cohort(Reply::Changed))
        ));
        assert!(live.borrow().note_draft("student").is_none());
        assert_eq!(live.borrow().note_draft("other"), Some(&draft_for("other")));
    }

    #[test]
    fn transient_archive_failure_keeps_the_exact_request_for_retry() {
        let live = live();
        let request = archive_request();
        live.borrow_mut().pending = Some(request.clone());

        assert!(!receive(&live, 7, &request, Err(SyncError::Http(503))));
        assert!(live.borrow().pending.as_ref() == Some(&request));
        assert!(receive(
            &live,
            7,
            &request,
            Ok(sharing::Reply::Cohort(Reply::Changed))
        ));
        assert!(live.borrow().pending.is_none());
    }

    #[test]
    fn stale_archive_releases_the_request_and_prompts_a_refresh() {
        let live = live();
        let request = archive_request();
        live.borrow_mut().pending = Some(request.clone());

        assert!(!receive(&live, 7, &request, Err(SyncError::Http(409))));
        assert!(live.borrow().pending.is_none());
        assert_eq!(live.borrow().error, Some("support-note-refresh"));
        assert_eq!(live.borrow().snapshot.cohorts[0].id, "c");
    }

    #[test]
    fn successful_redemption_requests_reload_before_showing_support() {
        let live = live();
        live.borrow_mut().snapshot = Snapshot::default();
        let request = Request::Redeem("ABCDEFGHJK".into());
        assert!(receive(
            &live,
            7,
            &request,
            Ok(sharing::Reply::Cohort(Reply::Changed))
        ));
        assert!(live.borrow().joined);
        assert!(!live.borrow().busy);
        assert!(live.borrow().snapshot.cohorts.is_empty());
        let loaded = Snapshot {
            cohorts: vec![Cohort {
                id: "new".into(),
                name: "Joined".into(),
                watchers: vec![],
                students: vec![],
            }],
            ..Snapshot::default()
        };
        assert!(!receive(
            &live,
            7,
            &Request::Load,
            Ok(sharing::Reply::Cohort(Reply::Loaded(loaded)))
        ));
        assert_eq!(live.borrow().snapshot.cohorts[0].id, "new");
    }

    /// Lists that depend on cohort data wait until a load has answered.
    #[test]
    fn cohort_data_counts_as_loaded_only_after_a_load_reply() {
        let live = live();
        assert!(!live.borrow().loaded);
        receive(
            &live,
            7,
            &Request::Load,
            Ok(sharing::Reply::Cohort(Reply::Loaded(Snapshot::default()))),
        );
        assert!(live.borrow().loaded);
        receive(&live, 7, &Request::Load, Err(SyncError::Http(401)));
        assert!(!live.borrow().loaded);
        live.borrow_mut().loaded = true;
        live.borrow_mut().set_generation(Some(8));
        assert!(!live.borrow().loaded);
    }

    #[test]
    fn failed_push_keeps_same_operation_for_retry() {
        let live = live();
        let mut ops = WatcherOps::new().unwrap();
        let id = ops.new_deed_key().unwrap();
        let pending = ops
            .edit_rule(
                &id,
                werdy_core::WerdyDay::from_unix_days(1).unwrap(),
                werdy_core::DeedRule {
                    schedule: werdy_core::Schedule::EveryDay,
                    target: None,
                    category: werdy_core::CategoryKey::new("other"),
                    slot: werdy_core::SlotKey::new("any_time"),
                },
            )
            .unwrap();
        let request = Request::Push(
            crate::cohort::DeedScope::Student("s".into()),
            vec![pending.clone()],
        );
        live.borrow_mut().pending = Some(request.clone());
        assert!(!receive(&live, 7, &request, Err(SyncError::Http(503))));
        assert_eq!(live.borrow().error, Some("support-error"));
        let Some(Request::Push(_, batch)) = live.borrow().pending.clone() else {
            panic!("missing retry")
        };
        assert_eq!(batch, vec![pending]);
        assert_eq!(live.borrow().snapshot.cohorts.len(), 1);
    }

    #[test]
    fn rejected_edit_releases_the_queue_for_other_actions() {
        for (request, error) in [
            (
                Request::Push(crate::cohort::DeedScope::Student("student".into()), vec![]),
                SyncError::Http(409),
            ),
            (
                Request::Push(crate::cohort::DeedScope::Student("student".into()), vec![]),
                SyncError::Invalid("bad input".into()),
            ),
            (Request::Invite("c".into()), SyncError::CohortFull),
            (Request::Redeem("bad".into()), SyncError::Http(400)),
        ] {
            let live = live();
            live.borrow_mut().pending = Some(request.clone());
            assert!(!receive(&live, 7, &request, Err(error)));
            assert!(live.borrow().pending.is_none());
            assert!(!live.borrow().busy);
        }
    }

    #[test]
    fn failed_refresh_keeps_the_roster_until_a_successful_refresh() {
        let live = live();
        let request = Request::Load;
        live.borrow_mut().pending = Some(request.clone());

        assert!(!receive(&live, 7, &request, Err(SyncError::Http(503))));
        assert_eq!(live.borrow().snapshot.cohorts[0].id, "c");
        assert_eq!(live.borrow().error, Some("support-refresh-failed"));
        assert!(live.borrow().pending.is_none());

        assert!(!receive(
            &live,
            7,
            &request,
            Ok(sharing::Reply::Cohort(Reply::Loaded(Snapshot::default()))),
        ));
        assert!(live.borrow().snapshot.cohorts.is_empty());
        assert!(live.borrow().error.is_none());
    }

    #[test]
    fn lost_access_clears_cached_cohorts() {
        for status in [401, 403] {
            let live = live();
            let request = Request::Load;
            assert!(!receive(&live, 7, &request, Err(SyncError::Http(status))));
            assert!(live.borrow().snapshot.cohorts.is_empty());
            assert!(!live.borrow().busy);
        }
    }

    #[test]
    fn account_change_hides_old_cohorts_and_discards_the_cached_invite() {
        for generation in [None, Some(8)] {
            let live = live();
            {
                let mut current = live.borrow_mut();
                current.invite = Some((
                    "c".into(),
                    werdy_sync::CohortInvite {
                        code: "ABCDEFGHJK".into(),
                        expires_at: 1,
                    },
                ));
                current.pending = Some(Request::Invite("c".into()));
                current
                    .snapshot
                    .records
                    .insert("student".into(), werdy_store::OwnerData::default());

                assert!(current.is_current(Some(7)));
                assert!(!current.is_current(generation));
                assert!(current.set_generation(generation));
                assert!(current.invite.is_none());
                assert!(current.pending.is_none());
                assert!(current.snapshot.cohorts.is_empty());
                assert!(current.snapshot.records.is_empty());
                assert!(!current.busy);
            }

            let old_reply = crate::account::cohort::Reply::Invite(werdy_sync::CohortInvite {
                code: "ABCDEFGHJK".into(),
                expires_at: 1,
            });
            assert!(!receive(
                &live,
                7,
                &Request::Invite("c".into()),
                Ok(sharing::Reply::Cohort(old_reply)),
            ));
            assert!(live.borrow().invite.is_none());
        }
    }

    #[test]
    fn reply_from_previous_account_cannot_replace_current_snapshot() {
        let live = live();
        live.borrow_mut().generation = Some(8);
        assert!(!receive(
            &live,
            7,
            &Request::Load,
            Ok(sharing::Reply::Cohort(Reply::Loaded(Snapshot::default())))
        ));
        assert_eq!(live.borrow().snapshot.cohorts[0].id, "c");
        assert!(live.borrow().busy);
    }

    #[test]
    fn invite_expiry_uses_utc_and_refuses_unrepresentable_dates() {
        assert_eq!(
            crate::account::runtime::display_time(0).as_deref(),
            Some("1970-01-01 00:00 UTC")
        );
        assert_eq!(crate::account::runtime::display_time(u64::MAX), None);
    }
}

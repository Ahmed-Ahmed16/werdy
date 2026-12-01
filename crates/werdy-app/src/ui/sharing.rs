use super::context::{Actions, use_i18n};
use super::icons::{LineIcon, line};
use crate::account::{
    runtime::{AccountHandle, AccountView},
    sharing::{Reply, Request, WatchAccess},
};
use crate::state::{AppState, Screen};
use dioxus::prelude::*;
use std::{rc::Rc, time::Duration};
use werdy_store::{MemoryStore, Store};
use werdy_sync::{
    SentWatchRequest, SharePerson, SyncError, WATCH_REQUEST_LIMIT, WatchDirection, WatchRequest,
    WatchView, normalize_email,
};

#[derive(Clone, Copy, Default)]
pub struct ReadOnly(pub bool);
pub fn read_only() -> bool {
    try_consume_context::<ReadOnly>().is_some_and(|value| value.0)
}

#[derive(Clone, Default)]
pub struct Sharing {
    pub(super) watchers: Vec<SharePerson>,
    pub(super) watched: Vec<SharePerson>,
    /// Email requests only: the old request cards and prompt read these.
    incoming: Vec<WatchRequest>,
    prompt_dismissed: bool,
    outgoing: Vec<SentWatchRequest>,
    /// Every request, including those made with a personal code. The
    /// Support tab reads these.
    pub all_incoming: Vec<WatchRequest>,
    pub all_outgoing: Vec<SentWatchRequest>,
    request_email: String,
    pub(super) request_sent: bool,
    /// An accepted link may add a student or a co mentor. The Support tab
    /// reloads cohort data and clears this once that load has started.
    pub cohort_reload_due: bool,
    /// A request by personal code went out; the Follow sheet says so.
    pub code_sent: bool,
    /// Loading or renewing the personal code failed; the sheet offers Retry.
    pub code_failed: bool,
    /// The caller's personal code, once loaded. Shown on the share sheet.
    pub personal_code: Option<werdy_sync::PersonalCode>,
    /// The code was loaded since the share sheet last opened. It may have
    /// been renewed on another device, so each opening asks again.
    code_fresh: bool,
    pub selected: Option<SharePerson>,
    view: Option<WatchView>,
    pub(super) busy: bool,
    pub(super) error: Option<&'static str>,
    /// The request whose answer failed, with its own message. Kept apart
    /// from `error`, which sheets and other requests change.
    pub(super) failed_request: Option<(String, &'static str)>,
    generation: Option<u64>,
    pub deleting: bool,
    pub delete_error: Option<&'static str>,
}

impl Sharing {
    pub(super) fn card_error(&self, request_id: &str) -> Option<&'static str> {
        self.failed_request
            .as_ref()
            .filter(|(id, _)| id == request_id)
            .map(|(_, key)| *key)
    }

    /// The error for the page. A failed answer already shows on its card,
    /// so the same message is not repeated; any other error still shows.
    pub(super) fn page_error(&self) -> Option<&'static str> {
        self.error
            .filter(|error| !matches!(self.failed_request, Some((_, key)) if key == *error))
    }

    fn start_request(&mut self, request: &Request) {
        self.busy = true;
        self.error = None;
        // A request that is gone keeps its note through the list reload
        // that follows, so the note shows and stays if the reload fails.
        let gone = matches!(&self.failed_request, Some((_, "support-request-gone")));
        if !(gone && matches!(request, Request::Lists)) {
            self.failed_request = None;
        }
        // A send clears its last note. The list reload that follows every
        // successful send must not, or the note would vanish at once.
        if matches!(
            request,
            Request::FollowByCode(..) | Request::SendWatchRequest(..)
        ) {
            self.code_sent = false;
            self.request_sent = false;
        }
    }

    fn prompt_visible(&self) -> bool {
        !self.prompt_dismissed && !self.incoming.is_empty()
    }

    /// The sheet shows its cards only once the prompt is gone, so one request
    /// never appears twice on screen.
    fn cards_visible(&self, view: ReadOnly) -> bool {
        !view.0 && !self.incoming.is_empty() && !self.prompt_visible()
    }

    fn dismiss_prompt(&mut self) {
        self.prompt_dismissed = true;
    }

    /// A Support sheet opened: drop notes and errors from before, and let a
    /// code that failed to load be asked for again.
    pub fn sheet_opened(&mut self) {
        self.error = None;
        self.request_sent = false;
        self.code_sent = false;
        self.code_failed = false;
        self.code_fresh = false;
    }

    /// Whether the share sheet should ask for the personal code now.
    pub fn code_wanted(&self) -> bool {
        !self.code_fresh && !self.busy && !self.code_failed
    }

    pub fn reset_account(&mut self, generation: Option<u64>) {
        // A new sign in shows waiting requests again, so Later is forgotten here.
        *self = Self {
            generation,
            ..Self::default()
        };
    }

    fn send_request(&mut self, direction: WatchDirection, access: WatchAccess) -> Option<Request> {
        self.request_sent = false;
        match normalize_email(&self.request_email) {
            Ok(email) => Some(Request::SendWatchRequest(email, direction, access)),
            Err(_) => {
                self.error = Some("sharing-email-invalid");
                None
            }
        }
    }

    /// A sharing request and account deletion both refresh the session, so
    /// neither may start while the other runs.
    fn idle(&self) -> bool {
        !self.busy && !self.deleting
    }

    fn receive(&mut self, request: &Request, result: Result<Reply, SyncError>) -> bool {
        self.busy = false;
        match result {
            Ok(Reply::Cohort(_) | Reply::Flags(_)) => {}
            #[cfg(target_os = "android")]
            Ok(Reply::DeviceToken(_)) => {}
            Ok(Reply::Lists(watchers, watched, incoming, outgoing)) => {
                self.watchers = watchers;
                self.watched = watched;
                self.incoming = incoming
                    .iter()
                    .filter(|request| request.role.is_none())
                    .cloned()
                    .collect();
                self.outgoing = outgoing
                    .iter()
                    .filter(|request| request.role.is_none())
                    .cloned()
                    .collect();
                // A card's note goes when its request is no longer listed.
                if let Some((id, _)) = &self.failed_request
                    && !incoming.iter().any(|request| &request.id == id)
                {
                    self.failed_request = None;
                }
                self.all_incoming = incoming;
                self.all_outgoing = outgoing;
            }
            Ok(Reply::MyCode(code)) => {
                self.personal_code = Some(code);
                self.code_fresh = true;
                self.code_failed = false;
            }
            Ok(Reply::View(view)) => self.view = Some(*view),
            Ok(Reply::Changed) => {
                if matches!(
                    request,
                    Request::Accept(..) | Request::Answer(..) | Request::Decline(_)
                ) {
                    self.failed_request = None;
                }
                if matches!(request, Request::FollowByCode(..)) {
                    self.code_sent = true;
                }
                // A new student, co mentor or cohort Support candidate.
                if matches!(
                    request,
                    Request::Answer(..)
                        | Request::Accept(_, WatchAccess::Cohort)
                        | Request::LeaveCohort(_)
                ) {
                    self.cohort_reload_due = true;
                }
                if matches!(request, Request::SendWatchRequest(..)) {
                    self.request_email.clear();
                    self.request_sent = true;
                }
                if let Request::Leave(id) = request {
                    self.watched.retain(|person| &person.id != id);
                }
                if let Request::Revoke(id) = request {
                    self.watchers.retain(|person| &person.id != id);
                }
                return true;
            }
            Err(SyncError::Http(403)) if matches!(request, Request::Read(..)) => {
                if let Request::Read(id, _) = request {
                    self.watched.retain(|person| &person.id != id);
                }
                self.selected = None;
                self.view = None;
                self.error = Some("sharing-revoked");
            }
            Err(SyncError::WatchRequestLimit)
                if matches!(
                    request,
                    Request::SendWatchRequest(..) | Request::FollowByCode(..)
                ) =>
            {
                self.error = Some("sharing-request-limit");
            }
            // The server refused: a wrong code, a request already waiting, or
            // too many wrong tries. Network and session errors fall through.
            Err(SyncError::Invalid(_) | SyncError::Http(400))
                if matches!(request, Request::FollowByCode(..)) =>
            {
                self.error = Some("support-code-error");
            }
            // The request was cancelled, expired or answered elsewhere. Reload
            // the lists so its card leaves.
            Err(SyncError::Invalid(reason))
                if reason == "share request refused"
                    && matches!(
                        request,
                        Request::Accept(..) | Request::Answer(..) | Request::Decline(_)
                    ) =>
            {
                if let Request::Accept(id, _) | Request::Answer(id, ..) | Request::Decline(id) =
                    request
                {
                    self.failed_request = Some((id.clone(), "support-request-gone"));
                }
                return true;
            }
            // The server can not apply this answer, for example a student
            // already in a cohort. Retrying will not help.
            Err(SyncError::Invalid(_) | SyncError::Http(400))
                if matches!(request, Request::Answer(..)) =>
            {
                if let Request::Answer(id, ..) = request {
                    self.failed_request = Some((id.clone(), "support-answer-refused"));
                }
                self.error = Some("support-answer-refused");
            }
            Err(_)
                if matches!(
                    request,
                    Request::SendWatchRequest(..)
                        | Request::Accept(..)
                        | Request::Answer(..)
                        | Request::Decline(_)
                        | Request::Cancel(_)
                        | Request::LeaveCohort(_)
                ) =>
            {
                if let Request::Accept(id, _) | Request::Answer(id, ..) | Request::Decline(id) =
                    request
                {
                    self.failed_request = Some((id.clone(), "sharing-request-error"));
                }
                // A mentor may have moved me meanwhile; show my cohort as it is.
                if matches!(request, Request::LeaveCohort(_)) {
                    self.cohort_reload_due = true;
                }
                self.error = Some("sharing-request-error");
            }
            Err(_) => {
                if matches!(request, Request::MyCode | Request::RenewCode) {
                    self.code_failed = true;
                }
                self.error = Some("sharing-error");
            }
        }
        false
    }
}

fn request_consent_key(direction: WatchDirection) -> &'static str {
    match direction {
        WatchDirection::WatchMe => "sharing-request-consent",
        WatchDirection::WatchThem => "sharing-request-consent-watch-them",
    }
}

fn offered_cohort_choice(request: &WatchRequest) -> Option<(&'static str, &'static str)> {
    request.cohort_consent.then_some(match request.direction {
        WatchDirection::WatchMe => ("sharing-cohort-mentor-info", "sharing-cohort-accept-mentor"),
        WatchDirection::WatchThem => (
            "sharing-cohort-student-info",
            "sharing-cohort-accept-student",
        ),
    })
}

fn sent_direction_key(direction: WatchDirection) -> &'static str {
    match direction {
        WatchDirection::WatchMe => "sharing-request-sent-watch-me",
        WatchDirection::WatchThem => "sharing-request-sent-watch-them",
    }
}

pub fn use_sharing() -> Signal<Sharing> {
    let mut sharing = use_signal(Sharing::default);
    use_context_provider(|| sharing);
    let account = use_context::<AccountHandle>();
    use_future(move || {
        let account = account.0.clone();
        async move {
            loop {
                let generation = {
                    let account = account.account.borrow();
                    account.session.as_ref().map(|_| account.generation)
                };
                if sharing.peek().generation != generation {
                    sharing.write().reset_account(generation);
                    if generation.is_some() {
                        run(sharing, account.clone(), Request::Lists);
                    }
                }
                crate::account::runtime::sleep(Duration::from_secs(1)).await;
            }
        }
    });
    sharing
}

pub(super) struct Flight(pub(super) Rc<crate::account::AccountStore>, pub(super) u64);
impl Drop for Flight {
    fn drop(&mut self) {
        let mut account = self.0.account.borrow_mut();
        if account.generation == self.1 {
            account.sharing_busy = false;
        }
    }
}

pub(super) fn run(
    mut sharing: Signal<Sharing>,
    store: Rc<crate::account::AccountStore>,
    request: Request,
) {
    if !sharing.peek().idle() {
        return;
    }
    sharing.write().start_request(&request);
    let generation = store.account.borrow().generation;
    // Settings unmounts when the watched screen opens. Keep its request alive
    // in the root scope; account generation still rejects replies after sign out.
    dioxus::dioxus_core::spawn_forever(async move {
        if !wait_for_sync(&store, generation).await {
            return;
        }
        store.account.borrow_mut().sharing_busy = true;
        let _flight = Flight(store.clone(), generation);
        let result = crate::account::sharing::execute(&store, &request, generation).await;
        if store.account.borrow().generation != generation {
            return;
        }
        let sync = syncs_after(&request) && result.is_ok();
        let reload = sharing.write().receive(&request, result);
        if sync {
            store.sync_now();
        }
        if reload {
            drop(_flight);
            run(sharing, store, Request::Lists);
        }
    });
}

/// Requests after which this device pulls at once. Leaving the cohort unlocks
/// its deeds on the server; the sheet should not wait for the next sync.
fn syncs_after(request: &Request) -> bool {
    matches!(request, Request::LeaveCohort(_))
}

/// Serializes token refresh with owner sync. No borrow crosses an await.
/// Returns false when the account changed while waiting.
pub(super) async fn wait_for_sync(store: &crate::account::AccountStore, generation: u64) -> bool {
    loop {
        if store.account.borrow().generation != generation {
            return false;
        }
        if !store.account.borrow().schedule.is_running() && !store.account.borrow().sharing_busy {
            return true;
        }
        crate::account::runtime::sleep(Duration::from_millis(100)).await;
    }
}

/// Deletes the server account under the same guard as sharing requests. The
/// state lives in the root sharing signal, so leaving Settings cannot drop it.
pub fn delete_account(
    mut sharing: Signal<Sharing>,
    state: Signal<AppState>,
    store: Rc<crate::account::AccountStore>,
    mut status: Signal<AccountView>,
) {
    if !sharing.peek().idle() {
        return;
    }
    sharing.write().deleting = true;
    sharing.write().delete_error = None;
    let generation = store.account.borrow().generation;
    dioxus::dioxus_core::spawn_forever(async move {
        if !wait_for_sync(&store, generation).await {
            return;
        }
        store.account.borrow_mut().sharing_busy = true;
        let flight = Flight(store.clone(), generation);
        let result = crate::account::sharing::execute(&store, &Request::DeleteAccount, generation)
            .await
            .map(|_| ());
        drop(flight);
        if store.account.borrow().generation != generation {
            return;
        }
        let records = state.peek().data.clone();
        let settled = store.settle_delete(result, &records, generation);
        let next = crate::account::runtime::view(&store);
        if !next.signed_in {
            sharing.write().reset_account(None);
        }
        status.set(next);
        match settled {
            Ok(()) => {
                #[cfg(target_arch = "wasm32")]
                {
                    let cleanup =
                        crate::platform::web_reminders::forget_after_account_delete(&store);
                    let timeout = gloo_timers::future::TimeoutFuture::new(10_000);
                    futures_util::pin_mut!(cleanup, timeout);
                    match futures_util::future::select(cleanup, timeout).await {
                        futures_util::future::Either::Left((Err(error), _)) => {
                            warn!("Push reminder removal failed: {error}");
                        }
                        futures_util::future::Either::Right(_) => {
                            warn!("Push reminder removal timed out after 10 seconds");
                        }
                        futures_util::future::Either::Left((Ok(()), _)) => {}
                    }
                }
            }
            Err(key) => {
                let mut sharing = sharing.write();
                sharing.deleting = false;
                sharing.delete_error = Some(key);
            }
        }
    });
}

fn refresh_view(mut sharing: Signal<Sharing>, store: Rc<crate::account::AccountStore>) {
    let data = sharing.peek().clone();
    let Some(person) = data.selected else {
        return;
    };
    let view = data.view.map(Ok).unwrap_or_else(WatchView::new);
    match view {
        Ok(view) => run(sharing, store, Request::Read(person.id, Box::new(view))),
        Err(_) => sharing.write().error = Some("sharing-error"),
    }
}

#[component]
/// The "Their Google email" field and send buttons, shared by the sharing
/// section and first run. `watch_them` adds "Ask to watch them"; `standalone`
/// shows progress and send errors here, for screens without the section's own.
/// `support` is the Support card in settings: one email field and one send
/// button that asks for cohort Support, with the consent text under it.
pub fn WatchRequestForm(
    #[props(default)] watch_them: bool,
    #[props(default)] standalone: bool,
    #[props(default)] support: bool,
) -> Element {
    let i18n = use_i18n();
    let store = use_context::<AccountHandle>().0;
    let mut sharing = use_context::<Signal<Sharing>>();
    let (request_email, request_sent, busy, error) = {
        let request_state = sharing.read();
        (
            request_state.request_email.clone(),
            request_state.request_sent,
            request_state.busy,
            request_state.error,
        )
    };
    let send_error = error.filter(|key| {
        matches!(
            *key,
            "sharing-email-invalid"
                | "sharing-request-limit"
                | "sharing-request-error"
                | "sharing-error"
        )
    });
    let input_id = if standalone {
        "support-watch-email"
    } else {
        "watch-email"
    };
    let choices = [
        (
            WatchAccess::ReadOnly,
            "sharing-request-read-only",
            "sharing-request-send",
            "sharing-request-send-watch-them",
        ),
        (
            WatchAccess::Cohort,
            "sharing-cohort-title",
            "sharing-cohort-send-watch-me",
            "sharing-cohort-send-watch-them",
        ),
    ];
    if support {
        let store = store.clone();
        return rsx! {
            label { class: "cohort-support-label", r#for: input_id, {i18n.t("support-card-add")} }
            div { class: "cohort-support-form",
                input { id: input_id, class: "editor-input", r#type: "email", dir: "ltr", value: "{request_email}", disabled: busy,
                    oninput: move |event| {
                        let mut sharing = sharing.write();
                        sharing.request_email = event.value();
                        sharing.request_sent = false;
                    }
                }
                button { class: "primary-button", disabled: busy, onclick: move |_| {
                    let request = sharing.write().send_request(WatchDirection::WatchMe, WatchAccess::Cohort);
                    if let Some(request) = request { run(sharing, store.clone(), request); }
                }, {i18n.t("support-card-send")} }
            }
            p { class: "settings-hint", {i18n.t("sharing-cohort-consent")} }
            if request_sent { p {role:"status",{i18n.t("sharing-request-sent")}} }
            if busy { p {role:"status",{i18n.t("sharing-loading")}} }
            if let Some(error) = send_error {
                p {role:"alert",{i18n.t_with(error, &[("limit", fluent_bundle::FluentValue::from(WATCH_REQUEST_LIMIT))])}}
            }
        };
    }
    rsx! {
        label { r#for: input_id, {i18n.t("sharing-request-email")} }
        input { id: input_id, class: "editor-input", dir: "ltr", value: "{request_email}", disabled: busy,
            oninput:move |event| {
                let mut sharing = sharing.write();
                sharing.request_email = event.value();
                sharing.request_sent = false;
            }
        }
        for (access, title, watch_me_label, watch_them_label) in choices {
            fieldset { key: "{title}",
                legend { {i18n.t(title)} }
                if access == WatchAccess::Cohort {
                    p { class: "settings-hint", {i18n.t("sharing-cohort-consent")} }
                    p { class: "settings-hint", {i18n.t("sharing-cohort-crossing")} }
                }
                div { class: "settings-options",
                    button { class: "secondary-button", disabled: busy, onclick: {
                        let store = store.clone();
                        move |_| {
                            let request = sharing.write().send_request(WatchDirection::WatchMe, access);
                            if let Some(request) = request { run(sharing, store.clone(), request); }
                        }
                    }, {i18n.t(watch_me_label)} }
                    if watch_them {
                        button { class: "secondary-button", disabled: busy, onclick: {
                            let store = store.clone();
                            move |_| {
                                let request = sharing.write().send_request(WatchDirection::WatchThem, access);
                                if let Some(request) = request { run(sharing, store.clone(), request); }
                            }
                        }, {i18n.t(watch_them_label)} }
                    }
                }
            }
        }
        if request_sent { p {role:"status",{i18n.t("sharing-request-sent")}} }
        if standalone {
            if busy { p {role:"status",{i18n.t("sharing-loading")}} }
            if let Some(error) = send_error {
                p {role:"alert",{i18n.t_with(error, &[("limit", fluent_bundle::FluentValue::from(WATCH_REQUEST_LIMIT))])}}
            }
        }
    }
}

#[component]
pub fn WatchRequestCard(
    request: WatchRequest,
    #[props(default)] on_later: Option<EventHandler>,
) -> Element {
    let i18n = use_i18n();
    let sharing = use_context::<Signal<Sharing>>();
    let store = use_context::<AccountHandle>().0;
    let disabled = !sharing.read().idle();
    let cohort_choice = offered_cohort_choice(&request);
    rsx! {
        section { class: "settings-card watch-request-card", role: "region", aria_label: i18n.t("sharing-requests-region"),
            p { {i18n.t_with(request_consent_key(request.direction), &[("email", fluent_bundle::FluentValue::from(request.email.unwrap_or_else(||i18n.t("account-email-unknown"))))])} }
            if let Some((info, _)) = cohort_choice {
                p { class: "settings-hint", {i18n.t(info)} }
            }
            div { class: "settings-options",
                button { class: "secondary-button", disabled, onclick: {
                    let store = store.clone();
                    let id = request.id.clone();
                    move |_| run(sharing, store.clone(), Request::Accept(id.clone(), WatchAccess::ReadOnly))
                }, {i18n.t("sharing-request-accept")} }
                if let Some((_, label)) = cohort_choice {
                    button { class: "secondary-button", disabled, onclick: {
                        let store = store.clone();
                        let id = request.id.clone();
                        move |_| run(sharing, store.clone(), Request::Accept(id.clone(), WatchAccess::Cohort))
                    }, {i18n.t(label)} }
                }
                button { class: "secondary-button", disabled, onclick: {let id=request.id.clone();move |_|run(sharing,store.clone(),Request::Decline(id.clone()))}, {i18n.t("sharing-request-decline")} }
                if let Some(on_later) = on_later {
                    button { class: "secondary-button", onclick: move |_| on_later.call(()), {i18n.t("sharing-request-later")} }
                }
            }
            if let Some(error) = sharing.read().card_error(&request.id) {
                p { role: "alert", {i18n.t_with(error, &[("limit", fluent_bundle::FluentValue::from(WATCH_REQUEST_LIMIT))])} }
            }
        }
    }
}

#[component]
pub fn WatchRequestPrompt() -> Element {
    let i18n = use_i18n();
    let mut sharing = use_context::<Signal<Sharing>>();
    let requests = sharing.read();
    if !requests.prompt_visible() {
        return rsx! {};
    }
    rsx! {
        section { class: "settings-card watch-request-prompt", role: "region", aria_label: i18n.t("sharing-requests-region"),
            h2 { {i18n.t("sharing-requests")} }
            for request in requests.incoming.clone() {
                WatchRequestCard { key: "{request.id}", request, on_later: move |_| sharing.write().dismiss_prompt() }
            }
        }
    }
}

#[component]
pub fn SheetWatchRequests() -> Element {
    let sharing = use_context::<Signal<Sharing>>();
    let requests = sharing.read();
    if !requests.cards_visible(ReadOnly(read_only())) {
        return rsx! {};
    }
    rsx! {
        for request in requests.incoming.clone() {
            WatchRequestCard { key: "{request.id}", request }
        }
    }
}

#[component]
pub fn SharingSection() -> Element {
    let i18n = use_i18n();
    let status = use_context::<Signal<AccountView>>();
    let handle = use_context::<AccountHandle>();
    let mut sharing = use_context::<Signal<Sharing>>();
    let mut confirm = use_signal(|| None::<String>);
    if !handle.0.enabled {
        return rsx! {};
    }
    let data = sharing.read().clone();
    let store = handle.0;
    rsx! {
        section { class: "settings-card",
            h2 { class: "card-title", LineIcon { path: line::SHARE } {i18n.t("sharing-title")} }
            if !status.read().signed_in { p { {i18n.t("sharing-signin")} } }
            else {
                p { {i18n.t("sharing-purpose")} }
                // Personal codes replaced share codes: yours is on the
                // Support tab, whose links the Follow sheet understands.
                h3 { {i18n.t("sharing-watchers")} }
                for person in data.watchers {
                    div {key:"{person.id}",
                        span {dir:"auto",{person.email.unwrap_or_else(||i18n.t("account-email-unknown"))}}
                        if confirm().as_deref()==Some(&person.id) {
                            p {{i18n.t("sharing-confirm")}}
                            button {class:"danger-button",disabled:data.busy,onclick:{let store=store.clone();let id=person.id.clone();move |_| {run(sharing,store.clone(),Request::Revoke(id.clone()));confirm.set(None);}}, {i18n.t("sharing-revoke")} }
                            button {class:"secondary-button",onclick:move |_| confirm.set(None),{i18n.t("note-cancel")} }
                        } else { button {class:"secondary-button",disabled:data.busy,onclick:move |_| confirm.set(Some(person.id.clone())),{i18n.t("sharing-revoke")} } }
                    }
                }
                // Codes now go through the Follow sheet on the Support tab.
                WatchRequestForm { watch_them: true }
                if !data.outgoing.is_empty() {
                    h3 {{i18n.t("sharing-waiting")}}
                    for request in data.outgoing {
                        div { key:"{request.id}",
                            p { span {dir:"auto",{request.email}} }
                            p {{i18n.t(sent_direction_key(request.direction))}}
                            p {{i18n.t_with("sharing-request-until", &[("date", fluent_bundle::FluentValue::from(crate::account::runtime::display_time(request.expires_at).unwrap_or_default()))])}}
                            button {class:"secondary-button",disabled:data.busy,onclick:{let store=store.clone();let id=request.id.clone();move |_|run(sharing,store.clone(),Request::Cancel(id.clone()))},{i18n.t("sharing-request-cancel")}}
                        }
                    }
                }
                h3 {{i18n.t("sharing-requests")}}
                for request in data.incoming {
                    WatchRequestCard { key: "{request.id}", request }
                }
                h3 {{i18n.t("sharing-watched")}}
                for person in data.watched {
                    div {key:"{person.id}",
                        button {class:"secondary-button",disabled:data.busy,onclick:{let store=store.clone();let person=person.clone(); move |_| {
                            match WatchView::new() {
                                Ok(view)=>{sharing.write().selected=Some(person.clone());sharing.write().view=None;run(sharing,store.clone(),Request::Read(person.id.clone(),Box::new(view)));}
                                Err(_)=>sharing.write().error=Some("sharing-error"),
                            }
                        }},{person.email.clone().unwrap_or_else(||i18n.t("account-email-unknown"))}}
                        button {class:"secondary-button",disabled:data.busy,onclick:{let store=store.clone();move |_|run(sharing,store.clone(),Request::Leave(person.id.clone()))},{i18n.t("sharing-leave")}}
                    }
                }
                button {class:"secondary-button",disabled:data.busy,onclick:move |_|run(sharing,store.clone(),Request::Lists),{i18n.t("sharing-refresh")}}
            }
            if data.busy {p {role:"status",{i18n.t("sharing-loading")}}}
            if let Some(error)=data.error {p {role:"alert",{i18n.t_with(error, &[("limit", fluent_bundle::FluentValue::from(WATCH_REQUEST_LIMIT))])}}}
        }
    }
}

/// Opens a followed person's records full screen (`WatchedScreen`).
pub(super) fn open_record(
    mut sharing: Signal<Sharing>,
    store: Rc<crate::account::AccountStore>,
    person: SharePerson,
) {
    match WatchView::new() {
        Ok(view) => {
            sharing.write().selected = Some(person.clone());
            sharing.write().view = None;
            run(sharing, store, Request::Read(person.id, Box::new(view)));
        }
        Err(_) => sharing.write().error = Some("sharing-error"),
    }
}

/// Link a watcher opens to get the code filled in (#90).
pub fn share_link(code: &str) -> String {
    format!("{}?share={code}", crate::account::config::APP_URL)
}

/// The `share` code from an address query, or None when it is missing or
/// could not be a share code.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn share_from_query(query: &str) -> Option<String> {
    let code = query
        .trim_start_matches('?')
        .split('&')
        .find_map(|part| part.strip_prefix("share="))?
        .to_ascii_uppercase();
    (!code.is_empty() && code.len() <= 32 && code.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then_some(code)
}

/// The share code in this page's address, on the web.
pub fn shared_code() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.location().search().ok())
            .and_then(|query| share_from_query(&query))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// The address query without its `share` part, keeping every other part.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn query_without_share(query: &str) -> String {
    let kept: Vec<&str> = query
        .trim_start_matches('?')
        .split('&')
        .filter(|part| !part.is_empty() && !part.starts_with("share="))
        .collect();
    if kept.is_empty() {
        String::new()
    } else {
        format!("?{}", kept.join("&"))
    }
}

/// Removes the share code from the address once the Follow sheet used it,
/// so coming back to Support later does not open it again. Other query
/// parts and the hash stay.
pub fn forget_shared_code() {
    #[cfg(target_arch = "wasm32")]
    if shared_code().is_some()
        && let Some(window) = web_sys::window()
        && let Ok(path) = window.location().pathname()
        && let Ok(query) = window.location().search()
        && let Ok(hash) = window.location().hash()
        && let Ok(history) = window.history()
    {
        let address = format!("{path}{}{hash}", query_without_share(&query));
        let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&address));
    }
}

/// The share link as an SVG QR. Colours come from CSS through currentColor.
pub fn share_qr(link: &str) -> Option<String> {
    use qrcode::render::svg;
    let code = qrcode::QrCode::new(link.as_bytes()).ok()?;
    Some(
        code.render::<svg::Color>()
            .min_dimensions(176, 176)
            .dark_color(svg::Color("currentColor"))
            .light_color(svg::Color("transparent"))
            .build(),
    )
}

pub(super) async fn copy_code(code: String) -> bool {
    let mut eval = document::eval(
        r#"const code=await dioxus.recv(); try {
        if(navigator.clipboard) {await navigator.clipboard.writeText(code); dioxus.send(true);}
        else {const field=document.createElement('textarea');field.value=code;document.body.appendChild(field);
        field.select();const ok=document.execCommand('copy');field.remove();dioxus.send(ok);}
    } catch (_) {dioxus.send(false);} "#,
    );
    if eval.send(code).is_err() {
        return false;
    }
    eval.recv::<bool>().await.unwrap_or(false)
}

#[component]
pub fn WatchedScreen() -> Element {
    let i18n = use_i18n();
    let own = use_context::<Signal<AppState>>();
    let theme = match own.read().data.settings.theme {
        werdy_store::Theme::System => "system",
        werdy_store::Theme::Light => "light",
        werdy_store::Theme::Dark => "dark",
    };
    let mut sharing = use_context::<Signal<Sharing>>();
    let handle = use_context::<AccountHandle>();
    let data = sharing.read().clone();
    let polling_store = handle.0.clone();
    use_future(move || {
        let store = polling_store.clone();
        async move {
            loop {
                crate::account::runtime::sleep(Duration::from_secs(30)).await;
                refresh_view(sharing, store.clone());
            }
        }
    });
    rsx! {
        div {class:"werdy-root",dir:i18n.language.dir(),lang:i18n.language.code(),"data-theme":theme,
        main {class:"page-content",
            div {class:"demo-banner",role:"note",
                span { {i18n.t("sharing-readonly")} " " {data.selected.and_then(|p|p.email).unwrap_or_default()} }
                button {class:"secondary-button",onclick:move |_|{sharing.write().selected=None;sharing.write().view=None;},{i18n.t("sharing-back")}}
                button {class:"secondary-button",disabled:data.busy,onclick:move |_|{
                    refresh_view(sharing,handle.0.clone());
                },{i18n.t("sharing-refresh")}}
            }
            p {{i18n.t("sharing-day-boundary")}}
            if let Some(error)=data.error {p {role:"alert",{i18n.t(error)}}}
            if let Some(view)=data.view {
                if let Ok(today)=crate::platform::today() {
                    div {"data-cursor": view.cursor(),
                        ReadOnlyRecords {records: view.records().clone(), today, language:i18n.language.code().to_owned()}
                    }
                } else {p {role:"alert",{i18n.t("app-date-failed")}}}
            } else {p {role:"status",{i18n.t("sharing-loading")}}}
        }
        }
    }
}

#[component]
pub(super) fn ReadOnlyRecords(
    records: werdy_store::OwnerData,
    language: String,
    today: werdy_core::WerdyDay,
) -> Element {
    let memory = use_hook(|| Rc::new(MemoryStore::default()));
    let mut state =
        use_signal(|| AppState::start(memory.as_ref(), today, crate::starter::slot_order()));
    let store = use_signal(|| {
        let store: Rc<dyn Store> = memory;
        store
    });
    use_context_provider(|| state);
    use_context_provider(|| Actions::read_only(state, store));
    use_context_provider(|| ReadOnly(true));
    super::sheet::provide_fold_choices(today);
    use_effect(use_reactive(
        (&records, &language, &today),
        move |(mut records, language, today)| {
            records.settings.language = language;
            let mut state = state.write();
            state.data = records;
            state.update_today(today);
            state.welcome_visible = false;
        },
    ));
    let i18n = use_i18n();
    let notes = {
        let state = state.read();
        state
            .data
            .deed_notes
            .iter()
            .filter(|note| note.day() == state.viewing)
            .map(|note| {
                (
                    note.clone(),
                    super::note::covered_deed_names(note, &state.data, &i18n),
                )
            })
            .collect::<Vec<_>>()
    };
    rsx! {
        div {
            button {class:"secondary-button",onclick:move |_|state.write().show_screen(Screen::Sheet),{i18n.t("nav-sheet")}}
            button {class:"secondary-button",onclick:move |_|state.write().show_screen(Screen::Reports),{i18n.t("nav-reports")}}
            if state.read().screen==Screen::Reports {super::reports::ReportsScreen {}}
            else {
                super::header::DayHeader {}
                super::summary::TodayCard {}
                if let Some(note)=state.read().viewing_note() {
                    p {dir:"auto",{note.text()}}
                    p {{i18n.t(super::note::credit_key(note.credit()))}}
                }
                for (note, covered_deeds) in notes {
                    super::note::DeedNoteDetails { key: "{note.id().0}", note, covered_deeds }
                }
                super::sheet::Sheet {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The old cards only know email requests; a request made with a
    /// personal code carries a role and would read as a plain "wants to watch
    /// you" there. The Support tab reads every request.
    #[test]
    fn lists_keep_role_requests_for_the_support_tab_only() {
        let request = |id: &str, role| WatchRequest {
            id: id.into(),
            email: None,
            direction: WatchDirection::WatchThem,
            created_at: 1,
            cohort_consent: false,
            role,
            cohort_id: None,
            cohort_name: None,
        };
        let sent = |id: &str, role| werdy_sync::SentWatchRequest {
            id: id.into(),
            email: "a@b.test".into(),
            direction: WatchDirection::WatchThem,
            created_at: 1,
            expires_at: 2,
            role,
            cohort_id: None,
            cohort_name: None,
        };
        let mut sharing = Sharing::default();
        sharing.receive(
            &Request::Lists,
            Ok(Reply::Lists(
                Vec::new(),
                Vec::new(),
                vec![
                    request("email", None),
                    request("code", Some(werdy_sync::LinkRole::Student)),
                ],
                vec![
                    sent("email", None),
                    sent("code", Some(werdy_sync::LinkRole::Unknown)),
                ],
            )),
        );
        let ids = |list: &[WatchRequest]| list.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&sharing.incoming), ["email"]);
        assert_eq!(ids(&sharing.all_incoming), ["email", "code"]);
        assert_eq!(sharing.outgoing.len(), 1);
        assert_eq!(sharing.all_outgoing.len(), 2);
    }

    #[test]
    fn only_a_refused_code_says_check_the_code() {
        let code_request =
            Request::FollowByCode("K7Q2M9XA3P".into(), werdy_sync::LinkRole::View, None);
        let mut sharing = Sharing::default();
        sharing.receive(&code_request, Err(SyncError::Http(503)));
        assert_eq!(sharing.error, Some("sharing-error"));
        let mut sharing = Sharing::default();
        sharing.receive(
            &code_request,
            Err(SyncError::Invalid("share request refused".into())),
        );
        assert_eq!(sharing.error, Some("support-code-error"));
    }

    #[test]
    fn a_new_send_clears_the_last_sent_note_but_a_list_reload_does_not() {
        let mut sharing = Sharing {
            code_sent: true,
            request_sent: true,
            ..Sharing::default()
        };
        // Every successful send reloads the lists right after; the note stays.
        sharing.start_request(&Request::Lists);
        assert!(sharing.code_sent && sharing.request_sent);
        sharing.start_request(&Request::FollowByCode(
            "K7Q2M9XA3P".into(),
            werdy_sync::LinkRole::View,
            None,
        ));
        assert!(!sharing.code_sent && !sharing.request_sent);
    }

    #[test]
    fn forgetting_the_share_code_keeps_the_rest_of_the_address() {
        assert_eq!(query_without_share("?share=K7Q2M9XA3P"), "");
        assert_eq!(query_without_share("?demo&share=K7Q2M9XA3P"), "?demo");
        assert_eq!(
            query_without_share("?share=K7Q2M9XA3P&lang=ar&demo"),
            "?lang=ar&demo"
        );
        assert_eq!(query_without_share(""), "");
    }

    #[test]
    fn an_accepted_link_asks_for_fresh_cohort_data() {
        let mut sharing = Sharing::default();
        sharing.receive(&Request::Decline("r2".into()), Ok(Reply::Changed));
        assert!(!sharing.cohort_reload_due);
        sharing.receive(
            &Request::Answer("r1".into(), None, None),
            Ok(Reply::Changed),
        );
        assert!(sharing.cohort_reload_due);
        // Accepting a request for cohort Support makes a new candidate.
        let mut accepted = Sharing::default();
        accepted.receive(
            &Request::Accept("r3".into(), WatchAccess::Cohort),
            Ok(Reply::Changed),
        );
        assert!(accepted.cohort_reload_due);
        // A list reload does not clear it: only a started cohort load does.
        sharing.receive(
            &Request::Lists,
            Ok(Reply::Lists(Vec::new(), Vec::new(), Vec::new(), Vec::new())),
        );
        assert!(sharing.cohort_reload_due);
    }

    #[test]
    fn code_requests_and_answers_report_their_outcome() {
        let code_request =
            Request::FollowByCode("K7Q2M9XA3P".into(), werdy_sync::LinkRole::View, None);
        let mut sharing = Sharing::default();
        assert!(sharing.receive(&code_request, Ok(Reply::Changed)));
        assert!(sharing.code_sent);
        assert_eq!(sharing.error, None);

        let mut sharing = Sharing::default();
        sharing.receive(&code_request, Err(SyncError::Http(400)));
        assert_eq!(sharing.error, Some("support-code-error"));
        assert!(!sharing.code_sent);

        let mut sharing = Sharing::default();
        sharing.receive(&code_request, Err(SyncError::WatchRequestLimit));
        assert_eq!(sharing.error, Some("sharing-request-limit"));

        let mut sharing = Sharing::default();
        sharing.receive(
            &Request::Answer("r1".into(), None, None),
            Err(SyncError::Http(503)),
        );
        assert_eq!(sharing.card_error("r1"), Some("sharing-request-error"));
        assert_eq!(sharing.error, Some("sharing-request-error"));
    }

    /// A sheet opens clean: an old error or note from elsewhere does not show
    /// in it, and a code that failed to load is asked for again.
    #[test]
    fn opening_a_sheet_clears_old_notes_and_retries_the_code() {
        let mut sharing = Sharing {
            error: Some("sharing-error"),
            request_sent: true,
            code_sent: true,
            code_failed: true,
            ..Sharing::default()
        };
        sharing.sheet_opened();
        assert!(sharing.code_wanted());
        assert_eq!(sharing.error, None);
        assert!(!sharing.request_sent);
        assert!(!sharing.code_sent);
        assert!(!sharing.code_failed);
    }

    /// The server refuses an answer it can not apply (for example a student
    /// already in a cohort); retrying will not help, so the card says so.
    #[test]
    fn a_refused_answer_has_its_own_message_on_its_card() {
        let mut sharing = Sharing::default();
        let answer = Request::Answer(
            "r1".into(),
            Some(werdy_sync::LinkRole::Student),
            Some("c".into()),
        );
        sharing.receive(&answer, Err(SyncError::Http(400)));
        assert_eq!(sharing.card_error("r1"), Some("support-answer-refused"));
        assert_eq!(sharing.card_error("r2"), None);
        sharing.receive(&answer, Err(SyncError::Http(503)));
        assert_eq!(sharing.card_error("r1"), Some("sharing-request-error"));
    }

    /// Other notes and errors (a sheet opening, a bad email) do not change
    /// what a card says about its own failed answer.
    #[test]
    fn a_card_keeps_its_own_message() {
        let mut sharing = Sharing::default();
        let answer = Request::Answer("r1".into(), None, None);
        sharing.receive(&answer, Err(SyncError::Http(400)));
        sharing.sheet_opened();
        sharing.error = Some("sharing-email-invalid");
        assert_eq!(sharing.card_error("r1"), Some("support-answer-refused"));
    }

    /// A request cancelled, expired or answered elsewhere is gone: the card
    /// says so and the lists reload, so it leaves.
    #[test]
    fn a_request_that_is_gone_says_so_and_reloads() {
        let mut sharing = Sharing::default();
        let answer = Request::Answer("r1".into(), None, None);
        let reload = sharing.receive(
            &answer,
            Err(SyncError::Invalid("share request refused".into())),
        );
        assert!(reload);
        assert_eq!(sharing.card_error("r1"), Some("support-request-gone"));
        // The reload that follows keeps the note, so it shows while the
        // lists load and stays if the reload fails.
        sharing.start_request(&Request::Lists);
        assert_eq!(sharing.card_error("r1"), Some("support-request-gone"));
        sharing.receive(&Request::Lists, Err(SyncError::Http(503)));
        assert_eq!(sharing.card_error("r1"), Some("support-request-gone"));
    }

    #[test]
    fn a_gone_note_leaves_with_its_card() {
        let gone = || {
            let mut sharing = Sharing::default();
            sharing.receive(
                &Request::Accept("request".into(), WatchAccess::ReadOnly),
                Err(SyncError::Invalid("share request refused".into())),
            );
            sharing.start_request(&Request::Lists);
            sharing
        };
        // The card is still listed: the note stays with it.
        let mut listed = gone();
        listed.receive(
            &Request::Lists,
            Ok(Reply::Lists(
                vec![],
                vec![],
                vec![waiting_request()],
                vec![],
            )),
        );
        assert_eq!(listed.card_error("request"), Some("support-request-gone"));
        // A failed reload says so on the page, beside the card's own note.
        listed.start_request(&Request::Lists);
        listed.receive(&Request::Lists, Err(SyncError::Http(503)));
        assert_eq!(listed.page_error(), Some("sharing-error"));
        // The card left: the note goes too, so later errors show again.
        let mut left = gone();
        left.receive(
            &Request::Lists,
            Ok(Reply::Lists(vec![], vec![], vec![], vec![])),
        );
        assert_eq!(left.failed_request, None);
        left.start_request(&Request::Lists);
        left.receive(&Request::Lists, Err(SyncError::Http(503)));
        assert_eq!(left.failed_request, None);
        assert_eq!(left.page_error(), Some("sharing-error"));
    }

    #[test]
    fn a_failed_answer_shows_once_on_its_card() {
        let mut sharing = Sharing::default();
        sharing.receive(
            &Request::Decline("request".into()),
            Err(SyncError::Http(503)),
        );
        assert_eq!(sharing.card_error("request"), Some("sharing-request-error"));
        assert_eq!(sharing.page_error(), None);
    }

    #[test]
    fn only_leaving_the_cohort_syncs_at_once() {
        assert!(syncs_after(&Request::LeaveCohort("k".into())));
        assert!(!syncs_after(&Request::Lists));
        assert!(!syncs_after(&Request::Revoke("m".into())));
    }

    #[test]
    fn leaving_the_cohort_reloads_cohorts_and_lists() {
        let mut sharing = Sharing::default();
        assert!(sharing.receive(&Request::LeaveCohort("k".into()), Ok(Reply::Changed)));
        assert!(sharing.cohort_reload_due);
        let mut failed = Sharing::default();
        assert!(!failed.receive(&Request::LeaveCohort("k".into()), Err(SyncError::Http(503))));
        assert_eq!(failed.page_error(), Some("sharing-request-error"));
        // A mentor may have moved me meanwhile: reload, so the next confirm
        // names the cohort I am in now.
        assert!(failed.cohort_reload_due);
    }

    #[test]
    fn only_a_failed_code_load_marks_the_code_failed() {
        let mut sharing = Sharing::default();
        sharing.receive(&Request::Lists, Err(SyncError::Http(503)));
        assert!(!sharing.code_failed);
        sharing.receive(&Request::MyCode, Err(SyncError::Http(503)));
        assert!(sharing.code_failed);
        let code = werdy_sync::PersonalCode {
            code: "K7Q2M9XA3P".into(),
        };
        sharing.receive(&Request::MyCode, Ok(Reply::MyCode(code)));
        assert!(!sharing.code_failed);
    }

    #[test]
    fn a_personal_code_reply_is_kept_for_the_share_sheet() {
        let mut sharing = Sharing::default();
        let code = werdy_sync::PersonalCode {
            code: "K7Q2M9XA3P".into(),
        };
        sharing.receive(&Request::MyCode, Ok(Reply::MyCode(code.clone())));
        assert!(sharing.personal_code == Some(code));
        let renewed = werdy_sync::PersonalCode {
            code: "H4TW2R8NZE".into(),
        };
        sharing.receive(&Request::RenewCode, Ok(Reply::MyCode(renewed.clone())));
        assert!(sharing.personal_code == Some(renewed.clone()));
        assert!(!sharing.code_wanted());
        // The code may have been renewed on another device: opening the sheet
        // asks again and keeps showing the last code meanwhile.
        sharing.sheet_opened();
        assert!(sharing.code_wanted());
        assert!(sharing.personal_code == Some(renewed));
    }

    fn waiting_request() -> WatchRequest {
        WatchRequest {
            id: "request".into(),
            email: Some("sender@example.test".into()),
            direction: WatchDirection::WatchMe,
            cohort_consent: false,
            created_at: 1,
            role: None,
            cohort_id: None,
            cohort_name: None,
        }
    }

    #[test]
    fn accepting_cohort_access_requires_the_sender_to_offer_it() {
        for (direction, info, label) in [
            (
                WatchDirection::WatchMe,
                "sharing-cohort-mentor-info",
                "sharing-cohort-accept-mentor",
            ),
            (
                WatchDirection::WatchThem,
                "sharing-cohort-student-info",
                "sharing-cohort-accept-student",
            ),
        ] {
            let mut request = WatchRequest {
                direction,
                ..waiting_request()
            };
            assert_eq!(offered_cohort_choice(&request), None);
            request.cohort_consent = true;
            assert_eq!(offered_cohort_choice(&request), Some((info, label)));
        }
    }

    #[test]
    fn failed_answer_shows_error_only_on_its_own_card() {
        for request in [
            Request::Accept("request".into(), WatchAccess::ReadOnly),
            Request::Decline("request".into()),
        ] {
            let mut sharing = Sharing {
                incoming: vec![
                    waiting_request(),
                    WatchRequest {
                        id: "other".into(),
                        ..waiting_request()
                    },
                ],
                ..Sharing::default()
            };
            sharing.receive(&request, Err(SyncError::Http(503)));
            assert_eq!(sharing.card_error("request"), Some("sharing-request-error"));
            assert_eq!(sharing.card_error("other"), None);
            assert_eq!(sharing.error, Some("sharing-request-error"));
        }
    }

    #[test]
    fn unrelated_failures_do_not_show_card_errors() {
        for (request, error) in [
            (Request::Lists, "sharing-error"),
            (
                Request::SendWatchRequest(
                    "receiver@example.test".into(),
                    WatchDirection::WatchMe,
                    WatchAccess::ReadOnly,
                ),
                "sharing-request-error",
            ),
            (Request::Revoke("request".into()), "sharing-error"),
        ] {
            let mut sharing = Sharing::default();
            sharing.receive(&request, Err(SyncError::Http(503)));
            assert_eq!(sharing.card_error("request"), None);
            assert_eq!(sharing.card_error("other"), None);
            assert_eq!(sharing.error, Some(error));
        }
    }

    #[test]
    fn successful_answer_clears_previous_card_error() {
        for request in [
            Request::Accept("request".into(), WatchAccess::ReadOnly),
            Request::Decline("request".into()),
        ] {
            let mut sharing = Sharing::default();
            sharing.receive(
                &Request::Decline("request".into()),
                Err(SyncError::Http(503)),
            );
            assert_eq!(sharing.card_error("request"), Some("sharing-request-error"));
            assert!(sharing.receive(&request, Ok(Reply::Changed)));
            assert_eq!(sharing.card_error("request"), None);
        }
    }

    #[test]
    fn starting_new_request_clears_previous_card_and_section_errors() {
        let mut sharing = Sharing::default();
        sharing.receive(
            &Request::Decline("request".into()),
            Err(SyncError::Http(503)),
        );
        sharing.start_request(&Request::Lists);
        assert_eq!(sharing.card_error("request"), None);
        assert_eq!(sharing.error, None);
        assert!(!sharing.idle());
        sharing.receive(&Request::Lists, Err(SyncError::Http(503)));
        assert_eq!(sharing.card_error("request"), None);
        assert_eq!(sharing.error, Some("sharing-error"));
    }

    #[test]
    fn incoming_lists_show_prompt_and_own_sheet_cards() {
        let mut sharing = Sharing::default();
        assert!(!sharing.prompt_visible());
        assert!(!sharing.cards_visible(ReadOnly(false)));
        sharing.receive(
            &Request::Lists,
            Ok(Reply::Lists(
                vec![],
                vec![],
                vec![waiting_request()],
                vec![],
            )),
        );
        assert!(sharing.prompt_visible());
        assert!(!sharing.cards_visible(ReadOnly(false)));
        sharing.dismiss_prompt();
        assert!(sharing.cards_visible(ReadOnly(false)));
        assert!(!sharing.cards_visible(ReadOnly(true)));
    }

    #[test]
    fn later_hides_prompt_until_the_next_sign_in_but_keeps_sheet_cards() {
        let mut sharing = Sharing {
            incoming: vec![waiting_request()],
            ..Sharing::default()
        };
        sharing.dismiss_prompt();
        sharing.receive(
            &Request::Lists,
            Ok(Reply::Lists(
                vec![],
                vec![],
                vec![waiting_request()],
                vec![],
            )),
        );
        assert!(!sharing.prompt_visible());
        assert!(sharing.cards_visible(ReadOnly(false)));
        sharing.reset_account(Some(2));
        sharing.receive(
            &Request::Lists,
            Ok(Reply::Lists(
                vec![],
                vec![],
                vec![waiting_request()],
                vec![],
            )),
        );
        assert!(sharing.prompt_visible());
        assert!(!sharing.cards_visible(ReadOnly(false)));
    }

    #[test]
    fn answering_last_request_hides_prompt_and_cards_after_refresh() {
        for request in [
            Request::Accept("request".into(), WatchAccess::ReadOnly),
            Request::Decline("request".into()),
        ] {
            let mut sharing = Sharing {
                incoming: vec![waiting_request()],
                ..Sharing::default()
            };
            assert!(sharing.receive(&request, Ok(Reply::Changed)));
            assert!(sharing.prompt_visible());
            sharing.receive(
                &Request::Lists,
                Ok(Reply::Lists(vec![], vec![], vec![], vec![])),
            );
            assert!(!sharing.prompt_visible());
            assert!(!sharing.cards_visible(ReadOnly(false)));
        }
    }

    #[test]
    fn answering_one_request_keeps_the_others_visible() {
        let remaining = WatchRequest {
            id: "remaining".into(),
            direction: WatchDirection::WatchThem,
            ..waiting_request()
        };
        let mut sharing = Sharing {
            incoming: vec![waiting_request(), remaining.clone()],
            ..Sharing::default()
        };
        assert!(sharing.receive(
            &Request::Accept("request".into(), WatchAccess::ReadOnly),
            Ok(Reply::Changed)
        ));
        sharing.receive(
            &Request::Lists,
            Ok(Reply::Lists(
                vec![],
                vec![],
                vec![remaining.clone()],
                vec![],
            )),
        );
        assert_eq!(sharing.incoming, vec![remaining]);
        assert!(sharing.prompt_visible());
        sharing.dismiss_prompt();
        assert!(sharing.cards_visible(ReadOnly(false)));
    }

    #[test]
    fn send_and_cancel_refresh_waiting_requests() {
        let mut sharing = Sharing::default();
        let sent = werdy_sync::SentWatchRequest {
            id: "request".into(),
            email: "receiver@example.test".into(),
            direction: WatchDirection::WatchMe,
            created_at: 1,
            expires_at: 2592000001,
            role: None,
            cohort_id: None,
            cohort_name: None,
        };
        assert!(sharing.receive(
            &Request::SendWatchRequest(sent.email.clone(), sent.direction, WatchAccess::ReadOnly),
            Ok(Reply::Changed)
        ));
        sharing.receive(
            &Request::Lists,
            Ok(Reply::Lists(vec![], vec![], vec![], vec![sent.clone()])),
        );
        assert_eq!(sharing.outgoing, vec![sent.clone()]);
        assert!(sharing.receive(&Request::Cancel(sent.id), Ok(Reply::Changed)));
        sharing.receive(
            &Request::Lists,
            Ok(Reply::Lists(vec![], vec![], vec![], vec![])),
        );
        assert!(sharing.outgoing.is_empty());
    }

    #[test]
    fn request_limit_keeps_typed_email_and_shows_specific_message() {
        let mut sharing = Sharing {
            request_email: " Receiver@Example.test ".into(),
            ..Sharing::default()
        };
        let request = sharing
            .send_request(WatchDirection::WatchThem, WatchAccess::ReadOnly)
            .unwrap();
        assert!(!sharing.receive(&request, Err(SyncError::WatchRequestLimit)));
        assert_eq!(sharing.error, Some("sharing-request-limit"));
        assert_eq!(sharing.request_email, " Receiver@Example.test ");
        assert!(!sharing.request_sent);
        assert!(sharing.idle());
    }

    #[test]
    fn waiting_text_explains_direction_expiry_and_variable_limit() {
        use crate::i18n::{Language, Texts};
        use fluent_bundle::FluentValue;
        let texts = Texts::load();
        for (language, watch_me, watch_them, until, limit) in [
            (
                Language::English,
                "You asked them to support you",
                "You asked to support them",
                "Until DATE",
                "You have 4 requests waiting. Cancel one to send another.",
            ),
            (
                Language::Arabic,
                "طلبت منهم دعمك",
                "طلبت أن تدعمهم",
                "حتى DATE",
                "لديك 4 طلبات بانتظار الرد. ألغِ أحدها لإرسال طلب آخر.",
            ),
        ] {
            for (key, args, expected) in [
                (
                    sent_direction_key(WatchDirection::WatchMe),
                    vec![],
                    watch_me,
                ),
                (
                    sent_direction_key(WatchDirection::WatchThem),
                    vec![],
                    watch_them,
                ),
                (
                    "sharing-request-until",
                    vec![("date", FluentValue::from("DATE"))],
                    until,
                ),
                (
                    "sharing-request-limit",
                    vec![("limit", FluentValue::from(4))],
                    limit,
                ),
            ] {
                assert_eq!(
                    texts
                        .get(language, key, &args)
                        .replace(['\u{2068}', '\u{2069}'], ""),
                    expected
                );
            }
        }
    }

    #[test]
    fn accepting_either_direction_refreshes_the_matching_people_list() {
        for direction in [WatchDirection::WatchMe, WatchDirection::WatchThem] {
            let mut sharing = Sharing::default();
            let request = werdy_sync::WatchRequest {
                id: "request".into(),
                email: Some("owner@example.test".into()),
                direction,
                cohort_consent: false,
                created_at: 1,
                role: None,
                cohort_id: None,
                cohort_name: None,
            };
            sharing.receive(
                &Request::Lists,
                Ok(Reply::Lists(vec![], vec![], vec![request], vec![])),
            );
            assert!(sharing.receive(
                &Request::Accept("request".into(), WatchAccess::ReadOnly),
                Ok(Reply::Changed)
            ));
            let person = SharePerson {
                id: "person".into(),
                email: Some("person@example.test".into()),
                created_at: 2,
            };
            let (watchers, watched) = match direction {
                WatchDirection::WatchMe => (vec![], vec![person]),
                WatchDirection::WatchThem => (vec![person], vec![]),
            };
            sharing.receive(
                &Request::Lists,
                Ok(Reply::Lists(
                    watchers.clone(),
                    watched.clone(),
                    vec![],
                    vec![],
                )),
            );
            assert!(sharing.incoming.is_empty());
            assert_eq!(sharing.watchers, watchers);
            assert_eq!(sharing.watched, watched);
        }
    }

    #[test]
    fn failed_send_keeps_email_for_retry_and_success_clears_it() {
        for (direction, access) in [
            (WatchDirection::WatchMe, WatchAccess::ReadOnly),
            (WatchDirection::WatchThem, WatchAccess::ReadOnly),
            (WatchDirection::WatchMe, WatchAccess::Cohort),
            (WatchDirection::WatchThem, WatchAccess::Cohort),
        ] {
            let mut sharing = Sharing {
                request_email: " A@B ".into(),
                ..Sharing::default()
            };
            let request = sharing.send_request(direction, access).unwrap();
            assert!(
                matches!(&request, Request::SendWatchRequest(email, sent_direction, sent_access) if email == "a@b" && *sent_direction == direction && *sent_access == access)
            );
            sharing.receive(&request, Err(SyncError::Http(503)));
            assert_eq!(sharing.request_email, " A@B ");
            assert_eq!(sharing.error, Some("sharing-request-error"));
            assert!(sharing.idle());
            assert!(sharing.send_request(direction, access).is_some());
            assert!(sharing.receive(&request, Ok(Reply::Changed)));
            assert!(sharing.request_email.is_empty());
            assert!(sharing.request_sent);
            sharing.request_email = "bad".into();
            assert!(sharing.send_request(direction, access).is_none());
            assert_eq!(sharing.error, Some("sharing-email-invalid"));
        }
    }

    #[test]
    fn incoming_direction_explains_who_will_see_the_sheet() {
        assert_eq!(
            request_consent_key(WatchDirection::WatchMe),
            "sharing-request-consent"
        );
        assert_eq!(
            request_consent_key(WatchDirection::WatchThem),
            "sharing-request-consent-watch-them"
        );
    }

    #[test]
    fn share_link_carries_the_code_and_reads_back_from_the_address() {
        let link = share_link("ABCDEFGH23");
        assert_eq!(
            link,
            "https://ahmed-ahmed16.github.io/werdy/?share=ABCDEFGH23"
        );
        assert_eq!(
            share_from_query("?demo&share=abcdefgh23").as_deref(),
            Some("ABCDEFGH23")
        );
    }

    #[test]
    fn address_without_a_usable_code_fills_nothing() {
        assert_eq!(share_from_query(""), None);
        assert_eq!(share_from_query("?share="), None);
        assert_eq!(share_from_query("?share=AB%3Cscript"), None);
        assert_eq!(
            share_from_query(&format!("?share={}", "A".repeat(33))),
            None
        );
    }

    #[test]
    fn share_qr_takes_its_colours_from_css() {
        // The CSS frame sets qr-ink and qr-paper; fixed colours here would
        // break scanning in the dark theme.
        let svg = share_qr(&share_link("ABCDEFGH23")).expect("a short link fits in a QR");
        assert!(svg.contains("currentColor"));
        assert!(svg.contains("transparent"));
        assert!(!svg.contains("#000"));
    }
    #[test]
    fn revoked_access_drops_view_and_list_but_network_failure_allows_retry() -> Result<(), SyncError>
    {
        let person = SharePerson {
            id: "owner".into(),
            email: Some("owner@example.test".into()),
            created_at: 1,
        };
        let mut sharing = Sharing {
            watched: vec![person.clone()],
            selected: Some(person),
            view: Some(WatchView::new()?),
            busy: true,
            ..Sharing::default()
        };
        let request = Request::Read("owner".into(), Box::new(WatchView::new()?));
        assert!(!sharing.receive(&request, Err(SyncError::Backend("offline".into()))));
        assert!(sharing.view.is_some() && sharing.selected.is_some());
        assert!(!sharing.busy);
        assert!(!sharing.receive(&request, Err(SyncError::Http(403))));
        assert!(sharing.view.is_none() && sharing.selected.is_none() && sharing.watched.is_empty());
        assert_eq!(sharing.error, Some("sharing-revoked"));
        Ok(())
    }

    #[test]
    fn sharing_requests_and_account_deletion_never_overlap() {
        assert!(Sharing::default().idle());
        let busy = Sharing {
            busy: true,
            ..Sharing::default()
        };
        let deleting = Sharing {
            deleting: true,
            ..Sharing::default()
        };
        assert!(!busy.idle());
        assert!(!deleting.idle());
    }
}

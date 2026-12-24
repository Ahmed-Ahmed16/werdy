//! The Support tab: who follows me and whom I follow, one personal code, and
//! the requests in between (settings redesign, `docs/design/settings-redesign`).

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_sync::{LinkRole, SentWatchRequest, WatchDirection, WatchRequest};

use super::cohort::SupportUi;
use super::context::{use_actions, use_i18n};
use super::icons::{ChevronBack, ChevronForward, CrossIcon, LineIcon, PlusIcon, line};
use super::modal_sheet::ModalSheet;
use super::sharing::{Sharing, copy_code, open_record, run, share_link, share_qr, shared_code};
use crate::account::runtime::{AccountHandle, AccountView};
use crate::account::sharing::{Request, WatchAccess};
use crate::state::{Screen, SettingsPage};

/// The two halves of the Support tab, split by direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportTab {
    /// People who follow me, and requests waiting for my answer.
    FollowingMe,
    /// Cohorts I support and people whose records I read.
    IFollow,
}

/// Following me opens first while a request waits for my answer.
pub fn default_tab(waiting: usize) -> SupportTab {
    if waiting > 0 {
        SupportTab::FollowingMe
    } else {
        SupportTab::IFollow
    }
}

/// How one incoming request reads.
#[derive(Clone, Debug, PartialEq)]
pub struct IncomingText {
    /// Locale key of the sentence, with `$email` and maybe `$cohort`.
    pub title: &'static str,
    /// Locale key of the label: what the person can do once accepted.
    pub label: &'static str,
    pub cohort: Option<String>,
    /// True when accepting asks the reader to choose: an invite to follow
    /// someone, where the follower decides view or student.
    pub chooses: bool,
}

/// What an incoming request means, or None for a role this app does not know.
pub fn incoming_text(request: &WatchRequest) -> Option<IncomingText> {
    let text = |title, label, cohort: Option<String>, chooses| IncomingText {
        title,
        label,
        cohort,
        chooses,
    };
    let cohort = request.cohort_name.clone();
    match (request.role, request.direction) {
        (Some(LinkRole::View), _) => {
            Some(text("support-req-view", "support-label-view", None, false))
        }
        (Some(LinkRole::Student), _) => Some(text(
            "support-req-student",
            "support-label-cohort",
            cohort,
            false,
        )),
        (Some(LinkRole::CoMentor), _) => Some(text(
            "support-req-co-mentor",
            "support-label-co-mentor",
            cohort,
            false,
        )),
        (Some(LinkRole::Unknown), _) => None,
        // A student asked by email for cohort Support (older apps).
        (None, WatchDirection::WatchMe) if request.cohort_consent => Some(text(
            "support-req-ask-support",
            "support-label-support-them",
            None,
            false,
        )),
        (None, WatchDirection::WatchMe) => Some(text(
            "support-req-invite",
            "support-label-follow-them",
            None,
            true,
        )),
        (None, WatchDirection::WatchThem) if request.cohort_consent => Some(text(
            "support-req-cohort-email",
            "support-label-cohort-email",
            None,
            false,
        )),
        (None, WatchDirection::WatchThem) => {
            Some(text("support-req-view", "support-label-view", None, false))
        }
    }
}

/// True for an older email request asking for cohort Support, in either
/// direction. The person asked may still accept it as view only, as the old
/// cards allowed.
pub fn offers_consent_choice(request: &WatchRequest) -> bool {
    request.role.is_none() && request.cohort_consent
}

/// What Accept sends. `chooses` is true for a request that lets the reader
/// pick a cohort, `picked` is the one picked, and `cohorts` the cohorts the
/// reader runs now. The server makes a view link from an answer with no role,
/// so a request for cohort Support is accepted with its consent kept; the
/// mentor adds the student to a cohort later. A cohort a reload removed is
/// dropped, so the answer is not refused.
pub fn accept_action(
    request: &WatchRequest,
    chooses: bool,
    picked: Option<String>,
    cohorts: &[crate::cohort::CohortInfo],
) -> Request {
    let id = request.id.clone();
    if request.role.is_none()
        && request.cohort_consent
        && request.direction == WatchDirection::WatchMe
    {
        return Request::Accept(id, WatchAccess::Cohort);
    }
    if !chooses || cohorts.is_empty() {
        return Request::Answer(id, None, None);
    }
    match picked.filter(|id| cohorts.iter().any(|cohort| &cohort.id == id)) {
        Some(cohort) => Request::Answer(id, Some(LinkRole::Student), Some(cohort)),
        None => Request::Answer(id, Some(LinkRole::View), None),
    }
}

/// True for a request to make me a student when I am in a cohort already.
/// A student is in one cohort at a time, so the server refuses it.
pub fn already_in_cohort(request: &WatchRequest, in_a_cohort: bool) -> bool {
    in_a_cohort && request.role == Some(LinkRole::Student)
}

/// The code typed or pasted in the Follow sheet. A pasted share link gives
/// its code.
pub fn code_from_input(input: &str) -> String {
    let input = input.trim();
    input
        .split_once('?')
        .and_then(|(_, query)| {
            let query = query.split('#').next().unwrap_or(query);
            let query = query.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
            super::sharing::share_from_query(query)
        })
        .unwrap_or_else(|| input.to_owned())
}

/// Whether cohort data decides the answer: the reader picks one of their
/// cohorts, or is asked to join one and may be in a cohort already.
pub fn waits_for_cohorts(request: &WatchRequest, chooses: bool) -> bool {
    chooses || request.role == Some(LinkRole::Student)
}

/// Whether Accept on a request card can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcceptGate {
    Open,
    /// Cohort data is loading; Accept waits for it.
    Wait,
    /// Cohort data did not load; Accept waits and the card offers Reload.
    Reload,
}

/// When cohort data decides the answer (`waits`, see `waits_for_cohorts`),
/// Accept waits until it has loaded. Accepting without it would quietly make
/// a view only link, or ask for a second cohort the server refuses.
pub fn accept_gate(waits: bool, loaded: bool, busy: bool) -> AcceptGate {
    match (waits && !loaded, busy) {
        (false, _) => AcceptGate::Open,
        (true, true) => AcceptGate::Wait,
        (true, false) => AcceptGate::Reload,
    }
}

/// The number on the Support item: requests waiting for my answer.
pub fn waiting_count(incoming: &[WatchRequest]) -> usize {
    incoming
        .iter()
        .filter(|request| incoming_text(request).is_some())
        .count()
}

/// The tab where a request I sent waits: an invite to follow me under
/// Following me, a request to follow someone under I follow.
pub fn sent_tab(request: &SentWatchRequest) -> Option<SupportTab> {
    match (request.role, request.direction) {
        (Some(LinkRole::Unknown), _) => None,
        (None, WatchDirection::WatchMe) => Some(SupportTab::FollowingMe),
        _ => Some(SupportTab::IFollow),
    }
}

/// Locale key of the sentence for a request I sent.
pub fn sent_text(request: &SentWatchRequest) -> &'static str {
    match (request.role, request.direction) {
        (Some(LinkRole::Student), _) => "support-sent-student",
        (Some(LinkRole::CoMentor), _) => "support-sent-co-mentor",
        (None, WatchDirection::WatchMe) => "support-sent-invite",
        _ => "support-sent-view",
    }
}

/// The label under a person who follows me: cohort Support when they mentor
/// the cohort I am in, otherwise view only.
pub fn follower_label(
    id: &str,
    mentors: &[String],
    cohort: Option<&str>,
) -> (&'static str, Option<String>) {
    match cohort {
        Some(name) if mentors.iter().any(|mentor| mentor == id) => {
            ("support-label-cohort", Some(name.to_owned()))
        }
        _ => ("support-label-view", None),
    }
}

/// Locale key of the button that ends a follower's link, or None when I may
/// not end it: a cohort mentor stays until I leave the cohort (#300), the
/// mentor ends it, or the cohort does.
pub fn follower_end_key(label: &str) -> Option<&'static str> {
    (label == "support-label-view").then_some("support-remove")
}

/// Whether My cohort offers Leave: only for a signed in student, once cohort
/// data has loaded. The demo has a cohort but no account to leave it with.
pub fn leave_offered(signed_in: bool, cohorts_loaded: bool, my_cohort: Option<&str>) -> bool {
    signed_in && cohorts_loaded && my_cohort.is_some()
}

/// People whose records I read, without students of my cohorts: those are
/// on the cohort dashboard, and leaving their share would break the cohort.
pub fn people_i_read(
    watched: &[werdy_sync::SharePerson],
    my_students: &[String],
) -> Vec<werdy_sync::SharePerson> {
    watched
        .iter()
        .filter(|person| !my_students.contains(&person.id))
        .cloned()
        .collect()
}

/// What the Follow someone sheet offers. The cohort choices need a cohort.
pub fn follow_choices(runs_cohorts: bool) -> Vec<LinkRole> {
    if runs_cohorts {
        vec![LinkRole::View, LinkRole::Student, LinkRole::CoMentor]
    } else {
        vec![LinkRole::View]
    }
}

/// The role and cohort a follow request sends. A cohort reload may drop the
/// cohort picked, or every cohort, while the sheet is open: a gone cohort
/// falls back to the first, and with none left the request is view only.
pub fn follow_target(
    role: LinkRole,
    picked: Option<String>,
    cohorts: &[crate::cohort::CohortInfo],
) -> (LinkRole, Option<String>) {
    if role == LinkRole::View || !follow_choices(!cohorts.is_empty()).contains(&role) {
        return (LinkRole::View, None);
    }
    let cohort = picked
        .filter(|id| cohorts.iter().any(|cohort| &cohort.id == id))
        .or_else(|| cohorts.first().map(|cohort| cohort.id.clone()));
    (role, cohort)
}

/// Which sheet is open over the Support tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sheet {
    /// Share my code, or invite by email, so someone follows me.
    Share,
    /// Enter someone's code, or ask by email, to follow them.
    Follow,
}

/// The Support tab.
#[component]
pub fn SupportScreen() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let status = use_context::<Signal<AccountView>>();
    let handle = use_context::<AccountHandle>();
    let sharing = use_context::<Signal<Sharing>>();
    let cohorts = use_context::<super::cohort::CohortHandle>();
    let waiting = waiting_count(&sharing.read().all_incoming);
    // A share link opens the Follow sheet with the code filled in (#90). The
    // code then leaves the address, so the sheet opens only this once.
    let mut sheet = use_signal(move || {
        // Only with an account: the demo has no session to send a request.
        shared_code()
            .filter(|_| status.peek().signed_in)
            .map(|_| Sheet::Follow)
    });
    // Following the waiting requests until the person picks a tab: the lists
    // may arrive after the tab opened.
    let mut picked = use_signal(|| None::<SupportTab>);
    let tab = picked().unwrap_or_else(|| default_tab(waiting));
    // Once a request shows, stay on Following me: answering the last one must
    // not flip the tab away from the follower just added.
    use_effect(move || {
        let waiting = waiting_count(&sharing.read().all_incoming);
        if waiting > 0 && picked.peek().is_none() {
            picked.set(Some(SupportTab::FollowingMe));
        }
    });
    // New requests from others arrive only with a list load: load the lists
    // each time the tab opens, and offer Refresh.
    // Links made on someone else's device change cohort data too: reload it
    // when the tab opens, through the same retrying effect as above.
    // An effect, not a hook: a signal written during render renders again
    // every reader for nothing. It reads no signal, so it runs once.
    use_effect(move || {
        let mut sharing = sharing;
        sharing.write().cohort_reload_due = true;
    });
    // run() skips a request while another runs, so keep the list load due
    // until it has started.
    let lists_store = handle.0.clone();
    let mut lists_due = use_signal(|| true);
    use_effect(move || {
        let idle = !sharing.read().busy;
        if lists_due() && idle {
            lists_due.set(false);
            if lists_store.account.borrow().session.is_some() {
                run(sharing, lists_store.clone(), Request::Lists);
            }
        }
    });
    let refresh_store = handle.0.clone();
    // The demo has cohorts but no account: it shows the tabs, not sign in.
    let has_cohorts = cohorts.has_support();
    let mut close_sheet = move || {
        sheet.set(None);
        let mut sharing = sharing;
        sharing.write().error = None;
    };

    if !status.read().signed_in && !has_cohorts {
        return rsx! {
            section { class: "settings-screen",
                header { class: "settings-header", h1 { class: "day-title", {i18n.t("nav-support")} } }
                div { class: "settings-card support-signed-out",
                    span { class: "support-hero-icon", LineIcon { path: line::PEOPLE } }
                    h2 { class: "card-title", {i18n.t("support-signed-out-title")} }
                    p { class: "settings-help", {i18n.t("support-signed-out-text")} }
                    if handle.0.enabled {
                        button { class: "primary-button",
                            onclick: move |_| actions.view(|state| state.show_screen(Screen::SettingsPage(SettingsPage::Account))),
                            {i18n.t("support-sign-in")}
                        }
                    }
                }
            }
        };
    }

    rsx! {
        section { class: "settings-screen",
            header { class: "settings-header",
                h1 { class: "day-title", {i18n.t("nav-support")} }
                button { class: "secondary-button", disabled: sharing.read().busy,
                    onclick: {
                        let cohorts = cohorts.clone();
                        move |_| {
                            // The demo has cohorts but no session to list requests with.
                            if refresh_store.account.borrow().session.is_some() {
                                run(sharing, refresh_store.clone(), Request::Lists);
                            }
                            super::cohort_live::run(cohorts.clone(), crate::cohort::live::Request::Load);
                        }
                    },
                    {i18n.t("sharing-refresh")}
                }
            }
            div { class: "support-tabs", role: "group", aria_label: i18n.t("nav-support"),
                button { class: "support-tab", aria_pressed: tab == SupportTab::FollowingMe,
                    onclick: move |_| picked.set(Some(SupportTab::FollowingMe)),
                    {i18n.t("support-tab-following-me")}
                    if waiting > 0 { span { class: "support-count", {i18n.t_with("support-waiting-number", &[("count", FluentValue::from(waiting))])} } }
                }
                button { class: "support-tab", aria_pressed: tab == SupportTab::IFollow,
                    onclick: move |_| picked.set(Some(SupportTab::IFollow)),
                    {i18n.t("support-tab-i-follow")}
                }
            }
            super::cohort_live::LiveStatus {}
            if tab == SupportTab::FollowingMe {
                FollowingMe { on_add: move |_| sheet.set(Some(Sheet::Share)) }
            } else {
                IFollow { on_follow: move |_| sheet.set(Some(Sheet::Follow)) }
            }
            // While a sheet is open, the sheet shows the error instead; a
            // failed answer shows on its own card.
            if let (Some(error), None) = (sharing.read().page_error(), sheet()) {
                p { class: "editor-error", role: "alert", {i18n.t_with(error, &[("limit", FluentValue::from(werdy_sync::WATCH_REQUEST_LIMIT))])} }
            }
        }
        match sheet() {
            Some(Sheet::Share) => rsx! { ShareSheet { on_close: move |_| close_sheet() } },
            Some(Sheet::Follow) => rsx! { FollowSheet { on_close: move |_| close_sheet() } },
            None => rsx! {},
        }
    }
}

/// People who follow me, requests waiting for my answer, invites I sent.
#[component]
fn FollowingMe(on_add: EventHandler<()>) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<AccountHandle>();
    let sharing = use_context::<Signal<Sharing>>();
    let cohorts = use_context::<super::cohort::CohortHandle>();
    let mut confirm = use_signal(|| None::<String>);
    // Borrowed, not cloned: a watched sheet in the view can be large.
    let data = sharing.read();
    let my_cohort = cohorts.my_cohort();
    let my_cohort_id = cohorts.current_live().and_then(|live| {
        live.borrow()
            .snapshot
            .mine
            .as_ref()
            .map(|cohort| cohort.id.clone())
    });
    let mentors = cohorts.my_cohort_mentors();
    let labels_ready = cohorts.loaded();
    let signed_in = use_context::<Signal<AccountView>>().read().signed_in;
    let waiting: Vec<_> = data
        .all_incoming
        .iter()
        .filter(|request| incoming_text(request).is_some())
        .cloned()
        .collect();
    let sent: Vec<_> = data
        .all_outgoing
        .iter()
        .filter(|request| sent_tab(request) == Some(SupportTab::FollowingMe))
        .cloned()
        .collect();
    let store = handle.0.clone();

    rsx! {
        if !waiting.is_empty() {
            div { class: "settings-group",
                h2 { class: "settings-group-title", {i18n.t("support-waiting")} }
                for request in waiting { RequestCard { key: "{request.id}", request } }
            }
        }
        div { class: "settings-group",
            h2 { class: "settings-group-title", {i18n.t("support-followers")} }
            if data.watchers.is_empty() {
                p { class: "settings-help", {i18n.t("support-empty-following-me")} }
            } else {
                div { class: "settings-list",
                    for person in data.watchers.clone() {
                        {
                            let (label, cohort) = follower_label(&person.id, &mentors, my_cohort.as_deref());
                            let email = person.email.clone().unwrap_or_else(|| i18n.t("account-email-unknown"));
                            let id = person.id.clone();
                            let ask_id = person.id.clone();
                            let asking = confirm() == Some(person.id.clone());
                            // Until cohort data loads, a mentor could look like a
                            // plain follower: offer no end button yet.
                            let end = if labels_ready { follower_end_key(label) } else { None };
                            let pill = if cohort.is_some() { "support-pill support-pill-cohort" } else { "support-pill" };
                            let label_text = i18n.t_with(label, &[("cohort", FluentValue::from(cohort.as_deref().map(|name| i18n.cohort_name(name)).unwrap_or_default()))]);
                            let store = store.clone();
                            rsx! {
                                div { class: "support-person", key: "{person.id}",
                                    span { class: "support-avatar", aria_hidden: "true", {initial(&email)} }
                                    span { class: "settings-link-copy",
                                        strong { dir: "auto", "{email}" }
                                        span { class: pill, "{label_text}" }
                                    }
                                    if asking {
                                        button { class: "danger-button", disabled: data.busy,
                                            onclick: move |_| { confirm.set(None); run(sharing, store.clone(), Request::Revoke(id.clone())); },
                                            {i18n.t("support-confirm-end")}
                                        }
                                        button { class: "secondary-button", onclick: move |_| confirm.set(None), {i18n.t("support-keep")} }
                                    } else if let Some(end) = end {
                                        button { class: "secondary-button", disabled: data.busy,
                                            onclick: move |_| confirm.set(Some(ask_id.clone())),
                                            {i18n.t(end)}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if let (true, Some(name), Some(id)) = (
            leave_offered(signed_in, labels_ready, my_cohort.as_deref()),
            my_cohort.clone(),
            my_cohort_id,
        ) {
            MyCohortLeave { key: "{id}", id: id.clone(), name }
        }
        SentList { requests: sent }
        if use_context::<Signal<AccountView>>().read().signed_in {
        button { class: "primary-button support-add", onclick: move |_| on_add.call(()),
            PlusIcon {}
            {i18n.t("support-add-follower")}
        }
        }
    }
}

/// The cohort I am a student in, with Leave. Leaving ends the access of every
/// mentor of the cohort (#300), whether or not they show as a follower.
#[component]
fn MyCohortLeave(id: String, name: String) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<AccountHandle>();
    let sharing = use_context::<Signal<Sharing>>();
    let mut asking = use_signal(|| false);
    let busy = sharing.read().busy;
    let cohort = i18n.cohort_name(&name);
    let store = handle.0.clone();
    rsx! {
        div { class: "settings-group",
            h2 { class: "settings-group-title", {i18n.t("support-my-cohort")} }
            div { class: "settings-list",
                div { class: "support-person",
                    span { class: "settings-link-copy", strong { dir: "auto", "{cohort}" } }
                    if !asking() {
                        button { class: "secondary-button", disabled: busy,
                            onclick: move |_| asking.set(true),
                            {i18n.t("support-leave-cohort")}
                        }
                    }
                }
                if asking() {
                    p { class: "settings-help", role: "alert",
                        {i18n.t_with("support-leave-cohort-warning", &[("cohort", FluentValue::from(cohort.clone()))])}
                    }
                    div { class: "support-person",
                        button { class: "danger-button", disabled: busy,
                            onclick: move |_| { asking.set(false); run(sharing, store.clone(), Request::LeaveCohort(id.clone())); },
                            {i18n.t("support-confirm-leave-cohort")}
                        }
                        button { class: "secondary-button", onclick: move |_| asking.set(false), {i18n.t("support-keep")} }
                    }
                }
            }
        }
    }
}

/// Cohorts I support and people whose records I read.
#[component]
fn IFollow(on_follow: EventHandler<()>) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let handle = use_context::<AccountHandle>();
    let sharing = use_context::<Signal<Sharing>>();
    let cohorts = use_context::<super::cohort::CohortHandle>();
    let mut support_ui = use_context::<Signal<super::cohort::SupportUi>>();
    let mut confirm = use_signal(|| None::<String>);
    // Borrowed, not cloned: a watched sheet in the view can be large.
    let data = sharing.read();
    let runs = cohorts.cohorts();
    // None while cohort data loads: the list waits rather than showing my
    // own students as people I merely read.
    let my_students = cohorts.roster_ids();
    let read = my_students
        .as_ref()
        .map(|students| people_i_read(&data.watched, students));
    let sent: Vec<_> = data
        .all_outgoing
        .iter()
        .filter(|request| sent_tab(request) == Some(SupportTab::IFollow))
        .cloned()
        .collect();
    let store = handle.0.clone();

    rsx! {
        if !runs.is_empty() {
            div { class: "settings-group",
                h2 { class: "settings-group-title", {i18n.t("support-cohorts-i-run")} }
                div { class: "settings-list",
                    for cohort in runs {
                        button { class: "settings-link", key: "{cohort.id}",
                            onclick: move |_| {
                                support_ui.write().open_cohort(&cohort.id);
                                actions.view(|state| state.show_screen(Screen::SupportDashboard));
                            },
                            span { class: "settings-link-icon", LineIcon { path: line::PEOPLE } }
                            span { class: "settings-link-copy",
                                strong { {i18n.cohort_name(&cohort.name)} }
                                span { class: "settings-help", {i18n.t("support-open-dashboard")} }
                            }
                            ChevronForward {}
                        }
                    }
                }
            }
        }
        div { class: "settings-group",
            h2 { class: "settings-group-title", {i18n.t("support-people-i-read")} }
            if read.is_none() && cohorts.busy() {
                p { class: "settings-help", role: "status", {i18n.t("sharing-loading")} }
            } else if read.is_none() {
                // The cohort load failed or has not started: ask again.
                button { class: "secondary-button",
                    onclick: {
                        let cohorts = cohorts.clone();
                        move |_| super::cohort_live::run(cohorts.clone(), crate::cohort::live::Request::Load)
                    },
                    {i18n.t("support-reload")}
                }
            } else if read.as_ref().is_some_and(Vec::is_empty) {
                p { class: "settings-help", {i18n.t("support-empty-i-follow")} }
            } else {
                div { class: "settings-list",
                    for person in read.clone().unwrap_or_default() {
                        {
                            let email = person.email.clone().unwrap_or_else(|| i18n.t("account-email-unknown"));
                            let asking = confirm() == Some(person.id.clone());
                            let id = person.id.clone();
                            let ask_id = person.id.clone();
                            let open_store = store.clone();
                            let leave_store = store.clone();
                            let open_person = person.clone();
                            rsx! {
                                div { class: "support-person", key: "{person.id}",
                                    span { class: "support-avatar", aria_hidden: "true", {initial(&email)} }
                                    span { class: "settings-link-copy",
                                        strong { dir: "auto", "{email}" }
                                        span { class: "support-pill", {i18n.t("support-label-view")} }
                                    }
                                    if asking {
                                        button { class: "danger-button", disabled: data.busy,
                                            onclick: move |_| { confirm.set(None); run(sharing, leave_store.clone(), Request::Leave(id.clone())); },
                                            {i18n.t("support-confirm-end")}
                                        }
                                        button { class: "secondary-button", onclick: move |_| confirm.set(None), {i18n.t("support-keep")} }
                                    } else {
                                        button { class: "secondary-button", disabled: data.busy,
                                            onclick: move |_| open_record(sharing, open_store.clone(), open_person.clone()),
                                            {i18n.t("support-view-records")}
                                        }
                                        button { class: "secondary-button", disabled: data.busy,
                                            onclick: move |_| confirm.set(Some(ask_id.clone())),
                                            {i18n.t("support-stop-following")}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        SentList { requests: sent }
        if use_context::<Signal<AccountView>>().read().signed_in {
        button { class: "primary-button support-add", onclick: move |_| on_follow.call(()),
            PlusIcon {}
            {i18n.t("support-follow")}
        }
        }
    }
}

/// Requests I sent that wait for an answer, each with Cancel.
#[component]
fn SentList(requests: Vec<SentWatchRequest>) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<AccountHandle>();
    let sharing = use_context::<Signal<Sharing>>();
    let busy = sharing.read().busy;
    if requests.is_empty() {
        return rsx! {};
    }
    rsx! {
        div { class: "settings-group",
            h2 { class: "settings-group-title", {i18n.t("support-sent")} }
            div { class: "settings-list",
                for request in requests {
                    {
                        let store = handle.0.clone();
                        let id = request.id.clone();
                        let line_text = i18n.t_with(sent_text(&request), &[
                            ("email", FluentValue::from(request.email.clone())),
                            ("cohort", FluentValue::from(request.cohort_name.as_deref().map(|name| i18n.cohort_name(name)).unwrap_or_default())),
                        ]);
                        rsx! {
                            div { class: "support-person", key: "{request.id}",
                                span { class: "settings-link-copy", strong { "{line_text}" } }
                                button { class: "secondary-button", disabled: busy,
                                    onclick: move |_| run(sharing, store.clone(), Request::Cancel(id.clone())),
                                    {i18n.t("support-cancel-request")}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One request waiting for my answer, with Accept and Decline.
#[component]
fn RequestCard(request: WatchRequest) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<AccountHandle>();
    let sharing = use_context::<Signal<Sharing>>();
    let cohort_handle = use_context::<super::cohort::CohortHandle>();
    let cohorts = cohort_handle.cohorts();
    // For an invite to follow someone: None is view only, Some(id) makes
    // them a student of that cohort.
    let mut student_of = use_signal(|| None::<String>);
    let Some(text) = incoming_text(&request) else {
        return rsx! {};
    };
    let (failed, busy) = {
        let data = sharing.read();
        (data.card_error(&request.id), data.busy)
    };
    let email = request
        .email
        .clone()
        .unwrap_or_else(|| i18n.t("account-email-unknown"));
    let args = [
        ("email", FluentValue::from(email.clone())),
        (
            "cohort",
            FluentValue::from(
                text.cohort
                    .as_deref()
                    .map(|name| i18n.cohort_name(name))
                    .unwrap_or_default(),
            ),
        ),
    ];
    let title = i18n.t_with(text.title, &args);
    let label = i18n.t_with(text.label, &args);
    let help = i18n.t(&format!("{}-help", text.label));
    // These requests let the other person see these records.
    let sees_records = [
        "support-label-view",
        "support-label-cohort",
        "support-label-cohort-email",
    ]
    .contains(&text.label);
    let quran_note = sees_records && super::quran::switched_on();
    let pill = if text.cohort.is_some() {
        "support-pill support-pill-cohort"
    } else {
        "support-pill"
    };
    let accept_store = handle.0.clone();
    let decline_store = handle.0.clone();
    let accept_request = request.clone();
    let decline_id = request.id.clone();
    let choose = text.chooses && !cohorts.is_empty();
    let text_chooses = text.chooses;
    let blocked = already_in_cohort(&request, cohort_handle.my_cohort().is_some());
    let accept_cohorts = cohorts.clone();
    let consent_choice = offers_consent_choice(&request);
    let gate = accept_gate(
        waits_for_cohorts(&request, text.chooses),
        cohort_handle.loaded(),
        cohort_handle.busy(),
    );
    let reload_cohorts = cohort_handle.clone();
    let view_store = handle.0.clone();
    let view_id = request.id.clone();

    rsx! {
        div { class: "settings-card support-request",
            div { class: "support-request-head",
                span { class: "support-avatar", aria_hidden: "true", {initial(&email)} }
                span { class: "settings-link-copy",
                    strong { "{title}" }
                    span { class: pill, "{label}" }
                    span { class: "settings-help", "{help}" }
                    if quran_note {
                        span { class: "settings-help", {i18n.t("quran-sharing-note")} }
                    }
                }
            }
            if choose {
                label { class: "settings-help", r#for: "answer-{request.id}", {i18n.t("support-answer-as")} }
                select { id: "answer-{request.id}", class: "editor-input",
                    onchange: move |event| {
                        let value = event.value();
                        student_of.set((!value.is_empty()).then_some(value));
                    },
                    option { value: "", {i18n.t("support-label-view")} }
                    for cohort in cohorts {
                        option { key: "{cohort.id}", value: "{cohort.id}",
                            {i18n.t_with("support-label-cohort", &[("cohort", FluentValue::from(i18n.cohort_name(&cohort.name)))])}
                        }
                    }
                }
            }
            div { class: "support-actions",
                if !blocked {
                    button { class: "primary-button", disabled: busy || gate != AcceptGate::Open,
                        onclick: move |_| run(sharing, accept_store.clone(), accept_action(&accept_request, text_chooses, student_of(), &accept_cohorts)),
                        {i18n.t("support-accept")}
                    }
                }
                if consent_choice {
                    button { class: "secondary-button", disabled: busy,
                        onclick: move |_| run(sharing, view_store.clone(), Request::Accept(view_id.clone(), WatchAccess::ReadOnly)),
                        {i18n.t("support-accept-view-only")}
                    }
                }
                button { class: "secondary-button", disabled: busy,
                    onclick: move |_| run(sharing, decline_store.clone(), Request::Decline(decline_id.clone())),
                    {i18n.t("support-decline")}
                }
            }
            if gate == AcceptGate::Reload {
                p { class: "settings-help", {i18n.t("support-cohorts-unavailable")} }
                button { class: "secondary-button",
                    onclick: move |_| super::cohort_live::run(reload_cohorts.clone(), crate::cohort::live::Request::Load),
                    {i18n.t("support-reload")}
                }
            }
            if blocked { p { class: "settings-help", {i18n.t("support-already-in-cohort")} } }
            if let Some(error) = failed { p { class: "editor-error", role: "alert", {i18n.t(error)} } }
        }
    }
}

/// The first letter of a name or email, for the round avatar.
pub(super) fn initial(name: &str) -> String {
    name.chars()
        .next()
        .map(|letter| letter.to_uppercase().collect())
        .unwrap_or_default()
}

/// A sheet over the Support tab: a title, a close button, then its content.
#[component]
fn SheetFrame(title: String, on_close: EventHandler<()>, children: Element) -> Element {
    let i18n = use_i18n();
    rsx! {
        ModalSheet { class: "support-sheet", label: title.clone(), draft: true, on_close,
            div { class: "support-sheet-head",
                h2 { class: "card-title", "{title}" }
                button { class: "icon-button", aria_label: i18n.t("support-close"), onclick: move |_| on_close.call(()),
                    CrossIcon {}
                }
            }
            {children}
            if let Some(error) = use_context::<Signal<Sharing>>().read().error {
                p { class: "editor-error", role: "alert", {i18n.t_with(error, &[("limit", FluentValue::from(werdy_sync::WATCH_REQUEST_LIMIT))])} }
            }
        }
    }
}

/// My personal code with its QR, an email invite, and a way to renew the code.
#[component]
fn ShareSheet(on_close: EventHandler<()>) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<AccountHandle>();
    let sharing = use_context::<Signal<Sharing>>();
    let mut copied = use_signal(|| None::<bool>);
    let mut renewing = use_signal(|| false);
    let load_store = handle.0.clone();
    // An older error must not show here, and a code that failed to load
    // last time is asked for again. Declared before the loader, so it runs
    // first; it reads no signal, so it runs once.
    let mut opened = sharing;
    use_effect(move || opened.write().sheet_opened());
    // Ask for the code once per opening, when nothing else is running;
    // run() skips a request while another one is busy. The last code shows
    // meanwhile.
    use_effect(move || {
        let wanted = sharing.read().code_wanted();
        if wanted {
            run(sharing, load_store.clone(), Request::MyCode);
        }
    });
    // Borrowed, not cloned: a watched sheet in the view can be large.
    let data = sharing.read();
    let code = data.personal_code.clone().map(|code| code.code);
    let renew_store = handle.0.clone();

    rsx! {
        SheetFrame { title: i18n.t("support-add-follower"), on_close,
            div { class: "support-code-card",
                span { class: "settings-help", {i18n.t("support-my-code")} }
                if let Some(code) = code.clone() {
                    p { class: "share-code", dir: "ltr", {grouped(&code)} }
                    if let Some(svg) = share_qr(&share_link(&code)) {
                        div { class: "share-qr", role: "img", aria_label: i18n.t("sharing-qr"), dangerous_inner_html: svg }
                    }
                    button { class: "secondary-button",
                        onclick: move |_| {
                            let link = share_link(&code);
                            spawn(async move { copied.set(Some(copy_code(link).await)); });
                        },
                        {i18n.t("support-copy-link")}
                    }
                    if let Some(copied) = copied() {
                        p { role: "status", class: "settings-help", {i18n.t(if copied { "support-link-copied" } else { "sharing-copy-failed" })} }
                    }
                }
                // Loading the code failed: the code shown, if any, may be out
                // of date. Clearing the flag lets the loader above ask again.
                if data.code_failed && !data.busy {
                    button { class: "secondary-button",
                        onclick: move |_| { let mut sharing = sharing; let mut data = sharing.write(); data.code_failed = false; data.error = None; },
                        {i18n.t("support-reload")}
                    }
                } else if code.is_none() {
                    p { role: "status", class: "settings-help", {i18n.t("sharing-loading")} }
                }
            }
            p { class: "settings-help", {i18n.t("support-share-note")} }
            if super::quran::switched_on() {
                p { class: "settings-help", {i18n.t("quran-sharing-note")} }
            }
            p { class: "support-or", {i18n.t("support-or-email")} }
            EmailInvite { id: "support-invite-email", direction: WatchDirection::WatchMe }
            if renewing() {
                p { class: "settings-help", {i18n.t("support-new-code-note")} }
                div { class: "support-actions",
                    button { class: "danger-button", disabled: data.busy,
                        // The copied link stops working with the old code.
                        onclick: move |_| { renewing.set(false); copied.set(None); run(sharing, renew_store.clone(), Request::RenewCode); },
                        {i18n.t("support-new-code")}
                    }
                    button { class: "secondary-button", onclick: move |_| renewing.set(false), {i18n.t("support-keep")} }
                }
            } else {
                button { class: "secondary-button", onclick: move |_| renewing.set(true), {i18n.t("support-new-code")} }
            }
        }
    }
}

/// Enter someone's code and choose what to be for them, or ask by email.
#[component]
fn FollowSheet(on_close: EventHandler<()>) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<AccountHandle>();
    let mut sharing = use_context::<Signal<Sharing>>();
    let cohorts = use_context::<super::cohort::CohortHandle>().cohorts();
    let mut code = use_signal(|| shared_code().unwrap_or_default());
    // The link's code is now in the field: take it out of the address.
    use_effect(super::sharing::forget_shared_code);
    let mut role = use_signal(|| LinkRole::View);
    let first_cohort = cohorts.first().map(|cohort| cohort.id.clone());
    let mut cohort = use_signal(move || first_cohort);
    use_effect(move || sharing.write().sheet_opened());
    // Borrowed, not cloned: a watched sheet in the view can be large.
    let data = sharing.read();
    let choices = follow_choices(!cohorts.is_empty());
    let code_store = handle.0.clone();
    // What is still offered: the cohort list may change while the sheet is open.
    let (shown_role, shown_cohort) = follow_target(role(), cohort(), &cohorts);
    let needs_cohort = shown_role != LinkRole::View;
    let sent_cohort = shown_cohort.clone();

    rsx! {
        SheetFrame { title: i18n.t("support-follow-title"), on_close,
            label { class: "settings-help", r#for: "support-code", {i18n.t("support-code-label")} }
            input { id: "support-code", class: "editor-input", dir: "ltr", autocomplete: "off",
                value: "{code}", oninput: move |event| code.set(event.value()) }
            fieldset { class: "settings-row",
                legend { {i18n.t("support-what")} }
                for choice in choices {
                    label { class: "support-choice", key: "{choice:?}",
                        input { r#type: "radio", name: "support-role", checked: shown_role == choice, onchange: move |_| role.set(choice) }
                        span { class: "settings-link-copy",
                            strong { {i18n.t(choice_key(choice))} }
                            span { class: "settings-help", {i18n.t(&format!("{}-help", choice_key(choice)))} }
                        }
                    }
                }
            }
            if needs_cohort {
                label { class: "settings-help", r#for: "support-cohort", {i18n.t("support-which-cohort")} }
                select { id: "support-cohort", class: "editor-input",
                    onchange: move |event| cohort.set(Some(event.value())),
                    for option_cohort in cohorts.clone() {
                        option { key: "{option_cohort.id}", value: "{option_cohort.id}", selected: shown_cohort == Some(option_cohort.id.clone()), {i18n.cohort_name(&option_cohort.name)} }
                    }
                }
            }
            button { class: "primary-button", disabled: data.busy || code().trim().is_empty(),
                onclick: move |_| {
                    run(sharing, code_store.clone(), Request::FollowByCode(code_from_input(&code()), shown_role, sent_cohort.clone()));
                },
                {i18n.t("support-send-request")}
            }
            if data.code_sent { p { role: "status", class: "settings-help", {i18n.t("support-request-sent")} } }
            // An email request carries no cohort, so it only offers view.
            if shown_role == LinkRole::View {
                p { class: "support-or", {i18n.t("support-or-ask-email")} }
                EmailInvite { id: "support-follow-email", direction: WatchDirection::WatchThem }
            }
        }
    }
}

/// An email field and Send. The address is checked first, kept until the
/// request succeeds, and a note says when it went out.
#[component]
fn EmailInvite(id: &'static str, direction: WatchDirection) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<AccountHandle>();
    let mut sharing = use_context::<Signal<Sharing>>();
    let mut email = use_signal(String::new);
    let mut pending = use_signal(|| false);
    use_effect(move || {
        let (sent, failed, busy) = {
            let data = sharing.read();
            (data.request_sent, data.error.is_some(), data.busy)
        };
        if pending() && !busy {
            if sent {
                email.set(String::new());
            }
            if sent || failed {
                pending.set(false);
            }
        }
    });
    let (busy, sent) = {
        let data = sharing.read();
        (data.busy, data.request_sent)
    };
    let store = handle.0.clone();

    rsx! {
        label { class: "settings-help", r#for: id, {i18n.t("support-email-label")} }
        div { class: "support-field-row",
            input { id, class: "editor-input", r#type: "email", dir: "ltr",
                placeholder: "name@gmail.com", value: "{email}", oninput: move |event| email.set(event.value()) }
            button { class: "secondary-button", disabled: busy || email().trim().is_empty(),
                onclick: move |_| match werdy_sync::normalize_email(&email()) {
                    Ok(address) => {
                        pending.set(true);
                        run(sharing, store.clone(), Request::SendWatchRequest(address, direction, WatchAccess::ReadOnly));
                    }
                    Err(_) => sharing.write().error = Some("sharing-email-invalid"),
                },
                {i18n.t("support-send")}
            }
        }
        if sent && !pending() { p { role: "status", class: "settings-help", {i18n.t("sharing-request-sent")} } }
    }
}

/// Locale key of one choice in the Follow sheet.
fn choice_key(role: LinkRole) -> &'static str {
    match role {
        LinkRole::Student => "support-choice-student",
        LinkRole::CoMentor => "support-choice-co-mentor",
        _ => "support-choice-view",
    }
}

/// A ten letter code in two groups of five, easier to read aloud.
fn grouped(code: &str) -> String {
    if code.len() == 10 && code.is_ascii() {
        format!("{} {}", &code[..5], &code[5..])
    } else {
        code.to_owned()
    }
}

/// One cohort's dashboard, with a way back to the Support tab.
#[component]
pub fn DashboardScreen() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let ui = use_context::<Signal<SupportUi>>();
    let on_student = ui.read().student.is_some();
    rsx! {
        // The dashboard has its own title; this row only leads back. A
        // student's page has its own arrow, back to the dashboard.
        if !on_student {
            div { class: "settings-page-header",
                button { class: "icon-button", aria_label: i18n.t("support-back-to-tab"),
                    onclick: move |_| actions.view(|state| state.show_screen(Screen::Support)),
                    ChevronBack {}
                }
            }
        }
        super::cohort::CohortDashboard {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use werdy_sync::{LinkRole, SentWatchRequest, WatchDirection, WatchRequest};

    /// The student's page has its own arrow back to the dashboard, so the
    /// arrow to the Support tab must go while a student is open.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn only_one_back_arrow_shows_on_the_dashboard_and_on_a_students_page() {
        use std::rc::Rc;

        use werdy_core::WerdyDay;
        use werdy_store::{MemoryStore, Store};

        use crate::cohort::FakeCohorts;
        use crate::state::AppState;
        use crate::ui::cohort::{CohortHandle, SupportUi};
        use crate::ui::context::Actions;

        #[component]
        fn Harness(student: Option<String>) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let today = WerdyDay::new(2026, 12, 9).unwrap();
            let state = use_signal(|| {
                let mut app = AppState::start(&MemoryStore::default(), today, Vec::new());
                app.data.settings.language = "en".into();
                app
            });
            let store = use_hook(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            let store = use_signal(|| store);
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store));
            let version = use_signal(|| 0_u32);
            use_context_provider(|| CohortHandle::new(FakeCohorts::demo(today, true), version));
            use_context_provider(|| {
                let mut ui = SupportUi::default();
                ui.open_cohort("cohort-1");
                ui.student = student.clone();
                Signal::new(ui)
            });
            rsx! { DashboardScreen {} }
        }

        for (student, to_tab) in [(None, true), (Some("student-1".to_owned()), false)] {
            let props = HarnessProps { student };
            let mut dom = VirtualDom::new_with_props(Harness, props);
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom);
            assert_eq!(html.contains("settings-page-header"), to_tab);
            assert_eq!(html.contains("cohort-student-head"), !to_tab);
            assert!(!html.contains("Day times unknown"));
        }
    }

    /// Accepting an invite to follow someone must offer the mentor their
    /// cohorts. Without loaded cohort data it would quietly become view only.
    #[test]
    fn an_invite_waits_for_cohorts_and_offers_reload_after_a_failed_load() {
        assert_eq!(accept_gate(false, false, false), AcceptGate::Open);
        assert_eq!(accept_gate(true, true, false), AcceptGate::Open);
        assert_eq!(accept_gate(true, true, true), AcceptGate::Open);
        assert_eq!(accept_gate(true, false, true), AcceptGate::Wait);
        assert_eq!(accept_gate(true, false, false), AcceptGate::Reload);
    }

    fn incoming(direction: WatchDirection, role: Option<LinkRole>, consent: bool) -> WatchRequest {
        WatchRequest {
            id: "r".into(),
            email: Some("a@b.test".into()),
            direction,
            created_at: 1,
            cohort_consent: consent,
            role,
            cohort_id: role
                .filter(|role| *role != LinkRole::View)
                .map(|_| "c1".into()),
            cohort_name: role
                .filter(|role| *role != LinkRole::View)
                .map(|_| "Fajr".into()),
        }
    }

    fn sent(direction: WatchDirection, role: Option<LinkRole>) -> SentWatchRequest {
        SentWatchRequest {
            id: "s".into(),
            email: "a@b.test".into(),
            direction,
            created_at: 1,
            expires_at: 2,
            role,
            cohort_id: None,
            cohort_name: None,
        }
    }

    #[test]
    fn the_tab_with_a_waiting_request_opens_first() {
        assert_eq!(default_tab(0), SupportTab::IFollow);
        assert_eq!(default_tab(1), SupportTab::FollowingMe);
    }

    #[test]
    fn each_request_reads_as_what_accepting_it_does() {
        use LinkRole::*;
        use WatchDirection::*;
        let text = |direction, role, consent| incoming_text(&incoming(direction, role, consent));
        assert_eq!(
            text(WatchThem, Some(View), false).map(|t| t.title),
            Some("support-req-view")
        );
        let student = text(WatchThem, Some(Student), true);
        assert_eq!(
            student.as_ref().map(|t| t.title),
            Some("support-req-student")
        );
        assert_eq!(student.and_then(|t| t.cohort), Some("Fajr".into()));
        assert_eq!(
            text(WatchThem, Some(CoMentor), false).map(|t| t.title),
            Some("support-req-co-mentor")
        );
        // Email requests keep their old meaning.
        assert_eq!(
            text(WatchThem, None, false).map(|t| t.title),
            Some("support-req-view")
        );
        assert_eq!(
            text(WatchThem, None, true).map(|t| t.title),
            Some("support-req-cohort-email")
        );
        // An older email request from a student asking for cohort Support.
        let ask = text(WatchMe, None, true);
        assert_eq!(
            ask.as_ref().map(|t| t.title),
            Some("support-req-ask-support")
        );
        assert_eq!(
            ask.as_ref().map(|t| t.label),
            Some("support-label-support-them")
        );
        assert!(ask.is_some_and(|t| !t.chooses));
        // An invite to follow them: the follower, here the reader, chooses.
        let invite = text(WatchMe, None, false);
        assert_eq!(invite.as_ref().map(|t| t.title), Some("support-req-invite"));
        // The reader will follow the sender, not the other way round.
        assert_eq!(
            invite.as_ref().map(|t| t.label),
            Some("support-label-follow-them")
        );
        assert!(invite.is_some_and(|t| t.chooses));
        assert!(text(WatchThem, Some(Student), true).is_some_and(|t| !t.chooses));
        // A role this app does not know is left alone.
        assert_eq!(text(WatchThem, Some(Unknown), false), None);
    }

    #[test]
    fn an_email_request_for_cohort_support_can_still_be_accepted_as_view_only() {
        use WatchDirection::*;
        assert!(offers_consent_choice(&incoming(WatchThem, None, true)));
        assert!(!offers_consent_choice(&incoming(WatchThem, None, false)));
        assert!(!offers_consent_choice(&incoming(
            WatchThem,
            Some(LinkRole::Student),
            true
        )));
        assert!(offers_consent_choice(&incoming(WatchMe, None, true)));
        assert!(!offers_consent_choice(&incoming(WatchMe, None, false)));
    }

    /// A cohort reload may drop the cohort picked, or every cohort, while the
    /// sheet is open. The request then falls back to what is still offered.
    #[test]
    fn a_follow_request_sends_only_what_is_still_offered() {
        let info = |id: &str| crate::cohort::CohortInfo {
            id: id.into(),
            name: id.into(),
        };
        let both = [info("a"), info("b")];
        let send = |role, picked: Option<&str>, cohorts: &[crate::cohort::CohortInfo]| {
            follow_target(role, picked.map(str::to_owned), cohorts)
        };
        assert_eq!(
            send(LinkRole::View, Some("a"), &both),
            (LinkRole::View, None)
        );
        assert_eq!(
            send(LinkRole::Student, Some("b"), &both),
            (LinkRole::Student, Some("b".into()))
        );
        assert_eq!(
            send(LinkRole::CoMentor, Some("gone"), &both),
            (LinkRole::CoMentor, Some("a".into()))
        );
        assert_eq!(
            send(LinkRole::Student, None, &both),
            (LinkRole::Student, Some("a".into()))
        );
        assert_eq!(
            send(LinkRole::Student, Some("a"), &[]),
            (LinkRole::View, None)
        );
    }

    /// The server makes a plain view link from an answer with no role, so a
    /// request for cohort Support must be accepted with its consent kept.
    #[test]
    fn accepting_keeps_cohort_consent_and_the_chosen_cohort() {
        use WatchDirection::*;
        let info = |id: &str| crate::cohort::CohortInfo {
            id: id.into(),
            name: id.into(),
        };
        let runs = [info("a"), info("c")];
        let ask = incoming(WatchMe, None, true);
        assert!(matches!(
            accept_action(&ask, false, None, &runs),
            Request::Accept(id, WatchAccess::Cohort) if id == ask.id
        ));
        let invite = incoming(WatchMe, None, false);
        assert!(matches!(
            accept_action(&invite, true, None, &runs),
            Request::Answer(_, Some(LinkRole::View), None)
        ));
        assert!(matches!(
            accept_action(&invite, true, Some("c".into()), &runs),
            Request::Answer(_, Some(LinkRole::Student), Some(c)) if c == "c"
        ));
        // A reload dropped the cohort picked: view only, not a refused answer.
        assert!(matches!(
            accept_action(&invite, true, Some("gone".into()), &runs),
            Request::Answer(_, Some(LinkRole::View), None)
        ));
        // The mentor runs no cohort (any more): no choice, the server decides.
        assert!(matches!(
            accept_action(&invite, true, Some("c".into()), &[]),
            Request::Answer(_, None, None)
        ));
        let student = incoming(WatchThem, Some(LinkRole::Student), true);
        assert!(matches!(
            accept_action(&student, false, Some("c".into()), &runs),
            Request::Answer(_, None, None)
        ));
    }

    /// A student is in one cohort at a time: a request to join another can
    /// only be declined until they leave the first.
    /// Accept waits for cohort data when it decides the answer: the reader
    /// picks a cohort, or the reader may be in a cohort already.
    #[test]
    fn accept_waits_for_cohorts_when_they_decide_the_answer() {
        use WatchDirection::*;
        assert!(waits_for_cohorts(&incoming(WatchMe, None, false), true));
        assert!(waits_for_cohorts(
            &incoming(WatchThem, Some(LinkRole::Student), true),
            false
        ));
        assert!(!waits_for_cohorts(
            &incoming(WatchThem, Some(LinkRole::View), false),
            false
        ));
    }

    #[test]
    fn a_student_already_in_a_cohort_can_not_accept_another() {
        use WatchDirection::*;
        let join = incoming(WatchThem, Some(LinkRole::Student), true);
        assert!(already_in_cohort(&join, true));
        assert!(!already_in_cohort(&join, false));
        assert!(!already_in_cohort(
            &incoming(WatchThem, Some(LinkRole::View), false),
            true
        ));
        assert!(!already_in_cohort(&incoming(WatchMe, None, false), true));
    }

    /// A pasted share link works like the bare code.
    #[test]
    fn the_code_field_takes_a_code_or_a_share_link() {
        assert_eq!(code_from_input(" K7Q2 M9XA3P "), "K7Q2 M9XA3P");
        assert_eq!(
            code_from_input("https://x.test/werdy/?share=k7q2m9xa3p"),
            "K7Q2M9XA3P"
        );
        assert_eq!(
            code_from_input("https://x.test/?a=1&share=K7Q2M9XA3P"),
            "K7Q2M9XA3P"
        );
        // Copied from a chat, with a full stop or a fragment after it.
        assert_eq!(
            code_from_input("https://x.test/?share=K7Q2M9XA3P."),
            "K7Q2M9XA3P"
        );
        assert_eq!(
            code_from_input("https://x.test/?share=K7Q2M9XA3P#top"),
            "K7Q2M9XA3P"
        );
        // Nothing usable in a link: send it as typed, the server says no.
        assert_eq!(
            code_from_input("https://x.test/?a=1"),
            "https://x.test/?a=1"
        );
    }

    #[test]
    fn the_badge_counts_only_requests_i_can_answer() {
        let requests = [
            incoming(WatchDirection::WatchThem, Some(LinkRole::View), false),
            incoming(WatchDirection::WatchMe, None, false),
            incoming(WatchDirection::WatchThem, Some(LinkRole::Unknown), false),
        ];
        assert_eq!(waiting_count(&requests), 2);
    }

    #[test]
    fn a_sent_request_shows_under_the_tab_it_belongs_to() {
        use LinkRole::*;
        use WatchDirection::*;
        let tab = |direction, role| sent_tab(&sent(direction, role));
        assert_eq!(tab(WatchMe, None), Some(SupportTab::FollowingMe));
        assert_eq!(tab(WatchThem, None), Some(SupportTab::IFollow));
        assert_eq!(tab(WatchThem, Some(Student)), Some(SupportTab::IFollow));
        assert_eq!(tab(WatchThem, Some(CoMentor)), Some(SupportTab::IFollow));
        assert_eq!(tab(WatchThem, Some(Unknown)), None);
    }

    #[test]
    fn a_follower_is_labelled_cohort_support_only_when_they_mentor_my_cohort() {
        let mentors = ["m1".to_owned()];
        assert_eq!(
            follower_label("m1", &mentors, Some("Fajr")),
            ("support-label-cohort", Some("Fajr".into()))
        );
        assert_eq!(
            follower_label("f1", &mentors, Some("Fajr")),
            ("support-label-view", None)
        );
        assert_eq!(
            follower_label("m1", &mentors, None),
            ("support-label-view", None)
        );
    }

    #[test]
    fn i_follow_lists_people_but_not_my_cohort_students() {
        let person = |id: &str| werdy_sync::SharePerson {
            id: id.into(),
            email: None,
            created_at: 1,
        };
        let kept = people_i_read(
            &[person("friend"), person("student")],
            &["student".to_owned()],
        );
        assert_eq!(
            kept.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["friend"]
        );
    }

    #[test]
    fn leave_shows_only_for_a_signed_in_student_once_cohorts_load() {
        assert!(leave_offered(true, true, Some("k")));
        assert!(!leave_offered(false, true, Some("k")), "demo: no account");
        assert!(!leave_offered(true, false, Some("k")), "cohorts not loaded");
        assert!(!leave_offered(true, true, None), "in no cohort");
    }

    #[test]
    fn a_view_follower_can_be_removed_but_a_cohort_mentor_cannot() {
        assert_eq!(
            follower_end_key("support-label-view"),
            Some("support-remove")
        );
        assert_eq!(follower_end_key("support-label-cohort"), None);
    }

    #[test]
    fn only_someone_who_runs_a_cohort_sees_the_cohort_choices() {
        assert_eq!(follow_choices(false), [LinkRole::View]);
        assert_eq!(
            follow_choices(true),
            [LinkRole::View, LinkRole::Student, LinkRole::CoMentor]
        );
    }

    /// The code of every Rust file of the app, tests left out. Reading the
    /// whole tree keeps the key scan below right when code moves to another
    /// file.
    fn app_code() -> String {
        fn walk(dir: &std::path::Path, out: &mut String) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    let source = std::fs::read_to_string(&path).unwrap_or_default();
                    out.push_str(source.split("#[cfg(test)]").next().unwrap_or_default());
                    out.push('\n');
                }
            }
        }
        let mut code = String::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut code,
        );
        code
    }

    /// Every text key the Support tab uses exists in both languages,
    /// including the `-help` lines built from a label or choice key. Text
    /// keys are literals, so this reads them from the code: rendering would
    /// only reach the keys of the states a test sets up.
    #[test]
    fn every_support_key_has_arabic_and_english_text() {
        use crate::i18n::{Language, Texts};
        let texts = Texts::load();
        let code = app_code();
        // Literals passed to i18n.t or i18n.t_with.
        let mut keys: Vec<String> = ["t(\"", "t_with(\""]
            .iter()
            .flat_map(|call| code.split(call).skip(1))
            .filter_map(|rest| rest.split('"').next())
            .filter(|key| key.starts_with("support-"))
            .map(str::to_owned)
            .collect();
        // Keys the logic hands to the screen, and the help line under each.
        let returned = [
            "support-req-view",
            "support-req-student",
            "support-req-co-mentor",
            "support-req-invite",
            "support-req-cohort-email",
            "support-sent-view",
            "support-sent-student",
            "support-sent-co-mentor",
            "support-sent-invite",
        ];
        keys.extend(returned.map(str::to_owned));
        for helped in [
            "support-label-follow-them",
            "support-label-view",
            "support-label-cohort",
            "support-label-co-mentor",
            "support-label-cohort-email",
            choice_key(LinkRole::View),
            choice_key(LinkRole::Student),
            choice_key(LinkRole::CoMentor),
        ] {
            keys.push(helped.to_owned());
            keys.push(format!("{helped}-help"));
        }
        keys.sort();
        keys.dedup();
        assert!(keys.len() > 40, "the scan found too few keys: {keys:?}");
        let mut missing = Vec::new();
        for key in &keys {
            for language in [Language::Arabic, Language::English] {
                if texts.get(language, key, &[]) == *key {
                    missing.push(format!("{key} ({language:?})"));
                }
            }
        }
        assert!(missing.is_empty(), "missing text:\n{}", missing.join("\n"));
    }

    use std::rc::Rc;
    use werdy_core::WerdyDay;
    use werdy_store::{MemoryStore, Store};

    #[component]
    #[allow(clippy::unwrap_used)]
    fn Harness(language: String, cohort: String, refresh_failed: bool) -> Element {
        use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
        let memory = Rc::new(MemoryStore::default());
        let state = use_signal(|| {
            let mut app = crate::state::AppState::start(
                memory.as_ref(),
                WerdyDay::new(2026, 12, 1).unwrap(),
                vec![],
            );
            app.data.settings.language = language.clone();
            app
        });
        use_context_provider(|| state);
        let store = use_signal::<Rc<dyn Store>>(|| memory.clone());
        use_context_provider(|| super::super::context::Actions::new(state, store));
        let account = Rc::new(crate::account::AccountStore::open(
            Rc::new(MemoryStore::default()),
            Rc::new(crate::account::storage::MemoryVault::default()),
            false,
        ));
        use_context_provider(|| AccountHandle(account));
        let status = use_context_provider(|| {
            Signal::new(AccountView {
                generation: Some(1),
                signed_in: true,
                ..AccountView::default()
            })
        });
        let version = use_signal(|| 0_u32);
        use_context_provider(|| {
            if refresh_failed {
                let handle = super::super::cohort::CohortHandle::real(version, status);
                let live = handle.live.as_ref().unwrap();
                live.borrow_mut().set_generation(Some(1));
                live.borrow_mut().loaded = true;
                live.borrow_mut().error = Some("support-refresh-failed");
                handle
            } else {
                super::super::cohort::CohortHandle::new(
                    crate::cohort::FakeCohorts::empty(),
                    version,
                )
            }
        });
        use_context_provider(|| Signal::new(super::super::cohort::SupportUi::default()));
        let mut sharing = Sharing::default();
        sharing.all_incoming = vec![WatchRequest {
            id: "r1".into(),
            email: Some("yusuf@example.com".into()),
            direction: WatchDirection::WatchThem,
            created_at: 1,
            cohort_consent: true,
            role: Some(LinkRole::Student),
            cohort_id: Some("c1".into()),
            cohort_name: Some(cohort.clone()),
        }];
        let person = |id: &str, email: &str| werdy_sync::SharePerson {
            id: id.into(),
            email: Some(email.into()),
            created_at: 1,
        };
        sharing.watchers = vec![
            person("p1", "mohamed@example.com"),
            person("p2", "omar@example.com"),
        ];
        sharing.all_outgoing = vec![SentWatchRequest {
            id: "s1".into(),
            email: "sara@example.com".into(),
            direction: WatchDirection::WatchMe,
            created_at: 1,
            expires_at: 2,
            role: None,
            cohort_id: None,
            cohort_name: None,
        }];
        use_context_provider(|| Signal::new(sharing));
        rsx! { SupportScreen {} }
    }

    /// The Support tab as HTML, with a waiting request from a cohort with
    /// this stored name and two followers.
    fn render_support(language: &str, cohort: &str) -> String {
        let mut dom = dioxus::prelude::VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                language: language.to_owned(),
                cohort: cohort.to_owned(),
                refresh_failed: false,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn support_shows_a_failed_cohort_refresh_and_retry_after_it_loaded() {
        let mut dom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                language: "en".into(),
                cohort: "Cohort 2".into(),
                refresh_failed: true,
            },
        );
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("Could not refresh cohorts"), "{html}");
        assert!(html.contains("Try again"), "{html}");
    }

    /// Stored names like "Cohort 2" read in the interface language, as they
    /// do on the dashboard.
    #[test]
    fn cohort_names_show_in_the_reader_language() {
        let html = render_support("ar", "Cohort 2");
        assert!(html.contains("دفعة"), "{html}");
        assert!(!html.contains("Cohort 2"), "{html}");
    }

    /// Renders the Support tab with a waiting request and two followers, for a
    /// visual check. Run on demand:
    /// `cargo test -p werdy-app render_support_for_review -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn render_support_for_review() {
        for language in ["ar", "en"] {
            println!(
                "=====SUPPORT {language}=====\n{}\n=====END=====",
                render_support(language, "Fajr")
            );
        }
    }
}

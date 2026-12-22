# Codebase map

A map of the werdy repository for an agent starting a new session. Read this, then `AGENTS.md`, then the newest notes in `docs/context/sessions/`. Line numbers are from commit `e6e8ebb` (2026-12-01) and drift as code changes; search for the named item if a line is off.

Facts that could not be confirmed are written as `___` and flagged.

## 1. Workspace layout

### Crates

The workspace is in `Cargo.toml` (edition 2024, resolver 3, `unsafe_code = "forbid"`, clippy `unwrap_used`, `expect_used`, `panic` warn). Toolchain: stable, `rust-toolchain.toml`. `.cargo/config.toml` adds the alias `cargo xtask`.

| Crate | Owns | Depends on (workspace crates) |
| --- | --- | --- |
| `crates/werdy-core` | Pure domain and every number: days, deeds, rules, marks, scores, reports, prayer scores and columns, flags, notes, Hijri, consistency, day boundaries. Optional `serde` feature. Modules listed in `src/lib.rs:77` | none |
| `crates/werdy-calendar` | Prayer times and werdy day boundaries (Fajr), `src/lib.rs` | none |
| `crates/werdy-data` | Loads and checks `data/starter-sets.toml` into a `Catalog` (slots, groups, sets, deeds). Names are Fluent keys in `locales/*/starter-sets.ftl` | none |
| `crates/werdy-store` | `OwnerData`, `Settings`, JSON round trip (`to_json`, `from_json`), merge, the `Store` trait (`src/lib.rs:1236`), `MemoryStore` (`:1252`), `FileStore`, `ReminderSettings`, `AppVersion` | core |
| `crates/werdy-sync` | The sync engine `Sync` (`src/lib.rs:195`), the `Backend` trait (`:156`), `FakeBackend`, `WatchView`, cohort ops (`WatcherOps`), and with feature `supabase` the network adapter `SupabaseBackend` and `SupabaseAuth` | core, store |
| `crates/werdy-reminders` | Pure reminder planning | core, store, calendar |
| `crates/werdy-flag-scan` | Flag rules compiled to wasm for the `flag-scan` Edge Function | core, sync |
| `crates/werdy-app` | The Dioxus app (web and Android), version `0.8.0` | core, store, data, calendar, reminders, sync (`supabase` feature) |
| `crates/xtask` | `cargo xtask` task runner (gates, apk, pr, clean, disk, cohort, release) | none |

Dependency picture: `core` at the bottom; `store` on `core`; `sync` on `core` and `store`; `reminders` on `core`, `store`, `calendar`; `flag-scan` on `core` and `sync`; `app` on everything except `flag-scan` and `xtask`.

`spikes/signin-dioxus` is a separate cargo project (own `Cargo.lock`), not a workspace member. It holds the Google sign in spike that picked Dioxus (decision 0035).

### Top level folders

| Folder | What is in it |
| --- | --- |
| `docs/` | `decisions.md` (ADRs), `prd.md`, `context/` (background and session notes), `design/` (tokens, settings redesign), `agents/` (issue tracker, labels, domain docs), `store/` (Play Store drafts), `screenshots/cohort-ui/` |
| `locales/ar`, `locales/en` | Fluent `.ftl` files, one per feature (section 7) |
| `data/` | `starter-sets.toml` (catalog), `cities.jsonc`, `prayer-methods.json`, `consistency.json`, `editor-hijri-ranges.json`, `whats-new.json`. Also `time-slots.json` and `starter-sets/five-prayers.json`, which no code reads (`git grep` finds no reference). Their purpose is `___` (flagged) |
| `supabase/` | `migrations/` (SQL, deploy live on merge), `tests/` (SQL checks), `functions/flag-scan` and `functions/push-send` (Edge Functions) |
| `.github/` | `workflows/` (`ci.yml`, `android-debug.yml`, `sql-tests.yml`, `supabase-deploy.yml`, `release.yml`, `landing-rebuild.yml`, `backup.yml`, `keep-alive.yml`, `push-setup.yml`), `actions/flag-scan` (builds the wasm scanner), `actions/setup-dx` (installs the pinned, checksummed Dioxus CLI; the dx version lives only there), `release-notes.md` |
| `.claude/skills/` | Installed agent skills (see `AGENTS.md` section 6) plus the local `werdy-cli` skill. `.claude/settings.json` denies `rm`, `rmdir`, `git clean` |
| `scripts/` | `backup.sh`, `service-worker.template.js`, PowerShell helpers (`prepare-pages.ps1`, `build-android-release.ps1`, `test-android-release.ps1`), `tests/` (`service-worker.test.mjs`, `offline-smoke.mjs`, `backup.sh`) |
| `.scratch/` | v1 spec drafts and idea notes, not code |
| `CONTEXT.md` | Domain glossary |

## 2. The app crate `crates/werdy-app`

### Entry point

* `src/main.rs`: declares the modules and calls `dioxus::launch(ui::App)`. `style_check` and `pwa_check` are test only modules.
* `src/ui/mod.rs:262` `App`: loads `Texts`, picks the `DataMode` (normal or `?demo`), opens the `AccountStore` (wraps the platform store plus a vault for session and checkpoint), provides `AccountHandle` and `Rc<Texts>` as context, builds the first `AppState` with `start_app_state` (`:47`), and renders `Shell`.
* `src/ui/mod.rs:331` `Shell`: holds `Signal<AppState>`, starts the account background loop (`account::runtime::use_background`), platform watchers (clock, storage, layout, hide), and provides context: `Actions`, `Signal<AppState>`, the clock slot, `CohortHandle` (fake in demo, live otherwise), `Signal<SupportUi>`, the live cohort loop, and `Signal<Sharing>`. If a watched person is selected it renders `sharing::WatchedScreen` instead of the app. Otherwise it renders the rail, the `main` element (class by screen), banners, the screen by `match state.screen` (`:466`), the bottom nav, and the note dialogs.
* A share link (`?share=CODE`) opens Settings on start (`ui/mod.rs:65`).

### Other modules in `src/`

| File | Role |
| --- | --- |
| `state.rs` | `AppState` and its derived numbers; the methods live in `state/` by job: `marks`, `navigation`, `reports`, `editor`, `notes`, `streak`, `first_run`, `sets`, `settings`, `location`, `starter_rules`, `persistence`. Calls core for numbers |
| `i18n.rs` | Fluent loading, `Texts`, `Language`, `format_digits`, `cohort_label` |
| `platform.rs` and `platform/` | Web vs Android differences: `DataMode`, `open_store`, reminders, `clock.rs` (which werdy day it is, Fajr, day boundaries), `dom.rs` (scrolling, dialogs, focus, layout, change watching), `tab_lock.rs` (cross tab save lock, `TabLock` trait), `web_reminders.rs` (web push), `android*.rs` (JNI), `push.js` |
| `account/` | Sign in, sync loop, sharing and cohort requests (section 4) |
| `cohort.rs`, `cohort/live.rs`, `cohort/fake.rs` | `CohortSource` trait and pure Support numbers; the Supabase backed source; the demo source |
| `starter.rs` and `starter/` | Catalog conversion and set selection (`five_prayers`, `slot_order`); `starter/migrations.rs` holds the data migrations for saved sheets (old prayer deeds, level deeds into groups, the Friday rules) |
| `sheet_view.rs` | Section counts, chips and folds for the sheet |
| `demo.rs` | Repeatable demo history |
| `location.rs`, `editor_data.rs`, `consistency_data.rs` | Bundled data readers |
| `reminders.rs`, `phone_warnings.rs` | Notification payloads; Android flag warning decisions |
| `whats_new.rs` | Release notes selection (section 8) |
| `style_check.rs`, `pwa_check.rs` | Test only style and manifest checks |
| `src/android/` | Kotlin: `Reminders.kt`, `GoogleSignin.kt`, `FlagAlerts.kt`, Gradle files |

### `AppState` and `Screen` (`src/state.rs`, `src/state/`)

* `Screen` (`state/navigation.rs`): `FirstRunSets`, `FirstRunOwnDeeds`, `FirstRunLocation`, `FirstRunWatcher`, `FirstRunSummary`, `SetPicker`, `Sheet`, `Reports`, `Deeds`, `Support`, `Settings`, `Editor(Option<DeedId>)`.
* `AppState` (`state.rs`): `data: OwnerData`, `today`, `viewing`, `slot_order`, `save_status: SaveStatus` (`state/persistence.rs`), `screen`, first run picks, `location_return: Screen`, `location_request`, `report_period`, `report_steps_back`, `welcome_visible`, `whats_new`, plus private save bookkeeping.
* `AppState::start` (`:526`) loads from a `&dyn Store`.
* Navigation is `show_screen` (`state/navigation.rs`). It cancels a pending location request when leaving `FirstRunLocation`, sets `location_return` to `Settings` when the location screen opens from Settings and to `Deeds` otherwise, clears the note prompt on a screen change, and records the first run step while first run is not complete. The location screen's back button returns to `location_return` (`ui/first_run.rs:487`).
* Save path: `begin_save`, `save_for_owner`, `finish_save`, `save_to`, `reload_from` (`state/persistence.rs`).

### Actions and context pattern (`src/ui/context.rs`)

* `I18n` (`:17`) with `t(key)`, `t_with(key, args)`, `num(value)`, `cohort_name`, `schedule_sentence`, `consistency_line`. Get it with `use_i18n()` (`:78`).
* `Actions` (`:92`), from `use_actions()` (`:318`):
  * `change(f)` (`:126`): runs `f` on `AppState` on the current day, then saves under the shared tab lock.
  * `change_deed(f)`: same for changes that can fail with `EditorError`.
  * `save_note`, `delete_note` and deed note variants: async, run read, change and write under the lock (`change_note`, `note_change` at `:290`).
  * `view(f)` (`:282`): changes only what is on screen, never saves. Navigation uses this: `actions.view(|s| s.show_screen(Screen::X))`.
  * `read_only` mode for the watched screen.
* Components read state with `use_context::<Signal<AppState>>()`.

### Files in `src/ui/`

| File | Renders |
| --- | --- |
| `mod.rs` | `App`, `Shell`, `StoreHandle` |
| `context.rs` | `I18n`, `Actions` (no UI) |
| `rail.rs` | `Rail` (wide), `BottomNav` (phone), `NavButton`, `nav_items` |
| `sheet.rs` | `Sheet` (daily sheet, welcome and What's new notices, watch request cards), `SlotChip`, `SlotGroup`, `DeedRow` |
| `header.rs` | `DayHeader` (date, day arrows, note tools) |
| `summary.rs` | `TodayCard`, `WeekCard`, `StatusBanner` (save status) |
| `marks.rs` | `MarkButton`, `CountEntry`, `CountTag` |
| `note.rs` | `NoteDialog`, `NoteEditor`, `DeedPicker`, `CreditChoice`, `DeedNoteDetails` |
| `note_prompt.rs` | `NotePromptDialog` (after a deed turns yellow on a noted day) |
| `reports.rs` | `ReportsScreen` and its blocks (prayers grid, sunnah, rest tiles, series) |
| `reports/model.rs` | What the report blocks show, worked out before they draw: labels, selected cells, grid density |
| `modal_sheet.rs` | `ModalSheet`: the shade and dialog panel the Support sheets and the streak intro use; Escape or a tap on the shade closes it |
| `deeds.rs` | `MyDeeds`, `DeedListRow`, `DeedEditor` |
| `first_run.rs` | `SetsStep`, `OwnDeedsStep`, `LocationStep` (also the location screen from Settings), `WatcherStep`, `SummaryStep`, `SetPicker` |
| `settings.rs` | `SettingsScreen` (the list of rows), `SettingsPageScreen` (one page), `AppearanceSettings`, `LocationSettings` |
| `account.rs` | `AccountSection`, `SignInButton` (web: Google button; native: plain button) |
| `sharing.rs` | `Sharing` state and `run`, `WatchRequestForm` (first run only), `WatchedScreen`, `ReadOnlyRecords` |
| `support.rs` | The Support tab for everyone: `SupportScreen`, `FollowingMe`, `IFollow`, `RequestCard`, `ShareSheet`, `FollowSheet`, `DashboardScreen` |
| `cohort.rs` | `CohortDashboard`, `StudentScreen`, `AddDeedSheet`, `PrayersCard`, `SummaryTiles`, `DashboardStudent`, `MonthCalendar`, `DeedItem`, `LockedTag`; also `CohortHandle`, `SupportUi` |
| `cohort_live.rs` | `LiveStatus`, `AssignStudent`, `use_live_cohorts`, `run`, `try_run` |
| `cohort_live/notes.rs` | `StudentNotes`, `SupportDeedNoteEditor`, `StudentNoteEditor` |
| `flag_warnings.rs` | `FlagWarningBanner`, `FlagWarningSettings`, `BrowserFlagPush`, `PhoneFlagPush` |
| `reminders.rs` | `ReminderSettings` (Android), `WebReminderSettings` (web), `SlotReminderRow`, `DeedReminder` (in the deed editor). Compiled only for Android and wasm |
| `install.rs` | `InstallSection`, `InstallBanner`, `InstallBody`. Compiled for tests and wasm |
| `icons.rs` | Mark icons, chevrons, `LineIcon` and `line` paths (section 6) |
| `prayer_icon.rs` | `PrayerIcon` |
| `counter-input.js` | Browser helper for the count input |

### Navigation items (`src/ui/rail.rs`)

* `nav_items(support: bool)` (`rail.rs:33`): Sheet (`nav-sheet`, `line::SHEET`), Reports (`nav-reports`, `line::CHART`), Deeds (`nav-deeds`, `line::CHECKLIST`), Support only when `support` (`nav-support`, `line::PEOPLE`), and Settings always last (`nav-settings`, `line::GEAR`).
* `use_nav` shows Support when accounts are on (everyone can share and follow) or, in the demo, when `CohortHandle::has_support()`. The Support item carries a badge with the count of waiting requests. `Rail` and `BottomNav` draw the same list; `BottomNav` sets `--nav-items` for the grid. `NavItem::is_current` treats `Editor(_)` as part of Deeds.
* Both show only when `first_run_complete`. Tests in `rail.rs` check Settings is last with or without Support.

## 3. Settings and Support in detail

### `SettingsScreen` and `SettingsPageScreen` (`src/ui/settings.rs`)

The Settings home is a list of rows from `settings_rows`, grouped under App and Account: Notifications, Appearance, Location and date, Install (web, only while not installed), Account. Each row opens `SettingsPageScreen` with its `SettingsPage`. There is no Support row; Support lives in the bottom bar. Notifications holds the reminders (`ReminderSettings` on Android, `WebReminderSettings` on web) and `FlagWarningSettings`.

Guard test `every_settings_button_and_text_field_has_a_style_class`: scans the files in the `SECTIONS` list for each `button {` and `input {` and fails when one has no `class` (checkbox and radio inputs are exempt). Add any new settings file to `SECTIONS`.

### Account (`src/ui/account.rs`)

* `AccountSection` (`:12`): hidden when the account feature is off (`AccountStore.enabled`, false in demo). Signed in: email, last sync time, sign out, delete account with a confirm box. Signed out: purpose text and `SignInButton`.
* Reads `AccountHandle`, `Signal<AccountView>`, `Signal<AppState>`, and `Signal<Sharing>` (for `deleting`).
* Sends: sign in through `account::signin::begin`; sign out through `AccountStore::sign_out` (web also forgets push via `web_reminders::forget_on_sign_out`); delete through `sharing::delete_account` which runs `Request::DeleteAccount` (`werdy_account_delete`).

### Flag warnings (`src/ui/flag_warnings.rs`)

* `FlagWarningSettings` (`:92`), on the Notifications page: shows only when `AccountView.flag_warnings` is some and `available`. One checkbox sends `Request::FlagPreference(bool)` → `werdy_flag_warning_preference`. Under it `BrowserFlagPush` (web: subscribe this browser, `werdy_flag_push_subscribe`, `werdy_flag_push_registered`) and `PhoneFlagPush` (Android: `Request::RegisterPhone` → `werdy_flag_device_register`, then `FlagAlerts.kt` polls `werdy_flag_device_poll`).
* `FlagWarningBanner` (`:50`): on Sheet and Support screens; Dismiss sends `Request::DismissFlag(id)` → `werdy_flag_warning_dismiss`.
* Requests run through `update` (`:12`), which waits for sync and holds `sharing_busy`, and `submit`, which uses `spawn_forever` so the request finishes after leaving Settings.

### Reminders (`src/ui/reminders.rs`)

* `ReminderSettings` (Android, `:19`): permission state, Allow button (`platform::request_reminder_permission`), location shortcut, one `SlotReminderRow` per slot.
* `WebReminderSettings` (web, `:66`): browser push on and off through `platform::web_reminders` (`subscribe_from_tap`, `finish_subscribe`, `enqueue`, `forget`), which call `werdy_push_replace`, `werdy_push_forget`, `werdy_push_stop_reminders`.
* `SlotReminderRow` (`:170`): `actions.change(|s| s.set_slot_reminder(slot, reminder))`.
* `DeedReminder` (`:238`): used in the deed editor.

### Install (`src/ui/install.rs`)

* `InstallSection` (`:145`) in Settings and `InstallBanner` (`:172`) on the sheet. Chrome's prompt or iPhone Share steps (`install_hint`). No server requests. Banner dismissal uses `localStorage`.

### Sharing (`src/ui/sharing.rs`)

* State: `Sharing` (`:23`) holds watchers, watched, incoming and outgoing requests, typed email, last share code, the selected watched person and its `WatchView`, `busy`, `error`, `deleting`.
* `use_sharing` (`:179`) provides `Signal<Sharing>` and loads `Request::Lists` when the account generation changes. `run` (`:214`) runs one request at a time with `spawn_forever`, after `wait_for_sync` (`:242`), holding `account.sharing_busy`; a `Changed` reply reloads the lists.
* The Support tab (`support.rs`) is the only place to share, follow and answer requests. Its item in the bottom bar shows a count of waiting requests. Personal codes replaced share codes and cohort invite codes.
* `WatchedScreen` (`:669`): replaces the app with a read only view of a watched person (`ReadOnlyRecords`).

### Support dashboard (`src/ui/cohort.rs`)

* `CohortHandle` (`:28`): wraps a `CohortSource` (`FakeCohorts` in demo, `LiveCohorts` when real) and a version signal. `has_support()` (`:116`) is true when `cohorts()` is not empty, that is, when the person is a watcher of at least one cohort. Other methods: `students`, `locked_deeds`, `my_cohort`, `change` (applies a local change and runs the pending live request).
* `SupportUi`: the chosen cohort's id (an id, so a reload that adds or removes a cohort does not swap it), prayer period, open student, open add sheet.
* `CohortDashboard` (`:648`): cohort tabs, `LiveStatus`, `SummaryTiles`, `PrayersCard`, flagged students first, then the rest (`DashboardStudent`), then the manage section with `AssignStudent` (`Request::Assign` → `werdy_cohort_set_student` with `only_if_unassigned = true`; candidates from `werdy_cohort_candidates`), and a floating button for `AddDeedSheet` with `DeedScope::Cohort`.
* `StudentScreen` (`:681`): one student, tabs for sheet, reports and notes (`StudentNotes`), deed list with lock tags, add deed for one student (`DeedScope::Student`).
* `AddDeedSheet` (`:902`): ready deeds (`support_picks`) or a custom deed. Writes go through `CohortSource`, which for live data queues `Request::Push(scope, batch)` → `werdy_cohort_push` or `werdy_watcher_push`, or `Request::EditStarter` → `werdy_watcher_edit_starter`.
* Notes from Support: `Request::ArchiveNote` → `werdy_watcher_archive_note` or `werdy_watcher_archive_deed_note`; `Request::SaveDeedNote` → `werdy_watcher_save_deed_note`. A 409 asks to refresh (`support-note-refresh`).
* `use_live_cohorts` (`cohort_live.rs:21`): on an account generation change, resets `SupportUi`, leaves the Support screen, creates `WatcherOps`, and runs `Request::Load`.
* Pure numbers for these screens are in `src/cohort.rs`: `prayer_block`, `student_row`, `dashboard_rows`, `cohort_summary`, `month_calendar`, `deed_rows`, `support_picks`.

## 4. Account and sync

### `src/account/`

| File | Contents |
| --- | --- |
| `mod.rs` | `Checkpoint` (owner id, install id, `Sync` engine, records JSON, last sync), `Schedule` (save debounce 3 s, periodic 5 min, retry 30 s), `Account` (session, checkpoint, schedule, generation, error, `sharing_busy`, `flag_warnings`), `AccountStore` (`:89`; implements `Store`, owns the tab lock and the sync lease, `sign_in`, `sign_out`, `complete`, `claim_flight`) |
| `runtime.rs` | `AccountHandle` (`:9`), `AccountView` (`:12`; generation, email, signed in, last sync, error, busy, flag warnings), `use_background` (`:41`): a loop every second that claims a flight, runs `attempt` (`:216`), completes under the lock, renews the lease, and updates the `Signal<AccountView>` |
| `sharing.rs` | `WatchAccess` (`ReadOnly`, `Cohort`), `Request` and `Reply` enums, `execute` (refresh token, call, retry once on 401), `perform` (maps each request to a `SupabaseBackend` call) |
| `cohort.rs` | `Reply` (`Loaded(Snapshot)`, `Invite`, `Changed`) and `perform` for `cohort::live::Request` |
| `signin.rs`, `signin/web.rs`, `signin/android.rs`, `signin/google.js` | Google sign in, nonce, exchange with Supabase auth |
| `storage.rs` | `Vault` for session and checkpoint: `WebVault`, `FileVault`, `MemoryVault` (tests), `UnavailableVault` |
| `config.rs` | `SUPABASE_URL`, `SUPABASE_KEY` (publishable), `APP_URL`, `WEB_CLIENT_ID`, `VAPID_PUBLIC_KEY` |
| `tests.rs` | Sync flight, starter merge, sign out tests |

`attempt` runs `Sync::sync` against `SupabaseBackend`, then uploads day boundaries (`werdy_day_boundary_begin`, `werdy_day_boundaries_replace_ordered`), reads flag warnings (`werdy_flag_warnings`), and on web refreshes flag push.

`account::sharing::Request` variants: `Cohort(live::Request)`, `Lists`, `SendWatchRequest(email, direction, access)`, `Accept(id, access)`, `Decline(id)`, `Cancel(id)`, `Create`, `Redeem(code)`, `Revoke(id)`, `Leave(id)`, `Read(id, Box<WatchView>)`, `DeleteAccount`, `FlagPreference(bool)`, `DismissFlag(id)`, `RegisterPhone` (Android).
`Reply` variants: `Cohort(cohort::Reply)`, `Lists(watchers, watched, incoming, outgoing)`, `MyCode(PersonalCode)`, `Changed`, `View(Box<WatchView>)`, `Flags(FlagWarnings)`, `DeviceToken(String)` (Android).

`cohort::live::Request` (`src/cohort/live.rs:10`): `Load`, `Push(DeedScope, Vec<Pending>)`, `EditStarter { student, operation, expected_cursor }`, `ArchiveNote(student, op)`, `SaveDeedNote { student, operation, expected_cursor, edit }`, `Invite(cohort)`, `Redeem(code)`, `Assign { student, cohort }`. `Load` reads `werdy_cohort_mine`, `werdy_my_cohort`, `werdy_cohort_flag_context`, `werdy_cohort_candidates` per cohort, and pages each student with `werdy_watch_pull`.

### `crates/werdy-sync`

* `Sync` engine (`src/lib.rs:195`): `capture` local edits into an outbox, `sync` pushes and pulls through a `Backend`. `WatchView` (`src/watch.rs`) applies pulled pages without capturing. `WatcherOps` (`src/cohort.rs:83`) builds Support operations; `check_watcher_batch`, `check_cohort_batch` validate them.
* `SupabaseBackend` (`src/supabase.rs:21`) posts to `/rest/v1/rpc/<name>` (`rpc` at `:205`). `check_rpc_status` (`:292`) maps server errors: `SyncError::Locked`, `WatchRequestLimit`, `OperationReused`. `WATCH_REQUEST_LIMIT = 5` (`supabase/sharing.rs:64`).

RPC wrappers and the SQL function each calls:

| Rust method | File | SQL function |
| --- | --- | --- |
| `push` / `pull` / `server_time` (`Backend` impl) | `supabase.rs`, `impl Backend for SupabaseBackend` | `werdy_sync_push`, `werdy_sync_pull_page` (pages of 1000, joined; falls back to `werdy_sync_pull` on 404), `werdy_sync_server_time` |
| `delete_account` | `supabase.rs:144` | `werdy_account_delete` |
| `begin_day_boundary_upload` | `supabase.rs:149` | `werdy_day_boundary_begin` |
| `replace_day_boundaries` | `supabase.rs:154` | `werdy_day_boundaries_replace_ordered` |
| `push_replace` / `push_forget` | `supabase.rs:169`, `:184` | `werdy_push_replace`, `werdy_push_forget` |
| `send_watch_request` | `supabase/sharing.rs:119` | `werdy_request_send` (no consent) |
| `send_cohort_watch_request` | `:129` | `werdy_request_send` (`cohort_consent = true`) |
| `incoming_watch_requests` | `:157` | `werdy_request_incoming` |
| `incoming_watch_requests_with_consent` | `:161` | `werdy_request_incoming_with_consent` |
| `outgoing_watch_requests` | `:171` | `werdy_request_outgoing` |
| `cancel_watch_request` | `:175` | `werdy_request_cancel` |
| `accept_watch_request` / `accept_cohort_watch_request` | `:181`, `:188` | `werdy_request_accept` (without, with consent) |
| `decline_watch_request` | `:201` | `werdy_request_decline` |
| `list_watchers` / `list_watched` | `:228`, `:232` | `werdy_share_watchers`, `werdy_share_watched` |
| `revoke_watcher` / `leave_share` | `:236`, `:242` | `werdy_share_revoke`, `werdy_share_leave` |
| `watch_pull` | `:245` | `werdy_watch_pull` |
| `cohort_flag_context` | `supabase/cohort.rs:47` | `werdy_cohort_flag_context` |
| `my_cohorts` / `my_cohort` | `:103`, `:108` | `werdy_cohort_mine`, `werdy_my_cohort` |
| `cohort_candidates` | `:113` | `werdy_cohort_candidates` |
| `add_student_to_cohort` / `set_student_cohort` | `:123`, `:135` | `werdy_cohort_set_student` |
| `archive_watched_note` | `:167` | `werdy_watcher_archive_note` or `werdy_watcher_archive_deed_note` |
| `watcher_push` | `:189` | `werdy_watcher_push` |
| `edit_watched_starter` | `:199` | `werdy_watcher_edit_starter` |
| `save_watched_deed_note` | `:227` | `werdy_watcher_save_deed_note` |
| `cohort_push` | `:262` | `werdy_cohort_push` |
| `flag_warnings` / `set_flag_warnings` / `dismiss_flag_warning` | `supabase/warnings.rs:36` to `:46` | `werdy_flag_warnings`, `werdy_flag_warning_preference`, `werdy_flag_warning_dismiss` |
| `flag_device_register` | `:52` | `werdy_flag_device_register` |
| `flag_push_subscribe` / `push_stop_reminders` / `flag_push_registered` | `:57` to `:70` | `werdy_flag_push_subscribe`, `werdy_push_stop_reminders`, `werdy_flag_push_registered` |
| `SupabaseAuth::exchange` / `refresh` | `supabase/auth.rs:75`, `:106` | Supabase auth endpoints, not RPCs |

Called outside Rust: `werdy_flag_device_poll` and `werdy_flag_device_forget` from `FlagAlerts.kt`; `werdy_push_lease_due`, `werdy_push_ack`, `werdy_push_release`, `werdy_flag_push_claim` from `supabase/functions/push-send`; `werdy_flag_scan_*` from `supabase/functions/flag-scan/work.mjs`; `werdy_ping` from `keep-alive.yml`.

## 5. Server (`supabase/`)

### Migrations in date order

| File | What it does |
| --- | --- |
| `20261028000000_sync.sql` | `werdy_sync_heads`, `werdy_sync_changes` (owner stream), validators, `werdy_sync_push`, `werdy_sync_pull`, `werdy_sync_server_time` |
| `20261029000000_sharing.sql` | Schema `werdy_private`, share codes, `werdy_shares`, attempts, `werdy_share_*` and `werdy_watch_pull` |
| `20261030000000_delete_account.sql` | `werdy_account_delete` |
| `20261111000000_push.sql` | Push subscriptions and reminders, `werdy_push_replace`, `_forget`, `_claim_due`, `_drop_subscription`; redefines account delete |
| `20261111000100_watch_requests.sql` | `watch_requests`, pair lock, `werdy_request_*`; revoke and leave also end waiting requests |
| `20261111000200_keep_alive.sql` | `werdy_ping` |
| `20261111000300_push_hosts.sql` | Push endpoint host check constraint |
| `20261114000000_push_cron.sql` | Enables `pg_cron` and `pg_net` |
| `20261126000000_once_a_week.sql` | Validator accepts `once_a_week` |
| `20261126000100_when_it_comes_up.sql` | Validator accepts `when_it_comes_up` |
| `20261201000000_cohorts.sql` | Cohorts (section below), consent column, watcher writes, owner tools |
| `20261201000100_cohort_invites.sql` | Mentor invite codes |
| `20261202010000_day_boundaries.sql` | Day boundary plans and upload RPCs |
| `20261202020000_deed_notes.sql` | Validator accepts deed notes |
| `20261202030000_cohort_flag_context.sql` | Ordered boundary uploads, `werdy_day_boundary_begin`, `werdy_day_boundaries_replace_ordered`, `werdy_cohort_flag_context` |
| `20261202030400_starter_note_aliases.sql` | Validator change for starter merges and note ids |
| `20261202030500_cohort_deed_notes.sql` | `werdy_watcher_save_deed_note`, `werdy_watcher_archive_deed_note` |
| `20261202040000_flag_warnings.sql` | Flag warning tables, preference, dismiss, push subscribe, scan claim, page and finish, push claim and ack, cron job `werdy-flag-scan` |
| `20261202050000_flag_scan_checkpoints.sql` | Scan resumes from a checkpoint |
| `20261202060000_cohort_starter_skips.sql` | Keep a student's existing starter deed when Support adds it; `werdy_watcher_edit_starter`; redefines watcher push, cohort push, set student, sync push |
| `20261202080000_starter_copy_tie_break.sql` | Tie break for two Support copies on one day |
| `20261202090000_flag_scan_checkpoint_reuse.sql` | Checkpoint reuse, `werdy_flag_scan_release` |
| `20261202100000_flag_scan_claim_order.sql` | Claim keeps pick order |
| `20261202110000_flag_device_poll.sql` | Android device token polling: `werdy_flag_device_register`, `_poll`, `_forget` |
| `20261222000000_push_reminder_lease.sql` | Prayer reminders are leased at claim, not deleted: `werdy_push_lease_due`, `_ack`, `_release`, with retries up to five attempts |

Rules: never edit a migration already on `main`, add a new one; every migration must be safe to rerun (`if not exists`, `create or replace`, repeated grants). Most functions are `security definer` with `search_path = ''`, check `auth.uid()` through `werdy_private.share_caller()`, and are granted to `authenticated` only. Clients have no direct table access.

### Sharing and cohorts

#### Tables

| Table | Key columns | Notes |
| --- | --- | --- |
| `public.werdy_shares` | `owner`, `watcher`, `created_at`, `cohort_consent` (added in cohorts migration) | One row per watch relation. `owner` is the person watched |
| `werdy_private.share_attempts` | `watcher`, `window_start`, `failures` | Wrong personal code tries (`werdy_code_request`) |
| `werdy_private.watch_requests` | `sender`, `receiver_email`, `direction` (`watch_me` or `watch_them`), `created_at`, `expires_at`, `cohort_consent` | Unique per sender, email, direction. A trigger on `auth.users` delete removes requests to that email |
| `public.werdy_cohorts` | `id`, `name` (1 to 80 chars, unique ignoring case) | |
| `public.werdy_cohort_watchers` | `cohort_id`, `watcher` | Limit trigger `werdy_cohort_watcher_limit` |
| `public.werdy_cohort_students` | `owner` (primary key), `cohort_id`, `set_by` | A student is in at most one cohort |
| `werdy_private.cohort_settings` | `key`, `value` | `cohort_watcher_limit` 3, `under_logged_percent` 50, `flag_run_days` 2, `boundary_days_ahead` 7 |
| `werdy_private.cohort_locks` | `owner`, deed id, `added_by`, `cohort_id` | Deeds Support wrote, locked for the student |
| `werdy_private.cohort_ops` | `cohort_id`, `seq`, `pending` | Cohort log replayed to students who join later |
| `werdy_private.archived_cohort_notes` | | Notes Support archived |
| `werdy_private.cohort_starter_skips` | | Starter deeds skipped for a student (20261202060000) |

#### Code format and limits

* Share codes and the old cohort invite codes used 10 characters from `ABCDEFGHJKLMNPQRSTUVWXYZ23456789` (base32 without I, O, 0, 1), 50 bits. Since #303 (`20261211000000_remove_old_invites.sql`) no function redeems either kind, and `20261212300000_drop_dead_share_tables.sql` (#451) dropped `werdy_share_create` with the `share_codes`, `cohort_invites` and `cohort_invite_attempts` tables.
* Wrong personal code tries (`werdy_code_request`): 10 failures per hour per person in `share_attempts`. A failed try returns `{ok: false}` (not an exception) so the counter persists. Once over the limit every try returns `{ok: false}` until the hour window resets.
* Watch requests: expire after 30 days (2592000000 ms); at most 5 waiting per sender (`watch request limit reached`, P0001 → `SyncError::WatchRequestLimit`); one per sender, email and direction.
* Cohort watchers: at most `cohort_watcher_limit` (3) per cohort (`cohort watcher limit reached`, P0001).

#### RPCs

| Function | Defined in | What it does |
| --- | --- | --- |
| `werdy_share_redeem(code)` | dropped in `20261211000000_remove_old_invites.sql` | Removed (#303). Watching starts from a personal code (`werdy_code_request`) |
| `werdy_share_watchers()` / `werdy_share_watched()` | `:107`, `:117` | Who watches me; whom I watch (id, email, created_at) |
| `werdy_share_revoke(watcher_id)` | last defined `20261201000000_cohorts.sql:806` | Owner removes a watcher and ends waiting requests both ways. Refused (42501) when that watcher is a watcher of the caller's cohort |
| `werdy_share_leave(owner_id)` | last defined `20261111000100_watch_requests.sql:197` | Watcher stops watching; ends waiting requests both ways |
| `werdy_watch_pull(owner_id, after_cursor, page_limit)` | last defined `20261201000000_cohorts.sql:769` | Reads a person's stream, pages of 1 to 500, for a share watcher or a watcher of the person's cohort. Cohort deeds carry lock info |
| `werdy_request_send(email, direction, cohort_consent)` | `20261201000000_cohorts.sql:233` (two argument overload kept) | Sends a request by email. `watch_me`: sender will be watched. `watch_them`: sender will watch. A crossing request (the other person already asked the opposite way) creates the share at once. Refuses own email and an existing share |
| `werdy_request_incoming()` / `werdy_request_incoming_with_consent()` | `watch_requests.sql:97`, `cohorts.sql:347` | Requests to my email; the second adds `cohort_consent` |
| `werdy_request_outgoing()` | `watch_requests.sql:114` | My waiting requests with expiry |
| `werdy_request_cancel(id)` / `werdy_request_decline(id)` | `:130`, `:215` | Sender cancels; receiver declines |
| `werdy_request_accept(id, cohort_consent)` | `cohorts.sql:296` (one argument overload kept) | Receiver accepts. Creates the share; `cohort_consent` is true only when both the request and the accept carry it |
| `werdy_cohort_invite_create`, `_list`, `_redeem` | dropped in `20261211000000_remove_old_invites.sql` | Removed (#303). A mentor adds a co mentor with that person's personal code |
| `werdy_cohort_mine()` | `cohorts.sql:726` | Cohorts I watch, with watchers and students |
| `werdy_my_cohort()` | `:745` | My own cohort as a student: name and watchers, or null |
| `werdy_cohort_candidates(cohort)` | `:711` | People who share with me with `cohort_consent` and are in no cohort |
| `werdy_cohort_set_student(owner_id, cohort, only_if_unassigned)` | last defined `20261202060000_cohort_starter_skips.sql:428` | A watcher puts a student in a cohort, moves, or removes (`cohort` null). Needs a `cohort_consent` share from the student to the caller for a new assignment. Joining replays the cohort log; leaving keeps copies and unlocks them |
| `werdy_watcher_push(owner_id, batch)` | last defined `cohort_starter_skips.sql:360` | Support writes deeds, rules and notes for one student. Marks and deletes refused |
| `werdy_cohort_push(cohort, batch)` | last defined `cohort_starter_skips.sql:381` | Support writes deeds and rules once for the cohort log and every current student |
| `werdy_watcher_edit_starter(owner_id, operation, expected_cursor)` | `cohort_starter_skips.sql:365` | Support edits a ready deed for one student, with a cursor check |
| `werdy_watcher_archive_note(owner_id, expected)` | `cohorts.sql:505` | Support archives a day note |
| `werdy_watcher_save_deed_note(owner_id, op, expected_cursor, edit)` / `werdy_watcher_archive_deed_note` | `20261202030500_cohort_deed_notes.sql:76`, `:133` | Support saves or archives a deed note |
| `werdy_cohort_flag_context()` | `20261202030000_cohort_flag_context.sql:174` | UTC clock, flag settings and day boundaries for the dashboard |
| `werdy_private.cohort_create`, `cohort_appoint`, `cohort_dismiss`, `cohort_list` | `cohorts.sql:957` to `:997` | Owner tools, no client grant. Run with `cargo xtask cohort` (`crates/xtask/src/cohort.rs`, needs `psql` and `SUPABASE_DB_URL`) |

#### Who becomes what

* Personal code: the other person enters it with `werdy_code_request` and picks a role; on accept the share starts. Share codes can no longer be redeemed (#303).
* Watch request `watch_me` from A to B: on accept, B watches A. `watch_them` from A to B: on accept, A watches B.
* Cohort consent: a request sent with cohort Support and accepted as cohort gives `werdy_shares.cohort_consent = true`. Only then can the watcher put the student in a cohort.
* Student: a person placed in a cohort by a watcher of that cohort (`werdy_cohort_set_student`). Every watcher of the cohort can then read and write their deeds and notes, never marks. The student cannot revoke a cohort watcher.
* A mentor enters the other person’s personal code and chooses the co mentor role and cohort. Once the recipient accepts, they become a watcher of that cohort. The first mentor of each cohort is appointed by the owner with `cargo xtask cohort add-mentor`.
* Whether a student should see their cohort's watchers is `___` (flagged in decision 0053 point 6 and in the SQL comment above `werdy_my_cohort`). Today `werdy_my_cohort` returns them.

### SQL tests

`supabase/tests/*.sql`: each runs as the database owner inside `begin`, fakes users in `auth.users`, switches role with `set local role authenticated` and JWT claims, asserts in `do $$` blocks, and rolls back. Files: `sync.sql`, `sharing_checks.sql`, `watch_request_checks.sql`, `delete_account_checks.sql`, `push_checks.sql`, `keep_alive_checks.sql`, `cohort_checks.sql`, `cohort_invite_checks.sql`, `cohort_flag_context_checks.sql`, `cohort_starter_checks.sql`, `cohort_starter_tie_checks.sql`, `cohort_starter_upgrade_checks.sql`, `starter_note_aliases.sql`, `day_boundary_checks.sql`, `flag_warning_checks.sql`, `flag_boundary_compatibility_checks.sql`, `flag_push_retry_checks.sql`, `flag_scan_gap_checks.sql`, `flag_scan_claim_order_checks.sql`, `flag_device_poll_checks.sql`, `dead_share_tables_checks.sql`.

They run in `.github/workflows/sql-tests.yml` on pull requests that touch `supabase/**`: `supabase start` on the real Supabase Postgres image applies every migration in file name order, every migration the pull request adds or changes is run again (rerun safety; a manual run with no base branch reruns the two newest), then every test file runs with `psql -v ON_ERROR_STOP=1`. Nothing touches the live project. Locally the same steps need the Supabase CLI and Docker.

### Deploy

`.github/workflows/supabase-deploy.yml` runs on push to `main` when `supabase/migrations/**`, `supabase/functions/**`, the core, store, sync or flag scan crates, `Cargo.lock` or the workflow change. Job `migrations`: `supabase db push --dry-run`, then `supabase db push --yes` against `SUPABASE_DB_URL`. Job `functions`: builds the flag scanner wasm (`.github/actions/flag-scan`) and deploys every Edge Function (`push-send` and `flag-scan` with `--no-verify-jwt`). So a migration goes live the moment its pull request merges (decision 0044). Read the migration and its SQL tests before merging.

Edge Functions: `supabase/functions/push-send` (web push for prayer reminders and flag warnings, `core.ts` tested by `core.test.ts`), `supabase/functions/flag-scan` (wasm flag rules, `work.mjs` tested by `scan.test.mjs`).

## 6. Styling

* `crates/werdy-app/assets/tokens.css`: CSS custom properties. Themes by `data-theme` on `.werdy-root`: `light` (`:11`), `dark` (`:38`), and `system` following `prefers-color-scheme` (`:63`). Colour tokens: `--bg`, `--surface`, `--surface-muted`, `--track`, `--border`, `--border-strong`, `--text`, `--text-muted`, `--primary`, `--primary-soft`, `--on-primary`, `--mark-done`, `--on-mark-done`, `--mark-partial`, `--on-mark-partial`, `--mark-missed`, `--on-mark-missed`, `--mark-open`, `--danger`, `--qr-ink`, `--qr-paper`, `--overlay`, `--overlay-opacity`. Shared (`:91`): font (`--font-family`, IBM Plex Sans Arabic), sizes (`--size-caption` to `--size-headline`), weights, `--touch-min` 48px, mark sizes, `--rail-width`, gaps (`--gap-xs` 4 to `--gap-l` 16), `--page-gutter`, `--content-max`, radii (`--radius-control`, `--radius-card`, `--radius-pill`), strokes. Values come from `docs/design/tokens.md`; change that file first.
* `crates/werdy-app/assets/app.css` (about 3100 lines): tokens only, no raw colours. Sections by comment: page frame (`:52`), warning banner (`:143`), rail and bottom bar items (`:282`), header (`:334`), note button and noted rows (`:677`), today card (`:899`), sheet (`:1001`), mark buttons (`:1251`), reports (`:1350` to `:1972`), buttons (`.primary-button`, `.secondary-button`, `.danger-button` at `:2087`), `.editor-input` (`:2184`), settings (`.settings-screen` `:2429`, `.settings-card` `:2445`, `.settings-row`, `.card-title` with icon `:2470`, `.settings-choice`, `.settings-help`, `.settings-location` `:2600`), share code and QR (`:2627`), Support screens (`:2656`, canvas look `:2986`). Breakpoints: side rail from 840px.
* Style tests in `src/style_check.rs`: contrast of text and background pairs in both themes, every colour token in `tokens.md` matches `tokens.css`, `app_css_uses_no_raw_colours`, responsive rules for phone, tablet and wide, touch size and visible focus, 44px tap area on the sheet, bottom nav above the sticky strip, type sizes, reminder switch, direction flips follow the app language, compact week signs.
* Settings guard: `every_settings_button_and_text_field_has_a_style_class` in `src/ui/settings.rs:191` (section 3).
* Icons in `src/ui/icons.rs`: `CheckIcon`, `HalfIcon`, `CrossIcon` (mark shapes), `ChevronBack`, `ChevronForward`, `FoldChevron`, `NoteIcon`, `PencilIcon`, `PlusIcon`, `InfoIcon`, and `LineIcon { path }` (`:153`, a 24 by 24 stroke icon). The shared path set is `icons::line` (`:162`): `SHEET`, `CHART`, `CHECKLIST`, `GEAR`, `PEOPLE`, `PERSON`, `BELL` (Android and wasm only), `FLAG`, `DOWNLOAD` (wasm only), `SHARE`, `GLOBE`, `DIGITS`, `MOON`, `CALENDAR`, `PIN`. All icons use `currentColor`.

## 7. Text

* Files: `locales/ar/*.ftl` and `locales/en/*.ftl`, one per feature: `common`, `sheet`, `starter`, `starter-sets`, `reports`, `deeds`, `first-run`, `settings`, `reminders`, `sharing`, `cohort` (Support, flag warnings, mentor codes), `whats-new`. Navigation words: `nav-sheet`, `nav-reports`, `nav-deeds`, `nav-settings`, `nav-label` in `common.ftl`, `nav-support` in `cohort.ftl`. `nav-label` is also defined in `deeds.ftl` (a duplicate key; which copy wins at load is `___`, flagged).
* Loading: `src/i18n.rs` lists every file with `include_str!` in `ARABIC` (`:68`) and `ENGLISH` (`:82`). A new `.ftl` file must be added there. `Texts::load` (`:224`) builds four bundles (two languages times two digit styles). `Texts::get` shows the key itself when a key is missing.
* Use in components: `let i18n = use_i18n();` then `i18n.t("key")`, `i18n.t_with("key", &[("name", FluentValue::from(x))])`, `i18n.num(n)` for digits. `format_digits` rewrites displayed digits for the Arabic Indic setting; stored numbers stay western.
* Arabic is the default and right to left (`Language`, `:33`). `dir` and `lang` are set on `.werdy-root`.
* Parity test: `every_arabic_key_exists_in_english_and_the_reverse` (`i18n.rs:425`). Other text tests: `fluent_copy_has_no_streak_or_badge_terms` (`:445`), `sharing_role_copy_says_support_not_watcher` (`:459`), `every_slot_and_group_has_a_name_in_both_languages` (`:501`), `a_missing_key_shows_the_key`, plural and digit tests.

## 8. What's new

* Data: `data/whats-new.json`, `releases` newest first, each with a version and feature groups containing locale keys. The current release is 0.8.0.
* Text: `locales/ar/whats-new.ftl`, `locales/en/whats-new.ftl` (`whats-new-title`, `-version`, `-close`, `-region`, and `whats-new-X-Y-Z-<topic>` per note).
* Logic: `src/whats_new.rs`: `load` (parses and rejects duplicate versions), `notes_to_show(releases, seen, current, max)` opens the card when a release newer than `last_seen_version` is available for this build. It includes up to three releases with earlier versions folded.
* State: `AppState::show_whats_new_on_open` (`state/first_run.rs`, normal mode only, called from `start_app_state`), `dismiss_whats_new`, `acknowledge_whats_new` (never lowers a saved version). First run records the version without showing a card.
* Render: `src/ui/sheet.rs:142`, a `sheet-notice whats-new` section on the sheet; Got it calls `actions.change(AppState::acknowledge_whats_new)`.
* Tests: `whats_new.rs` (`versions_parse_strictly_and_order_numerically`, `missed_notes_obey_seen_current_and_cap`, `empty_notes_do_not_consume_cap_and_input_is_sorted`, `bundled_releases_are_valid_ordered_translated_and_cover_current_version` at `:131`, `malformed_release_data_returns_error`), `state/tests/mod.rs` (first run, legacy user, never lowered), `ui/mod.rs:170` (`demo_never_shows_or_records_whats_new`).
* Releasing: bump `crates/werdy-app/Cargo.toml` version, add the release to the JSON and its keys to both `.ftl` files; the bundled release test requires the current version to be covered.

## 9. Tests and gates

| Kind | Where |
| --- | --- |
| Core rules | `crates/werdy-core/tests/*.rs` (scoring, reports, flags, notes, Hijri, schedules) and unit tests in `src/` |
| Other crate tests | `crates/werdy-calendar/tests`, `werdy-data/tests/starter_sets.rs`, `werdy-store/tests`, `werdy-reminders/tests/schedule.rs`, `werdy-flag-scan/tests/scan.rs`, `werdy-sync/tests/sync.rs` (uses `FakeBackend`), `werdy-sync/tests/supabase_live.rs` (`#[ignore]`, needs `WERDY_SUPABASE_URL`, `_KEY`, `_TOKEN`), `werdy-sync/src/supabase/tests.rs` |
| App unit tests | `#[cfg(test)]` modules in `crates/werdy-app/src`: `state/tests/` (largest), `account/tests.rs`, `cohort/tests.rs`, `reminders/tests.rs`, `ui/context.rs`, `ui/sharing.rs`, `ui/cohort.rs`, `ui/cohort_live.rs`, `ui/rail.rs`, `ui/settings.rs`, `i18n.rs`, `style_check.rs`, `pwa_check.rs`, `whats_new.rs` |
| App browser tests | `platform/browser_tests.rs`, run with `wasm-bindgen-test` in headless Chrome in CI |
| App integration tests | `crates/werdy-app/tests/branding.rs` (icons, manifest, launcher label) |
| JS tests | `crates/werdy-app/tests/counter-input.test.mjs`, `google-signin.test.mjs`, `push.test.mjs` (`node --test`; not listed in `ci.yml`, so how and when they run is `___`, flagged). `scripts/tests/service-worker.test.mjs` and `offline-smoke.mjs` (CI), `supabase/functions/flag-scan/scan.test.mjs`, `push-send/core.test.ts` (CI) |
| SQL tests | `supabase/tests/*.sql` (section 5) |
| Shell | `scripts/tests/backup.sh` (backup workflow) |

Common helpers:

* `started(store)` in `state/tests/mod.rs`: seeds `five_prayers` on 2026-10-27 into an empty store and returns `AppState::start`.
* `MemoryStore` (`werdy-store`), `MemoryVault` (`account/storage.rs:112`), `AccountStore::open(Rc::new(MemoryStore::default()), Rc::new(MemoryVault::default()), enabled)`.
* `FakeBackend::new(now)` (`werdy-sync/src/fake.rs`), with `set_time` and `fail_next_push`.
* `FakeCohorts::demo(today, english)` (`cohort/fake.rs`) for Support screens.
* `I18n::for_tests(texts, language)` (`ui/context.rs:38`); `Texts::load()`.
* Dioxus component tests mount a small harness that provides `Rc<Texts>`, `Signal<AppState>` and other context (see `ui/cohort.rs` tests).

`cargo xtask gates` (`crates/xtask/src/gates.rs`) runs, in order: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --exclude xtask`, `cargo test -p xtask` (xtask is tested alone because Windows will not overwrite the running `xtask.exe`, #371), `cargo clippy -p werdy-app --target wasm32-unknown-unknown --all-targets -- -D warnings`. `--android` adds the Android clippy and `dx build --android`. It leaves out the headless Chrome tests. A test (`every_gate_is_a_command_ci_runs`) checks each gate appears in `ci.yml` or `android-debug.yml`. To build a debug APK in GitHub, open Actions, choose Android debug APK, then Run workflow. Run `cargo xtask disk` before a large build.

CI workflows:

| Workflow | Trigger | Does |
| --- | --- | --- |
| `ci.yml` | push to `main`, every PR | `check` runs the Rust, JavaScript and headless Chrome tests. `webkit` checks safe areas, builds the web release and tests offline saves and Reports in WebKit and Chromium. On `main` it also runs the Chrome offline smoke test and uploads the tested build. `pages` deploys that artifact after both jobs pass. |
| `android-debug.yml` | manual dispatch | Runs Android clippy, builds the debug APK for ARM64 phones and uploads it. |
| `sql-tests.yml` | PRs touching `supabase/**` | Section 5 |
| `supabase-deploy.yml` | push to `main` on server paths | Section 5 |
| `release.yml` | tag `v*` | Signed APK, `cargo xtask apk inspect`, GitHub pre release (0065) |
| `landing-rebuild.yml` | release marked stable, manual | Posts to the Vercel deploy hook in the secret `VERCEL_LANDING_DEPLOY_HOOK`; skips with a notice when it is unset |
| `backup.yml` | daily cron | Encrypted database dump |
| `keep-alive.yml` | daily cron | Calls `werdy_ping` so the free project does not pause |
| `push-setup.yml` | manual, `main` only | Push keys and Cron setup |

## 10. Design docs

* `docs/design/tokens.md`: the token source (colour table checked by `style_check.rs`, type, spacing, radii, breakpoints).
* `docs/design/settings-redesign/`: `README.md` is the implementation brief approved 2026-12-01; twelve mockups (`Main`, `Settings`, `SupportMe`, `SupportThem`, `AddSheet`, `JoinSheet`, `Notifications`, `Appearance`, `Location`, `Account`, `Install`, `InstallIphone`, all `.dc.html`). Ticket 1 (icon bottom bar and rail with a Settings item) landed in `e6e8ebb`. Open points in the brief: one code field for share and invite codes, a Sync now row (no manual sync action exists), where Support lives for a student.
* `docs/decisions.md` (newest first):
  * 0056 Android asks for flag warnings on a timer, with no push service
  * 0055 Deeds carry a weight, and a late catch up can lift yesterday
  * 0054 Notes cover chosen deeds, not the whole day
  * 0053 Cohorts, and a watcher with admin rights over a cohort's students
  * 0052 An older build keeps syncing past rows it cannot read
  * 0051 How the v2 schedules and groups meet data people already have
  * 0050 A late sign up may mark the week before
  * 0049 The five prayers block is built on the congregation deed
  * 0048 Prayer on time and in congregation stay two deeds in v2
  * 0047 Two new schedules: once a week, and when it comes up
  * 0046 A shorter daily sheet that still shows the whole day
  * 0045 Groups split "any time" on the daily sheet
  * 0044 Supabase changes deploy from CI on merge
  * 0043 Watch requests by email, both ways
  * 0042 Prayer reminders reach the web app as pushes of times the phone planned
  * 0041 The five fard prayers come from the five prayers starter set
  * 0040 Counted deeds use done, a typed count, and missed
  * 0039 Watchers see day note text
  * 0038 Reminders: when they fire
  * 0037 All five prayer times, for reminders
  * 0036 Android saves the same JSON as the web, in a private file
  * 0035 Dioxus stays the UI stack on Android, after the sign in spike
  * 0034 Demo data behind ?demo
  * 0033 A watcher sees the day note text
  * 0032 Umm al Qura for Saudi Arabia
  * 0031 GitHub Pages hosts the web app
  * 0030 Our own Fajr calculation, Egyptian method by default
  * 0029 Dioxus, web first, for the MVP
  * 0028 A day note with an optional excuse credit
  * 0027 Supabase Free tier accepted, with our own backups
  * 0026 Consistency instead of streaks; no badges
  * 0025 Translations in Fluent files, one per language per feature
  * 0024 Built for change: tokens, strings and data, never hard coded
  * 0023 Dark mode in v1
  * 0022 Phones, tablets and the web, one responsive design
  * 0021 Any past day can be marked; late marks are flagged
  * 0020 Deed changes apply from today on; past scores never move
  * 0019 Starter deed sets are our own writing
  * 0018 v1 scope
  * 0017 v1 ships on Android and the web; iOS comes last
  * 0016 A free managed backend until the MVP, behind a seam
  * 0015 Local first; Google sign in only for sync and sharing
  * 0014 Arabic first, English second
  * 0013 Today is shown apart from finished days
  * 0012 v1 reports, and werdy is never a competition
  * 0011 A partial mark is a count when the deed has a target
  * 0010 A werdy day ends at real Fajr
  * 0009 v1 schedules: daily, weekdays, Hijri ranges
  * 0008 Every deed weighs the same in v1
  * 0007 Deeds have a time slot and a fixed category
  * 0006 v1 is for the owner and family, each on their own phone
  * 0005 Design before code
  * 0004 Three state marks per deed
  * 0003 Dual MIT OR Apache 2.0, copyright Ahmed Hossam
  * 0002 Rust
  * 0001 Independent clean room app
* `docs/context/`: `werd-behaviour.md` (the app werdy replaces and its statistics bug), `owner.md`, `account-sync.md`, `supabase-sync.md`, `sharing.md` (watch flow), `cohorts-backend.md` (cohort tables and checks), `web-push-setup.md`, `backups.md`, `android-testing.md`, `agent-cli-proposal.md` (why `cargo xtask`), `arabic-wording-audit.md`, `ux-research.md`, this file, and `sessions/` (one note per session topic, newest dated 2026-12-01: settings redesign, whats new 0.5.0, xtask clean merged, async save, prayer grid period).
* Also: `docs/prd.md` (what the web MVP does today), `docs/agents/` (issue tracker, triage labels, domain docs), `docs/store/` (Play Store drafts), `CONTEXT.md` (glossary).

## 11. Where to change X

| Task | Steps |
| --- | --- |
| Add a screen | Add a `Screen` variant in `state/navigation.rs`; render it in the `match` in `ui/mod.rs:466` and give it a `main` class at `:437`; write a component in a new or existing `src/ui/*.rs` and declare it in `ui/mod.rs`; open it with `actions.view(|s| s.show_screen(Screen::New))`. Check `show_screen` (`state/navigation.rs`) if it needs a return screen like `location_return`. Add tests in `state/tests/` |
| Add a nav item | Push a `NavItem` in `nav_items` (`ui/rail.rs:33`) with a locale key and a `line::` path; keep Settings last; update the tests in `rail.rs` |
| Add a string | Add the key to the same feature file in `locales/ar/` and `locales/en/` (the parity test fails otherwise). A new file needs an `include_str!` in both lists in `src/i18n.rs:68`. Use `i18n.t` or `i18n.t_with`. Follow the writing rules; Support role copy says Support, not watcher |
| Add an icon | Add a `pub const` path to `icons::line` (`ui/icons.rs:162`), drawn on a 24 by 24 grid for a 1.8 stroke; use `LineIcon { path: line::NAME }`. Gate it with `#[cfg]` if only one platform uses it, or clippy flags dead code |
| Add an RPC | New migration with the SQL function (`security definer`, `set search_path = ''`, `werdy_private.share_caller()`, revoke from `public, anon, authenticated`, grant to `authenticated`, `notify pgrst, 'reload schema'`); SQL test in `supabase/tests/`; Rust wrapper in `crates/werdy-sync/src/supabase/*.rs` with a test in `supabase/tests.rs` or the file's tests; map new error messages in `check_rpc_status` (`supabase.rs:292`); app side add a `Request` and `Reply` arm in `account/sharing.rs` (or `cohort::live::Request` and `account/cohort.rs`) |
| Add a migration | New file `supabase/migrations/YYYYMMDDHHMMSS_name.sql` named after the newest one; never edit one already on `main`; make it safe to rerun (CI reruns the two newest); to change a function copy it whole with `create or replace` and repeat its grants; add checks in `supabase/tests/`. It deploys live on merge |
| Add a style | Use tokens only (`var(--...)`), put rules in the matching section of `assets/app.css`; a new colour goes first in `docs/design/tokens.md`, then both themes in `assets/tokens.css`; give every settings `button` and `input` a class; keep 44px touch targets and visible focus; check right to left |
| Add a release note | Section 8 |
| Add a recurring job | A `cargo xtask` subcommand with tests, through an issue (`AGENTS.md` section 7) |

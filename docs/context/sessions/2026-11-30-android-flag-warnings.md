# 2026-11-30: Android flag warnings while the app is closed (#238)

## Asked

The orchestrator session asked for the last open part of #238: Android users get flag warnings as a system notification even when the app is closed, with no Google services needed (#85), and no new credentials if possible.

## Decided

* Transport: no push service. A JobScheduler job (every 30 minutes, 10 minute flex, network required, persisted) asks the server for new warnings and posts local notifications. JobScheduler is a platform API, so no WorkManager dependency was added. Decision 0056.
* The job does not share the account session. Supabase rotates refresh tokens, so two refreshers would sign each other out. Instead the signed in app gets a random device token from `werdy_flag_device_register`, and the job sends only that token. The server keeps the hash, five phones per person.
* The server decides what is new (`werdy_flag_device_poll`): made after the phone registered, not dismissed, warnings switched on, not yet reported shown by that phone. The phone reports shown ids on the next poll.
* The permission sheet opens only when the person taps "turn on notifications on this phone" in Settings. Turning it off and signing out forget the token.

## Files

* `supabase/migrations/20261202110000_flag_device_poll.sql`, `supabase/tests/flag_device_poll_checks.sql`
* `crates/werdy-app/src/android/src/main/java/com/ahmedhossam/werdy/warnings/FlagAlerts.kt`, manifest, consumer rules, README
* `crates/werdy-app/src/phone_warnings.rs` (pure parts and tests), `platform/android_warnings.rs`, `platform/android_bridge.rs`, `platform.rs`, `platform/android_reminders.rs` (saves texts), `account/mod.rs` (sign out), `account/sharing.rs`, `ui/flag_warnings.rs`, `ui/sharing.rs`
* `crates/werdy-sync/src/supabase/warnings.rs`
* `locales/ar/cohort.ftl`, `locales/en/cohort.ftl`, `docs/decisions.md`

## Pending

* Not checked on an emulator or phone. The README lists the checks, including `adb shell cmd jobscheduler run -f com.ahmedhossam.werdy 2238`.
* The SQL checks run only in CI (no local Supabase here).

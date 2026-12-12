# Android reminders and Google sign in

Reminders use Android platform APIs. Sign in adds Credential Manager and Google
Identity. Versions are pinned to credentials 1.3.0, credentials play services auth
1.3.0, googleid 1.1.1 and kotlinx coroutines android 1.8.1, to work with Kotlin
2.0.20. The module targets compile SDK 35, minimum SDK 24 and Java 17. Dioxus 0.7.10
build supplies its Kotlin compiler, currently 2.0.20.

One Rust FFI block describes all bridge classes for this library path. The generated
constructor assumes the Gradle namespace, so Rust uses the shared activity class
loader helper with each class's full package name instead. `GoogleSignin` lives
in `com.ahmedhossam.werdy.signin`. It starts Credential Manager, returns at once,
and is polled every 300 ms, for at most 120 seconds. It cancels when its Rust
request is dropped. Google gets the SHA 256 hex of a random raw nonce. Supabase
gets the raw nonce. Neither error replies nor logs include credentials.

Rust constructs `Reminders(Activity)` with the activity class loader because of
Dioxus issue #5629. String methods become `Result<String, String>` in Rust.
A worker coalesces saves, plans today and tomorrow, formats Fluent text, and calls
`schedule`. The WebView does not wait for alarm replacement or reminder preference writes.
Start, each successful save, and the watcher crossing a werdy day refresh the plan.

The JSON object has `channel_name` and a `notifications` array. Each entry has
`id`, `epoch_millis`, `title` and `body`. An empty array cancels all alarms.
`schedule` validates the incoming list, cancels previous pending intents, saves
the new list with a synchronous SharedPreferences commit, then arms future alarms.
The next refresh retries a failed replacement. Boot restores the last committed list.

The device reminder switch defaults to on for existing installations. Turning it off cancels queued alarms. Saves still update the reminder plan while the switch is off. Turning it on arms future entries in the latest plan. Boot and delivery both check the switch.

Methods return `{"ok":true}`, `{"allowed":true,"enabled":true}` or `{"error":"reason"}`.
`requestPermission` queues the Android permission sheet on the main thread and
returns before the answer. Settings polls `permission` while visible. Permission
includes both app access and channel access. The phone's notification settings
may be needed after denial. No permission sheet opens on app start.

The receiver loads the current saved entry before delivery so a stale alarm
cannot post old text or a removed reminder. Stable id hashes give request codes;
intent data separates hash collisions. Notifications use both a stable tag and id.
Tapping opens the app. The channel id is `reminders`, at default importance.
Its visible name comes from Fluent. The small icon is our own vector bell.

`setAndAllowWhileIdle` uses inexact `RTC_WAKEUP` alarms, with no exact alarm
permission. Android can delay or batch delivery in Doze. The boot receiver restores
only future entries after `BOOT_COMPLETED` or `MY_PACKAGE_REPLACED`. Both receivers
stay private; system broadcasts can reach a receiver with `exported="false"`.

Only the saved two day plan survives while the app is closed. Boot restores that
plan, not a new Rust plan. Open the app again to extend it. Clock changes and a
new device time zone need an app restart. A clock minute skipped by a DST jump
omits only that notification; a repeated minute resolves to one occurrence.
If midnight is skipped, the day anchor uses midnight expressed with the offset
before the gap.

## Emulator checks for the orchestrator

1. Build the library through Dioxus and inspect the merged manifest. Confirm the
   bridge class and receivers also survive release shrinking.
2. Enable a prayer slot, check delay choices, remove location, and follow the
   location prompt. Test a clock slot and a deed time. Cancel the deed editor,
   then reopen it and confirm no reminder changed.
3. On API 33 or newer, deny and allow notification permission. Confirm the button
   follows the answer. Disable the channel in system settings too. On API 24 or
   25, no permission sheet should appear and notifications should still post.
4. Set a future reminder, close the app, and check the notification and its tap.
   Mark Done or disable the reminder before delivery and check cancellation.
   Partial must still notify. Repeated saves must leave one alarm per stable id.
5. Check Arabic and English titles, deed names, long lists, and the small icon.
6. Reboot and replace the package. Future saved alarms return, past ones do not.
   Test Doze and remember delivery is inexact. Test DST and a time zone change.
7. Leave the app open across midnight and Fajr, then confirm the plan refreshes.
   Reopen after more than two days and confirm planning starts again.

## Flag warnings while the app is closed

`com.ahmedhossam.werdy.warnings.FlagAlerts` runs the background warning check
(#238, decision 0056). Rust calls `enableWarnings`, `disableWarnings`,
`warningTexts` and `warningStatus`; the names differ from the other classes
because one FFI block makes one Rust function per method name.

`enableWarnings` takes `url`, `key` and a 64 character hex `token` from
`werdy_flag_device_register`, saves them, and schedules a persisted
JobScheduler job (id 2238) every 30 minutes with a 10 minute flex, network
required. Nothing here needs Google services. The job posts to
`werdy_flag_device_poll` with only the token and the ids it showed last time,
posts one notification per warning (tag `flag:<id>`, channel `flag-warnings`),
and saves those ids for the next call. A reply with code 42501 means the server
forgot the token, so the job cancels itself. `disableWarnings` cancels the job,
clears the token and calls `werdy_flag_device_forget` on a background thread.
Sign out calls it too.

The reminder worker sends `warningTexts` on every save, so a closed app posts
the texts in the app language. A watcher's notification never names the
student. Without notification permission the job reports nothing as shown, so
the warnings arrive once the person allows notifications.

### Emulator checks for warnings

1. Sign in as a cohort student, turn on phone notifications in Settings, and
   check the permission sheet on API 33 or newer.
2. Run the job at once with
   `adb shell cmd jobscheduler run -f com.ahmedhossam.werdy 2238` after a flag
   warning is made, with the app closed. Check the text in Arabic and English.
3. Run it again and confirm no second notification. Dismiss a warning in the
   app before a run and confirm it is not posted.
4. Sign out and confirm `adb shell dumpsys jobscheduler` no longer lists job 2238.

## External links

`ExternalLinks.openUrl` accepts `https://` URLs with a host and sends a browsable
`ACTION_VIEW` intent on the UI thread. It returns JSON with `ok` or a generic
`error`. Check the Settings links on Android with and without a handler.

## Launcher icon

`LauncherIcon` (`com.ahmedhossam.werdy.launcher`) takes
`{"palette":"sky","palettes":["gold",...]}`, with the default palette first,
and returns `{"ok":true}` or `{"error":"reason"}`. It only stores the request.
When werdy's activity stops, it turns on the alias
`com.ahmedhossam.werdy.icon.<palette>` and turns off the others with
`DONT_KILL_APP`, the new one first, so the app always has a launcher entry.
An alias that the app never changed keeps the manifest state, where only the
default palette is on. Rust skips the call when the palette has not changed.

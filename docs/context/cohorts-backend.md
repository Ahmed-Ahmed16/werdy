# Cohorts backend (decision 0053, tickets #232, #233, #234, #242)

Migration: `supabase/migrations/20261201000000_cohorts.sql`. Checks: `supabase/tests/cohort_checks.sql`. Sync side: `crates/werdy-sync/src/cohort.rs` and `crates/werdy-sync/src/supabase/cohort.rs`. Owner tool: `cargo xtask cohort`.

## How it works

Deeds, rules, marks and notes are rows in each person's change stream, not tables. So, as with sharing, no client role can touch the new tables. Every access goes through a function that checks `auth.uid()`.

* A cohort has at most N watchers. N is the `cohort_watcher_limit` setting (3). A trigger refuses a watcher over it, whoever inserts. If the setting row is missing the code falls back to 3.
* A student is in at most one cohort (`werdy_cohort_students`, primary key on the student). A watcher sets it with `werdy_cohort_set_student`. Assigning or moving a student requires a watch request in which the student and the assigning mentor both chose cohort Support. A watcher of the current cohort can remove the student. The student has no function to change it.
* A cohort watcher reads a cohort student's stream with `werdy_watch_pull`, the same call a share uses.
* `werdy_watcher_push` writes deeds, rules and legacy day notes into one student's stream. For legacy day notes, the last accepted edit wins. `werdy_cohort_push` writes deeds and rules once into the cohort log and into every student's stream. A student who joins later gets the log replayed. A mark, a setting, or a null row (a hard delete) is refused.
* `werdy_watcher_save_deed_note` saves a deed note for one student when the stream cursor still matches the picker. If the student's records changed, Support must refresh before saving again. `werdy_watcher_archive_deed_note` archives the exact note Support read.
* Watcher operations use an install that starts with `cohort_`. Deed ids under that install are locked for the student: `werdy_sync_push` refuses an edit of one (error 403, `SyncError::Locked`). A student's own phone can not use a `cohort_` install. When a watcher takes a student out of the cohort, the locks go and the copies stay.
* The student can not revoke a cohort watcher (`werdy_share_revoke` refuses). Family shares are unchanged.
* The dashboard and warning job read `under_logged_percent` (50) and `flag_run_days` (2). The app gets the number of days to upload from `boundary_days_ahead` (7).

* **Invite codes** (`20261201000100_cohort_invites.sql`): a watcher makes a one time code with `werdy_cohort_invite_create`, lists unused ones (no codes) with `werdy_cohort_invite_list`, and anyone signed in redeems it with `werdy_cohort_invite_redeem`. A full cohort refuses the redeem and the code stays unused.

## Owner steps

1. Merge PR #241 first, then the cohorts PR. The migration deploys on merge to `main`.
2. Each mentor signs in to werdy once, so an account exists.
3. Put `psql` on `PATH` and set `SUPABASE_DB_URL` to the PostgreSQL URL.
   Prefer a URL without a password and keep the password in the libpq password
   file. Use `~/.pgpass` on Unix, `%APPDATA%\\postgresql\\pgpass.conf` on Windows,
   or point `PGPASSFILE` at your file. An existing Supabase URL with a database
   password still works. The tool passes that password through the `psql`
   environment. A connection failure reports the failed step. Check the URL and
   credentials before retrying.

   Create the cohorts and appoint the first mentor of each. Further mentors
   can join with an invite code from the app.

```powershell
cargo xtask cohort create "Cohort 1"
cargo xtask cohort add-mentor "Cohort 1" mentor@gmail.com
cargo xtask cohort list
```

4. A mentor and a student connect with a watch request (the mentor asks, or the student enters the mentor's email), the other side accepts, then the mentor puts the student in the cohort in the app.

## Running the checks

Run `supabase/tests/cohort_checks.sql` as database owner on a test database, after all migrations. It rolls back. The checks were also run against an in memory Postgres (PGlite) with a stub `auth` schema, which also passed the existing sharing and watch request checks.

## Open

* Whether a student sees the watchers is `___` in 0053. `werdy_my_cohort` returns them for now.

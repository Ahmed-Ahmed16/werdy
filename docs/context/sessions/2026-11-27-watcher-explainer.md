# 2026-11-27: how the watcher feature works

## Asked

How sharing with a watcher works now, and whether one person can watch several people.

## Found

* A share starts in one of two ways. A share code: ten characters, used once, expires after 24 hours, at most five unused per owner, ten wrong tries an hour blocks the watcher. Or a watch request by Google email: "Ask them to watch me" (`watch_me`) or "Ask to watch them" (`watch_them`). The other person accepts or declines. Requests expire after 30 days, at most five waiting per sender. Two matching requests that cross create the share at once.
* Every send replies `ok`, even for unknown emails. No email is actually sent; the receiver sees the request in the app.
* The watcher sees the owner's sheet and reports, read only, with the same scoring as the owner, including note text (ADR 0039). Location and prayer method never leave the owner's phone. Watched data lives only in memory in `WatchView` and refreshes every 30 seconds.
* Revoke (owner) or leave (watcher) deletes the share and every waiting request between the two people. The watcher's next read is refused and the view disappears.
* One person can watch many owners, and one owner can have many watchers. Shares are one row per `(owner, watcher)` pair with no cap. The app opens one watched person at a time (`view: Option<WatchView>` in `crates/werdy-app/src/ui/sharing.rs`); there is no combined view.

Sources: `docs/context/sharing.md`, `supabase/migrations/20261029000000_sharing.sql`, `supabase/migrations/20261111000100_watch_requests.sql`.

## Decided

* Session notes are saved to `docs/context/sessions/` on wrap up (rule added to `CLAUDE.md`). Second_brain stays read only from werdy.

## Files changed

* `CLAUDE.md`: session notes rule.
* `docs/context/sessions/2026-11-27-watcher-explainer.md`: this note.

## Pending

* `supabase/tests/watch_request_checks.sql` has not been run against a Supabase project.
* Done on the owner's word: removed worktrees `v2-move-safe`, `merge-prep-e0d0f4`, `v2-known-issues-fd4672` and `bugs-sync-ios-d1d75c` (about 33 GB), and local branches `fix/move-skips-held-deeds` and `docs/whats-new-0-3-0` (both still on GitHub). Kept local branch `claude/leona-jin-gameplay-01c23b`, which git reports as not fully merged, and `research/web-push`, which has one commit with no PR.

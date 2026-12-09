# 2026-12-09: cohort invite cleanup (#303), app and sync part

## Asked

An orchestrator session asked for the app and sync part of #303 ("Remove the cohort invite code plumbing"): remove `Request::Invite` and `Request::Redeem`, `LiveCohorts.invite`, their handling in `ui/cohort_live.rs` and `account/cohort.rs`, the four sync client functions (`create_cohort_invite`, `list_cohort_invites`, `redeem_cohort_invite`, `redeem_share_code`) with their error mapping and tests, and the translation keys only they used. The server functions, any migration and `supabase/tests/cohort_invite_checks.sql` were out of scope.

## Found

The work was already on `main`, so this session changed no code and opened no pull request.

* Pull request #311 removed the old Support sections and the app callers. Pull request #315 removed the invite calls from the sync client, with the reply types and error mappings. Both are merged.
* The comment on #303 says the only step left is a server migration that revokes the four RPCs and adjusts their SQL checks. The issue stays open until installed releases no longer call them.
* A grep of `crates/` and `locales/` finds none of the removed names: `Request::Invite`, `Request::Redeem`, `LiveCohorts.invite`, `create_cohort_invite`, `list_cohort_invites`, `redeem_cohort_invite`, `redeem_share_code`.
* No translation key used only by the removed code is left. The remaining "invite" matches belong to live features (watch requests, email invites, the personal code). `whats-new-0-4-0-invite*` in the `whats-new.ftl` files is a historical release note, so it stays.
* `ShareCode` and `create_share_code` in `crates/werdy-sync/src/supabase/sharing.rs` are not on the removal list and are still in use. They were left alone.

## Files changed

Only this note.

## Pending

* The server migration for #303 (revoke `werdy_cohort_invite_*` and `werdy_share_redeem`, adjust `supabase/tests/cohort_invite_checks.sql`). Do it once no released app calls those functions.
* Gates, Codex and the debate review were not run, since there was no diff.

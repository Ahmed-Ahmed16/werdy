-- Remove the old invite functions (issue #303).
-- Watching now starts from a personal code (werdy_code_request), and mentors
-- add co mentors the same way. No current app build calls these four. The old
-- APKs (v0.1.0, v0.1.1 and v0.1.2) call werdy_share_redeem, and the owner
-- confirmed on 2026-12-11 that nobody uses them: everyone is on the web app.
-- The tables behind them stay. werdy_private.share_attempts is still the
-- personal code rate limit. No function reads the rows of cohort_invites,
-- cohort_invite_attempts or share_codes any more.
-- Safe to rerun: every drop is "if exists".
begin;
drop function if exists public.werdy_share_redeem(text);
drop function if exists public.werdy_cohort_invite_create(uuid);
drop function if exists public.werdy_cohort_invite_list(uuid);
drop function if exists public.werdy_cohort_invite_redeem(text);
notify pgrst, 'reload schema';
commit;

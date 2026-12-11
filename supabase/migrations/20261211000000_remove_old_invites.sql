-- Remove the old invite functions (issue #303).
-- Watching now starts from a personal code (werdy_code_request), and mentors
-- add co mentors the same way. No app build calls these four any more. The only
-- one that did is the v0.1.2 APK, which the owner confirmed nobody uses.
-- The tables behind them stay: werdy_private.share_attempts is still the
-- personal code rate limit, and the other tables hold only expired rows.
-- Safe to rerun: every drop is "if exists".
begin;
drop function if exists public.werdy_share_redeem(text);
drop function if exists public.werdy_cohort_invite_create(uuid);
drop function if exists public.werdy_cohort_invite_list(uuid);
drop function if exists public.werdy_cohort_invite_redeem(text);
notify pgrst, 'reload schema';
commit;

-- Drop the old share code and cohort invite tables (issue #451).
-- Since 20261211000000 no function redeems an old code or reads an invite.
-- werdy_share_create still made codes that nothing could redeem, and no app
-- build calls it, so it goes too. The rows of share_codes and cohort_invites
-- were cleared in 20261203000000; cohort_invite_attempts only held old
-- rate limit rows.
-- werdy_account_delete is the same as before, without the share_codes line.
-- Every other table that names a user cascades from auth.users
-- (supabase/tests/dead_share_tables_checks.sql checks this).
-- Safe to rerun: the function is replaced and every drop is "if exists".
begin;
create or replace function public.werdy_account_delete()
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare caller uuid := werdy_private.share_caller();
begin
    delete from public.werdy_push_reminders r using public.werdy_push_subscriptions s
        where r.subscription = s.id and s.owner = caller;
    delete from public.werdy_push_subscriptions s where s.owner = caller;
    delete from werdy_private.share_attempts a where a.watcher = caller;
    delete from public.werdy_shares s where s.owner = caller or s.watcher = caller;
    delete from public.werdy_sync_changes c where c.owner = caller;
    delete from public.werdy_sync_heads h where h.owner = caller;
    delete from auth.users u where u.id = caller;
    if not found then raise exception 'account not found' using errcode = '42501'; end if;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;
drop function if exists public.werdy_share_create();
drop table if exists werdy_private.share_codes;
drop table if exists werdy_private.cohort_invite_attempts;
drop table if exists werdy_private.cohort_invites;
notify pgrst, 'reload schema';
commit;

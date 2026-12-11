-- The old invite functions are gone (issue #303). Watching starts from a
-- personal code instead (personal_code_checks.sql). Run as the database owner
-- after every migration. Everything rolls back.
begin;
do $$
declare name text;
begin
    foreach name in array array[
        'public.werdy_share_redeem(text)',
        'public.werdy_cohort_invite_create(uuid)',
        'public.werdy_cohort_invite_list(uuid)',
        'public.werdy_cohort_invite_redeem(text)'
    ] loop
        if pg_catalog.to_regprocedure(name) is not null then
            raise exception 'old invite function still exists: %', name;
        end if;
    end loop;
    -- No overload under the same names either.
    if exists (select 1 from pg_catalog.pg_proc p join pg_catalog.pg_namespace n on n.oid = p.pronamespace
        where n.nspname = 'public'
            and p.proname in ('werdy_share_redeem', 'werdy_cohort_invite_create',
                'werdy_cohort_invite_list', 'werdy_cohort_invite_redeem')) then
        raise exception 'an old invite function name is still defined';
    end if;
    -- The personal code path that replaced them is still there.
    if pg_catalog.to_regprocedure('public.werdy_code_request(text,text,uuid)') is null then
        raise exception 'werdy_code_request is missing';
    end if;
end $$;
rollback;

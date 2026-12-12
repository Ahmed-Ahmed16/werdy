-- Run as database owner after all migrations. Reads only.
-- The old share code and invite tables are gone (issue #451), and an account
-- delete reaches every table that names a user through cascades.
do $$
declare missing text;
begin
    if pg_catalog.to_regclass('werdy_private.share_codes') is not null
        or pg_catalog.to_regclass('werdy_private.cohort_invites') is not null
        or pg_catalog.to_regclass('werdy_private.cohort_invite_attempts') is not null then
        raise exception 'an old share or invite table is still there';
    end if;
    if pg_catalog.to_regprocedure('public.werdy_share_create()') is not null then
        raise exception 'werdy_share_create is still there';
    end if;
    -- No function still names a dropped table: plpgsql would only fail when run.
    select pg_catalog.string_agg(p.oid::regprocedure::text, ', ') into missing
    from pg_catalog.pg_proc p
    where p.pronamespace in ('public'::regnamespace, 'werdy_private'::regnamespace)
        and p.prosrc ~ '\m(share_codes|cohort_invites|cohort_invite_attempts)\M';
    if missing is not null then raise exception 'functions still name a dropped table: %', missing; end if;
    -- Deleting a user removes or clears every row of ours that names them.
    -- Supabase's own auth tables are its business, so only our schemas count.
    select pg_catalog.string_agg(c.conrelid::regclass::text || '.' || c.conname, ', ') into missing
    from pg_catalog.pg_constraint c
    where c.contype = 'f' and c.confrelid = 'auth.users'::regclass
        and c.connamespace in ('public'::regnamespace, 'werdy_private'::regnamespace)
        and c.confdeltype not in ('c', 'n');
    if missing is not null then raise exception 'foreign keys to auth.users that neither cascade nor set null: %', missing; end if;
end $$;

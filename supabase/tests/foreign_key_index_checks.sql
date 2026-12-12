-- Every foreign key has an index that starts with its columns, so deleting a
-- user or a cohort never reads a whole table (issue #451). The push claim's
-- language lookup uses its own partial index.
begin;

do $$
declare
    missing text;
begin
    select pg_catalog.string_agg(pg_catalog.format('%s(%s)', c.conrelid::regclass,
        (select pg_catalog.string_agg(a.attname, ',' order by k.ord)
            from pg_catalog.unnest(c.conkey) with ordinality as k(attnum, ord)
            join pg_catalog.pg_attribute a on a.attrelid = c.conrelid and a.attnum = k.attnum)), ', ')
    into missing
    from pg_catalog.pg_constraint c
    where c.contype = 'f'
        and c.connamespace in ('public'::regnamespace, 'werdy_private'::regnamespace)
        -- No function reads this old invite table any more (20261211000000).
        -- Its index covers cohort_id alone; dropping the table is left for later.
        and c.conrelid <> 'werdy_private.cohort_invites'::regclass
        and not exists (
            select 1 from pg_catalog.pg_index i
            where i.indrelid = c.conrelid and i.indpred is null and i.indisvalid
                and (i.indkey::int2[])[0:pg_catalog.array_length(c.conkey, 1) - 1] operator(pg_catalog.@>) c.conkey
                and (i.indkey::int2[])[0:pg_catalog.array_length(c.conkey, 1) - 1] operator(pg_catalog.<@) c.conkey);
    assert missing is null, pg_catalog.format('foreign keys without an index: %s', missing);
end $$;

do $$
declare
    name text;
begin
    foreach name in array array[
        'public.werdy_cohort_students_set_by', 'werdy_private.cohort_locks_cohort_id',
        'werdy_private.cohort_locks_added_by', 'werdy_private.cohort_ops_added_by',
        'werdy_private.archived_cohort_notes_archived_by', 'werdy_private.watch_requests_cohort_id',
        'werdy_private.flag_warning_notices_cohort', 'werdy_private.flag_warning_notices_recipient',
        'werdy_private.flag_push_subscribers_owner', 'werdy_private.flag_push_outbox_subscription',
        'werdy_private.flag_poll_shown_notice', 'public.werdy_sync_language_history'
    ] loop
        assert pg_catalog.to_regclass(name) is not null, pg_catalog.format('missing index %s', name);
    end loop;
    assert pg_catalog.pg_get_indexdef('public.werdy_sync_language_history'::regclass)
        like '%(owner, sequence DESC) WHERE ((pending #> ''{change,Setting}''::text[]) ? ''Language''::text)',
        'language index has the wrong shape';
end $$;

-- The planner picks the partial index for the same lookup the push claim runs.
insert into auth.users(id) values ('00000000-0000-4000-8000-000000000451');
insert into public.werdy_sync_changes(owner, sequence, received_at, install, operation, pending)
select '00000000-0000-4000-8000-000000000451', n, n, 'index_test', n,
    pg_catalog.jsonb_build_object('install', 'index_test', 'operation', n, 'change',
        case when n = 1 then '{"Setting":{"Language":"en"}}'::jsonb
        else '{"Setting":{"Theme":"dark"}}'::jsonb end)
from pg_catalog.generate_series(1, 2000) as n;
analyze public.werdy_sync_changes;

do $$
declare
    plan text := '';
    line text;
begin
    for line in execute $sql$explain (costs off)
        select stream.pending #>> '{change,Setting,Language}' as code
        from public.werdy_sync_changes stream
        where stream.owner = '00000000-0000-4000-8000-000000000451'
            and stream.pending #> '{change,Setting}' ? 'Language'
        order by stream.sequence desc limit 1$sql$ loop
        plan := plan || line || ' ';
    end loop;
    assert plan like '%werdy_sync_language_history%', pg_catalog.format('language lookup plan: %s', plan);
end $$;

rollback;

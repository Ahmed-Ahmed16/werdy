-- Flag scans resume from a stored checkpoint (#260) and judge, in order,
-- the days a scan gap hid, so a late note warns once (#261).
begin;

-- The checkpoint is the worker's saved stream state, kept as text so no
-- client rounds its wide ids. `base_day` is the latest day the last completed
-- scan judged. `replay` holds the days judged since, while a scan is paused.
alter table werdy_private.flag_scan_progress
    add column if not exists checkpoint text,
    add column if not exists checkpoint_cursor bigint,
    add column if not exists base_day integer,
    add column if not exists replay jsonb;

-- Locks in the order a cohort move uses: cohort, head, membership, then the
-- lease. 'gone' means the lease or membership ended. 'stale' means the
-- stream head or the plan moved after the claim.
create or replace function werdy_private.flag_scan_lock(
    student uuid, cohort uuid, scan_lease uuid, scan_head bigint, plan_hash text)
returns text language plpgsql volatile set search_path = '' as $$
declare
    current_head bigint;
    current_plan_hash text;
begin
    perform 1 from public.werdy_cohorts c where c.id = cohort for share;
    if not found then return 'gone'; end if;
    select h.last_sequence into current_head from public.werdy_sync_heads h where h.owner = student for share;
    perform 1 from public.werdy_cohort_students s
        where s.owner = student and s.cohort_id = cohort for share;
    if not found then return 'gone'; end if;
    perform 1 from werdy_private.flag_scan_progress f
        where f.owner = student and f.lease = scan_lease for update;
    if not found then return 'gone'; end if;
    select pg_catalog.md5(pg_catalog.jsonb_build_array(
        p.first_day, p.boundaries, werdy_private.cohort_flag_settings() - 'now_ms')::text) into current_plan_hash
        from werdy_private.day_boundary_plans p where p.owner = student for share;
    if coalesce(current_head, 0) is distinct from scan_head or current_plan_hash is distinct from plan_hash then
        return 'stale';
    end if;
    return 'current';
end $$;

-- The warning rule for one judged day, unchanged from #259. The caller holds
-- the lock from flag_scan_lock.
create or replace function werdy_private.flag_scan_step(
    student uuid, cohort uuid, finished_day integer, run_start integer, qualified_day integer, observed_at bigint)
returns void language plpgsql volatile set search_path = '' as $$
declare
    earlier_start integer;
    earlier_end integer;
begin
    if run_start is null then return; end if;
    if finished_day is null or run_start > finished_day
        or (qualified_day is not null and qualified_day not between run_start and finished_day) then
        raise exception 'invalid flag run' using errcode = '22023';
    end if;
    select f.warned_run_start, f.last_flagged_day into earlier_start, earlier_end
        from werdy_private.flag_scan_progress f where f.owner = student;

    update werdy_private.flag_scan_progress f set last_flagged_day = greatest(f.last_flagged_day, finished_day)
        where f.owner = student;
    -- A shortened run may have already qualified on the previous scan. A run
    -- clipped by the scan limit has no known qualifying day.
    if earlier_start is not null and
        (run_start <= earlier_start or qualified_day is null or qualified_day <= earlier_end) then
        return;
    end if;
    update werdy_private.flag_scan_progress f set warned_run_start = run_start
        where f.owner = student;

    with recipients(person) as (
        select student union select w.watcher from public.werdy_cohort_watchers w where w.cohort_id = cohort
    ), notices as (
        insert into werdy_private.flag_warning_notices(student, cohort, recipient, run_start, created_at)
            select student, cohort, person, run_start, observed_at from recipients
            where werdy_private.flag_warnings_enabled(person)
            on conflict do nothing returning id, recipient
    )
    insert into werdy_private.flag_push_outbox(notice, subscription)
        select n.id, s.id from notices n join public.werdy_push_subscriptions s on s.owner = n.recipient
        join werdy_private.flag_push_subscribers p on p.subscription = s.id and p.owner = n.recipient
        on conflict do nothing;
end $$;

-- The #259 form judges only the latest day and keeps no checkpoint. It stays
-- so a worker deployed before this migration keeps working until replaced.
create or replace function public.werdy_flag_scan_finish(
    student uuid, cohort uuid, scan_lease uuid, scan_head bigint, plan_hash text,
    finished_day integer, run_start integer, qualified_day integer)
returns boolean language plpgsql volatile security definer set search_path = '' as $$
begin
    if werdy_private.flag_scan_lock(student, cohort, scan_lease, scan_head, plan_hash) <> 'current' then
        return false;
    end if;
    perform werdy_private.flag_scan_step(
        student, cohort, finished_day, run_start, qualified_day, werdy_private.cohort_server_time());
    return true;
end $$;

-- A stored checkpoint past the head cannot belong to this stream, so the
-- worker starts over from the first change. A student warned before
-- checkpoints existed has no base day, so the replay starts after the last
-- day a scan saw flagged.
create or replace function public.werdy_flag_scan_resume(student uuid, scan_lease uuid)
returns jsonb language sql stable security definer set search_path = '' as $$
    select case when f.checkpoint_cursor <= coalesce(h.last_sequence, 0)
            then pg_catalog.jsonb_build_object('checkpoint', f.checkpoint,
                'base_day', coalesce(f.base_day, f.last_flagged_day), 'replay', f.replay)
            else pg_catalog.jsonb_build_object('checkpoint', null,
                'base_day', f.last_flagged_day, 'replay', null) end
    from werdy_private.flag_scan_progress f
    left join public.werdy_sync_heads h on h.owner = f.owner
    where f.owner = student and f.lease = scan_lease
$$;

create or replace function werdy_private.flag_scan_keep(
    student uuid, scan_cursor bigint, scan_checkpoint text, scan_progress jsonb)
returns void language plpgsql volatile set search_path = '' as $$
begin
    if scan_cursor is null or scan_cursor < 0 or scan_checkpoint is null
        or pg_catalog.jsonb_typeof(scan_progress) is distinct from 'object'
        or pg_catalog.jsonb_typeof(scan_progress->'base_day') not in ('number', 'null')
        or pg_catalog.jsonb_typeof(scan_progress->'replay') not in ('object', 'null') then
        raise exception 'invalid flag checkpoint' using errcode = '22023';
    end if;
    update werdy_private.flag_scan_progress f
        set checkpoint = scan_checkpoint, checkpoint_cursor = scan_cursor,
            base_day = (scan_progress->>'base_day')::integer,
            replay = pg_catalog.nullif(scan_progress->'replay', 'null'::jsonb)
        where f.owner = student;
end $$;

-- A paused scan keeps its place. Only the current lease may write, and never
-- past the stream head.
create or replace function public.werdy_flag_scan_save(
    student uuid, scan_lease uuid, scan_cursor bigint, scan_checkpoint text, scan_progress jsonb)
returns boolean language plpgsql volatile security definer set search_path = '' as $$
begin
    perform 1 from werdy_private.flag_scan_progress f
        where f.owner = student and f.lease = scan_lease for update;
    if not found or scan_cursor > coalesce(
        (select h.last_sequence from public.werdy_sync_heads h where h.owner = student), 0) then
        return false;
    end if;
    perform werdy_private.flag_scan_keep(student, scan_cursor, scan_checkpoint, scan_progress);
    return true;
end $$;

-- Applies each judged day in order, oldest first; the last one is the latest
-- finished day. A stale result keeps its checkpoint, which is still a valid
-- point in the stream, but issues no warning.
create or replace function public.werdy_flag_scan_finish(
    student uuid, cohort uuid, scan_lease uuid, scan_head bigint, plan_hash text,
    scan_steps jsonb, scan_checkpoint text, scan_progress jsonb)
returns boolean language plpgsql volatile security definer set search_path = '' as $$
declare
    outcome text;
    step jsonb;
    step_day integer;
    latest_day integer;
    observed_at bigint := werdy_private.cohort_server_time();
begin
    if pg_catalog.jsonb_typeof(scan_steps) is distinct from 'array'
        or pg_catalog.jsonb_array_length(scan_steps) not between 1 and 100 then
        raise exception 'invalid flag scan steps' using errcode = '22023';
    end if;
    outcome := werdy_private.flag_scan_lock(student, cohort, scan_lease, scan_head, plan_hash);
    if outcome = 'gone' then return false; end if;
    if outcome = 'stale' then
        if scan_head <= coalesce(
            (select h.last_sequence from public.werdy_sync_heads h where h.owner = student), 0) then
            perform werdy_private.flag_scan_keep(student, scan_head, scan_checkpoint, scan_progress);
        end if;
        return false;
    end if;
    for step in select value from pg_catalog.jsonb_array_elements(scan_steps) loop
        step_day := (step->>'finished_day')::integer;
        if step_day < latest_day then
            raise exception 'flag scan steps out of order' using errcode = '22023';
        end if;
        latest_day := coalesce(step_day, latest_day);
        perform werdy_private.flag_scan_step(student, cohort, step_day,
            (step->>'run_start')::integer, (step->>'qualified_day')::integer, observed_at);
    end loop;
    -- With no finished day yet, the earlier base stays.
    perform werdy_private.flag_scan_keep(student, scan_head, scan_checkpoint, pg_catalog.jsonb_build_object(
        'base_day', coalesce(latest_day, (scan_progress->>'base_day')::integer), 'replay', null));
    return true;
end $$;

revoke all on function werdy_private.flag_scan_lock(uuid,uuid,uuid,bigint,text),
    werdy_private.flag_scan_step(uuid,uuid,integer,integer,integer,bigint),
    werdy_private.flag_scan_keep(uuid,bigint,text,jsonb)
    from public, anon, authenticated;
revoke all on function public.werdy_flag_scan_finish(uuid,uuid,uuid,bigint,text,integer,integer,integer),
    public.werdy_flag_scan_finish(uuid,uuid,uuid,bigint,text,jsonb,text,jsonb),
    public.werdy_flag_scan_resume(uuid,uuid),
    public.werdy_flag_scan_save(uuid,uuid,bigint,text,jsonb)
    from public, anon, authenticated;
grant execute on function public.werdy_flag_scan_finish(uuid,uuid,uuid,bigint,text,integer,integer,integer),
    public.werdy_flag_scan_finish(uuid,uuid,uuid,bigint,text,jsonb,text,jsonb),
    public.werdy_flag_scan_resume(uuid,uuid),
    public.werdy_flag_scan_save(uuid,uuid,bigint,text,jsonb)
    to service_role;

notify pgrst, 'reload schema';
commit;

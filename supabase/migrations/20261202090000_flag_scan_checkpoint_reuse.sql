-- Follow up to the scan checkpoints (#260, #261). A finished scan that read
-- no new change sends no checkpoint, and the stored one stays as it is. A
-- scan also keeps the day ends that a later replay needs once the phone
-- uploads a new window, and a student skipped for time goes first next.
begin;

-- Day boundary rows from earlier uploads, for days not yet judged.
alter table werdy_private.flag_scan_progress
    add column if not exists boundaries jsonb;

-- A worker deployed before this migration expects only these three keys,
-- so `boundaries` appears only once a newer worker has stored some.
create or replace function public.werdy_flag_scan_resume(student uuid, scan_lease uuid)
returns jsonb language sql stable security definer set search_path = '' as $$
    select case when f.checkpoint_cursor <= coalesce(h.last_sequence, 0)
            then pg_catalog.jsonb_build_object('checkpoint', f.checkpoint,
                'base_day', coalesce(f.base_day, f.last_flagged_day), 'replay', f.replay)
                || case when f.boundaries is null then '{}'::jsonb
                    else pg_catalog.jsonb_build_object('boundaries', f.boundaries) end
            else pg_catalog.jsonb_build_object('checkpoint', null,
                'base_day', f.last_flagged_day, 'replay', null) end
    from werdy_private.flag_scan_progress f
    left join public.werdy_sync_heads h on h.owner = f.owner
    where f.owner = student and f.lease = scan_lease
$$;

-- A null checkpoint means the stored one is unchanged. It then updates only
-- the progress, and only when the stored checkpoint is at the same cursor.
create or replace function werdy_private.flag_scan_keep(
    student uuid, scan_cursor bigint, scan_checkpoint text, scan_progress jsonb)
returns void language plpgsql volatile set search_path = '' as $$
begin
    if scan_cursor is null or scan_cursor < 0
        or pg_catalog.jsonb_typeof(scan_progress) is distinct from 'object'
        or pg_catalog.jsonb_typeof(scan_progress->'base_day') not in ('number', 'null')
        or pg_catalog.jsonb_typeof(scan_progress->'replay') not in ('object', 'null')
        or pg_catalog.jsonb_typeof(scan_progress->'boundaries') not in ('array', 'null')
        or (pg_catalog.jsonb_typeof(scan_progress->'boundaries') = 'array'
            and pg_catalog.jsonb_array_length(scan_progress->'boundaries') > 500) then
        raise exception 'invalid flag checkpoint' using errcode = '22023';
    end if;
    update werdy_private.flag_scan_progress f
        set checkpoint = coalesce(scan_checkpoint, f.checkpoint), checkpoint_cursor = scan_cursor,
            base_day = (scan_progress->>'base_day')::integer,
            replay = nullif(scan_progress->'replay', 'null'::jsonb),
            boundaries = nullif(scan_progress->'boundaries', 'null'::jsonb)
        where f.owner = student
            and (scan_checkpoint is not null
                or (f.checkpoint is not null and f.checkpoint_cursor = scan_cursor));
end $$;

-- As in 20261202050000, and the finished scan now keeps its day ends.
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
        'base_day', coalesce(latest_day, (scan_progress->>'base_day')::integer), 'replay', null,
        'boundaries', scan_progress->'boundaries'));
    return true;
end $$;

-- A student the worker skipped before reading anything goes first in the
-- next claim. The new lease shuts out the skipped one.
create or replace function public.werdy_flag_scan_release(student uuid, scan_lease uuid)
returns boolean language plpgsql volatile security definer set search_path = '' as $$
begin
    update werdy_private.flag_scan_progress f
        set picked_at = 0, lease = pg_catalog.gen_random_uuid()
        where f.owner = student and f.lease = scan_lease;
    return found;
end $$;

revoke all on function werdy_private.flag_scan_keep(uuid,bigint,text,jsonb)
    from public, anon, authenticated;
revoke all on function public.werdy_flag_scan_finish(uuid,uuid,uuid,bigint,text,jsonb,text,jsonb),
    public.werdy_flag_scan_resume(uuid,uuid),
    public.werdy_flag_scan_release(uuid,uuid)
    from public, anon, authenticated;
grant execute on function public.werdy_flag_scan_finish(uuid,uuid,uuid,bigint,text,jsonb,text,jsonb),
    public.werdy_flag_scan_resume(uuid,uuid),
    public.werdy_flag_scan_release(uuid,uuid)
    to service_role;

notify pgrst, 'reload schema';
commit;

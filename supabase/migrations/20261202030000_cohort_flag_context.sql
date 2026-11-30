-- The UTC clock and flag settings used by the Support dashboard (#237).
begin;

create or replace function werdy_private.cohort_server_time()
returns bigint language sql volatile set search_path = '' as $$
    select pg_catalog.floor(extract(epoch from pg_catalog.clock_timestamp()) * 1000)::bigint
$$;

-- #254 shipped on 2026-11-30. The earliest possible day label was 2026-11-28,
-- allowing for time zones and a day that starts before the first upload.
create or replace function werdy_private.repair_day_boundary_plans()
returns void language plpgsql volatile set search_path = '' as $$
declare
    earliest integer := date '2026-11-28' - date '1970-01-01';
    latest bigint := werdy_private.cohort_server_time() / 86400000 + 2;
begin
    delete from werdy_private.day_boundary_plans
        where first_day not between earliest and latest
            and not coalesce((boundaries->0->>'day')::integer between earliest and latest, false);
    update werdy_private.day_boundary_plans
        set first_day = (boundaries->0->>'day')::integer
        where (boundaries->0->>'day')::integer between earliest and latest
            and (first_day not between earliest and latest or first_day > (boundaries->0->>'day')::integer);
    update werdy_private.day_boundary_plans set boundaries = '[]'::jsonb
        where (boundaries->0->>'day')::integer not between earliest and latest;
end $$;

select werdy_private.repair_day_boundary_plans();

alter table werdy_private.day_boundary_plans add column if not exists upload_order bigint not null default 0;
create sequence if not exists werdy_private.day_boundary_upload_order;

create or replace function werdy_private.day_boundary_keep_latest()
returns trigger language plpgsql set search_path = '' as $$
declare
    now_ms bigint := werdy_private.cohort_server_time();
    utc_day bigint := now_ms / 86400000;
    new_day integer := (new.boundaries->0->>'day')::integer;
begin
    if new.boundaries = '[]'::jsonb then return new; end if;
    if new_day not between utc_day - 2 and utc_day + 2 then
        raise exception 'day boundary window is too far from today' using errcode = '22023';
    end if;
    if tg_op = 'UPDATE' then
        if new.upload_order = 0 then
            if new_day < (old.boundaries->0->>'day')::integer then return null; end if;
            if old.upload_order > 0 then
                -- An older app can refresh after the ordered window expires.
                -- Keep the order already reached so a delayed upload stays stale.
                if now_ms < (old.boundaries->-1->>'end_ms')::bigint
                    or now_ms < (new.boundaries->0->>'start_ms')::bigint
                    or now_ms >= (new.boundaries->-1->>'end_ms')::bigint then
                    return null;
                end if;
                new.upload_order := old.upload_order;
            end if;
        elsif new.upload_order <= old.upload_order then
            return null;
        end if;
    end if;
    return new;
end $$;

drop trigger if exists day_boundary_keep_latest on werdy_private.day_boundary_plans;
create trigger day_boundary_keep_latest before insert or update of boundaries on werdy_private.day_boundary_plans
    for each row execute function werdy_private.day_boundary_keep_latest();
revoke all on function werdy_private.day_boundary_keep_latest() from public, anon, authenticated;

create or replace function public.werdy_day_boundary_begin()
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
begin
    perform werdy_private.share_caller();
    return pg_catalog.jsonb_build_object('length', public.werdy_day_boundary_window(), 'upload_order',
        pg_catalog.nextval('werdy_private.day_boundary_upload_order'::pg_catalog.regclass));
end $$;

-- The app reserves its order before calculating the window. A location change
-- before Fajr may move the current label backwards even on the same device.
create or replace function werdy_private.replace_day_boundary_window(boundaries jsonb, upload_order bigint)
returns void language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    entry jsonb;
    day_number numeric;
    starts numeric;
    ends numeric;
    first_day_number integer;
    previous_day bigint;
    previous_end bigint;
begin
    if boundaries is null or pg_catalog.jsonb_typeof(boundaries) <> 'array' then
        raise exception 'day boundaries must be an array' using errcode = '22023';
    end if;
    if pg_catalog.jsonb_array_length(boundaries) <> public.werdy_day_boundary_window()
        or pg_catalog.octet_length(boundaries::text) > 65536 then
        raise exception 'wrong day boundary window' using errcode = '22023';
    end if;
    for entry in select pg_catalog.jsonb_array_elements(boundaries) loop
        if pg_catalog.jsonb_typeof(entry->'day') is distinct from 'number'
            or pg_catalog.jsonb_typeof(entry->'start_ms') is distinct from 'number'
            or pg_catalog.jsonb_typeof(entry->'end_ms') is distinct from 'number'
            or entry <> pg_catalog.jsonb_build_object(
                'day', entry->'day', 'start_ms', entry->'start_ms', 'end_ms', entry->'end_ms') then
            raise exception 'invalid day boundary fields' using errcode = '22023';
        end if;
        day_number := (entry->>'day')::numeric;
        starts := (entry->>'start_ms')::numeric;
        ends := (entry->>'end_ms')::numeric;
        if day_number not between -2147483648 and 2147483647
            or pg_catalog.scale(day_number) <> 0
            or pg_catalog.scale(starts) <> 0 or pg_catalog.scale(ends) <> 0
            or starts not between (day_number - 1) * 86400000 and (day_number + 2) * 86400000
            or ends <= starts or ends > (day_number + 3) * 86400000
            or (previous_day is not null and (day_number <> previous_day + 1 or starts <> previous_end)) then
            raise exception 'invalid day boundary range' using errcode = '22023';
        end if;
        first_day_number := coalesce(first_day_number, day_number::integer);
        previous_day := day_number::bigint;
        previous_end := ends::bigint;
    end loop;

    insert into werdy_private.day_boundary_plans as plans(owner, first_day, boundaries, upload_order)
        values(caller, first_day_number, boundaries, upload_order)
        on conflict (owner) do update set
            first_day = least(plans.first_day, excluded.first_day),
            boundaries = excluded.boundaries,
            upload_order = excluded.upload_order
        where plans.boundaries is distinct from excluded.boundaries or plans.upload_order <> excluded.upload_order;
end $$;

create or replace function public.werdy_day_boundaries_replace(boundaries jsonb)
returns void language sql volatile security definer set search_path = '' as $$
    select werdy_private.replace_day_boundary_window(boundaries, 0)
$$;

create or replace function public.werdy_day_boundaries_replace_ordered(boundaries jsonb, upload_order bigint)
returns void language plpgsql volatile security definer set search_path = '' as $$
begin
    if upload_order is null or upload_order <= 0 or upload_order > coalesce(
        (select last_value from werdy_private.day_boundary_upload_order where is_called), 0) then
        raise exception 'invalid day boundary upload order' using errcode = '22023';
    end if;
    perform werdy_private.replace_day_boundary_window(boundaries, upload_order);
end $$;

create or replace function public.werdy_day_boundaries(owner_id uuid)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    plan jsonb;
begin
    if owner_id is distinct from caller then
        perform 1 from public.werdy_cohort_students s
            join public.werdy_cohort_watchers w on w.cohort_id = s.cohort_id
            where s.owner = owner_id and w.watcher = caller for share of s, w;
        if not found then
            raise exception 'day boundary access denied' using errcode = '42501';
        end if;
    end if;
    select pg_catalog.jsonb_build_object('first_day', p.first_day, 'boundaries', p.boundaries)
        into plan from werdy_private.day_boundary_plans p
        where p.owner = owner_id and p.boundaries <> '[]'::jsonb;
    return plan;
end $$;

create or replace function werdy_private.cohort_flag_settings()
returns jsonb language sql volatile security definer set search_path = '' as $$
    select pg_catalog.jsonb_build_object(
        'under_logged_percent', least(werdy_private.cohort_setting('under_logged_percent', 50), 100),
        'flag_run_days', least(greatest(werdy_private.cohort_setting('flag_run_days', 2), 1), 366),
        'now_ms', werdy_private.cohort_server_time())
$$;

create or replace function public.werdy_cohort_flag_context()
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    plans jsonb;
begin
    select coalesce(pg_catalog.jsonb_object_agg(p.owner,
        pg_catalog.jsonb_build_object('first_day', p.first_day, 'boundaries', p.boundaries)), '{}'::jsonb)
        into plans from werdy_private.day_boundary_plans p
        join public.werdy_cohort_students s on s.owner = p.owner
        join public.werdy_cohort_watchers w on w.cohort_id = s.cohort_id
        where w.watcher = caller and p.boundaries <> '[]'::jsonb;
    return werdy_private.cohort_flag_settings() || pg_catalog.jsonb_build_object('plans', plans);
end $$;

revoke all on function werdy_private.cohort_flag_settings(), werdy_private.cohort_server_time(),
    werdy_private.repair_day_boundary_plans(), werdy_private.replace_day_boundary_window(jsonb,bigint)
    from public, anon, authenticated;
revoke all on function public.werdy_cohort_flag_context(), public.werdy_day_boundary_begin(),
    public.werdy_day_boundaries_replace_ordered(jsonb,bigint) from public, anon, authenticated;
grant execute on function public.werdy_cohort_flag_context(), public.werdy_day_boundary_begin(),
    public.werdy_day_boundaries_replace_ordered(jsonb,bigint) to authenticated;

notify pgrst, 'reload schema';
commit;

-- Upload the current werdy day and the days ahead as UTC times (#235).
begin;

create table if not exists werdy_private.day_boundary_plans (
    owner uuid primary key references auth.users(id) on delete cascade,
    first_day integer not null,
    boundaries jsonb not null
);
alter table werdy_private.day_boundary_plans enable row level security;
revoke all on werdy_private.day_boundary_plans from public, anon, authenticated;

create or replace function public.werdy_day_boundary_window()
returns integer language sql stable security definer set search_path = '' as $$
    select least(greatest(werdy_private.cohort_setting('boundary_days_ahead', 7), 1), 366)
$$;

create or replace function public.werdy_day_boundaries_replace(boundaries jsonb)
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

    -- One row per owner makes a replacement atomic. Keep the earliest day
    -- observed so a later upload does not make the flag history start over.
    insert into werdy_private.day_boundary_plans as plans(owner, first_day, boundaries)
        values(caller, first_day_number, boundaries)
        on conflict (owner) do update set
            first_day = least(plans.first_day, excluded.first_day),
            boundaries = excluded.boundaries
        where plans.boundaries is distinct from excluded.boundaries;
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
        into plan from werdy_private.day_boundary_plans p where p.owner = owner_id;
    return plan;
end $$;

revoke all on function public.werdy_day_boundary_window(), public.werdy_day_boundaries_replace(jsonb),
    public.werdy_day_boundaries(uuid) from public, anon, authenticated;
grant execute on function public.werdy_day_boundary_window(), public.werdy_day_boundaries_replace(jsonb),
    public.werdy_day_boundaries(uuid) to authenticated;

notify pgrst, 'reload schema';
commit;

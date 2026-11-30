-- The UTC clock and flag settings used by the Support dashboard (#237).
begin;

create or replace function werdy_private.cohort_server_time()
returns bigint language sql volatile set search_path = '' as $$
    select pg_catalog.floor(extract(epoch from pg_catalog.clock_timestamp()) * 1000)::bigint
$$;

-- #254 shipped on 2026-11-30. The earliest possible day label was 2026-11-28,
-- allowing for time zones and a day that starts before the first upload.
delete from werdy_private.day_boundary_plans
    where (boundaries->0->>'day')::integer not between date '2026-11-28' - date '1970-01-01'
        and werdy_private.cohort_server_time() / 86400000 + 2;
update werdy_private.day_boundary_plans
    set first_day = (boundaries->0->>'day')::integer
    where first_day not between date '2026-11-28' - date '1970-01-01' and (boundaries->0->>'day')::integer;

create or replace function werdy_private.day_boundary_keep_latest()
returns trigger language plpgsql set search_path = '' as $$
declare
    utc_day bigint := werdy_private.cohort_server_time() / 86400000;
    new_day integer := (new.boundaries->0->>'day')::integer;
begin
    if new_day not between utc_day - 2 and utc_day + 2 then
        raise exception 'day boundary window is too far from today' using errcode = '22023';
    end if;
    if tg_op = 'UPDATE' then
        if new_day < (old.boundaries->0->>'day')::integer then
            return null;
        end if;
        new.first_day := old.first_day;
    end if;
    return new;
end $$;

drop trigger if exists day_boundary_keep_latest on werdy_private.day_boundary_plans;
create trigger day_boundary_keep_latest before insert or update of boundaries on werdy_private.day_boundary_plans
    for each row execute function werdy_private.day_boundary_keep_latest();
revoke all on function werdy_private.day_boundary_keep_latest() from public, anon, authenticated;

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
        where w.watcher = caller;
    return werdy_private.cohort_flag_settings() || pg_catalog.jsonb_build_object('plans', plans);
end $$;

revoke all on function werdy_private.cohort_flag_settings(), werdy_private.cohort_server_time()
    from public, anon, authenticated;
revoke all on function public.werdy_cohort_flag_context() from public, anon, authenticated;
grant execute on function public.werdy_cohort_flag_context() to authenticated;

notify pgrst, 'reload schema';
commit;

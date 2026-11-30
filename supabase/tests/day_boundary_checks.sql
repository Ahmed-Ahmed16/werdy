begin;
set local request.jwt.claim.sub = '';

create temporary table boundary_people (kind text primary key, id uuid not null);
grant select on boundary_people to authenticated;
insert into boundary_people select kind, pg_catalog.gen_random_uuid()
    from unnest(array['student', 'mentor', 'stranger']) kind;
insert into auth.users(id, email) select id, kind || '@boundary.test' from boundary_people;
insert into public.werdy_cohorts(name) values ('Boundary cohort');
insert into public.werdy_cohort_students(owner, cohort_id)
    select p.id, c.id from boundary_people p, public.werdy_cohorts c
    where p.kind = 'student' and c.name = 'Boundary cohort';
insert into public.werdy_cohort_watchers(cohort_id, watcher)
    select c.id, p.id from boundary_people p, public.werdy_cohorts c
    where p.kind = 'mentor' and c.name = 'Boundary cohort';

create temporary table boundary_windows(kind text primary key, boundaries jsonb not null);
grant select on boundary_windows to authenticated;
with dates(kind, day_offset, durations) as (values
    ('old', -1, array[23, 24]), ('stale', -1, array[23]),
    ('new', 0, array[24]), ('wrong_clock', -60, array[24])
), starts as (
    select kind, werdy_private.cohort_server_time() / 86400000 + day_offset as first_day, durations
    from dates
), ends as (
    select kind, first_day, duration, ordinal, sum(duration) over (partition by kind order by ordinal) as hours
    from starts, unnest(durations) with ordinality as step(duration, ordinal)
)
insert into boundary_windows
    select kind, jsonb_agg(jsonb_build_object('day', first_day + ordinal - 1,
        'start_ms', first_day * 86400000 + (hours - duration) * 3600000,
        'end_ms', first_day * 86400000 + hours * 3600000) order by ordinal)
    from ends group by kind;

update werdy_private.cohort_settings set value = 2 where key = 'boundary_days_ahead';
set local role authenticated;
select pg_catalog.set_config('request.jwt.claim.sub', id::text, true) from boundary_people where kind = 'student';
do $$
declare
    student uuid := auth.uid();
    old_window jsonb := (select boundaries from boundary_windows where kind = 'old');
    first_boundary jsonb;
begin
    if public.werdy_day_boundary_window() <> 2 or public.werdy_day_boundaries(student) is not null then
        raise exception 'unexpected window before upload';
    end if;
    perform public.werdy_day_boundaries_replace(old_window);
    first_boundary := public.werdy_day_boundaries(student)->'boundaries'->0;
    if (first_boundary->>'end_ms')::bigint - (first_boundary->>'start_ms')::bigint is distinct from 82800000 then
        raise exception 'uploaded clock change lost';
    end if;
    begin
        perform public.werdy_day_boundaries_replace(
            jsonb_set(old_window, '{0,latitude}', '30'));
        raise exception 'unexpected field accepted';
    exception when invalid_parameter_value then null;
    end;
end $$;

reset role;
update werdy_private.cohort_settings set value = 1 where key = 'boundary_days_ahead';
set local role authenticated;
do $$
declare
    new_window jsonb := (select boundaries from boundary_windows where kind = 'new');
    first_day jsonb := (select boundaries->0->'day' from boundary_windows where kind = 'old');
    expected jsonb := jsonb_build_object('first_day', first_day, 'boundaries', new_window);
begin
    perform public.werdy_day_boundaries_replace(new_window);
    if public.werdy_day_boundaries(auth.uid()) is distinct from expected then
        raise exception 'replace lost first day or kept obsolete rows';
    end if;
    perform public.werdy_day_boundaries_replace((select boundaries from boundary_windows where kind = 'stale'));
    if public.werdy_day_boundaries(auth.uid()) is distinct from expected then
        raise exception 'late upload rewound the current window';
    end if;
    begin
        perform public.werdy_day_boundaries_replace((select boundaries from boundary_windows where kind = 'wrong_clock'));
        raise exception 'bad clock upload accepted';
    exception when invalid_parameter_value then null;
    end;
    if public.werdy_day_boundaries(auth.uid()) is distinct from expected then
        raise exception 'bad clock changed the first day';
    end if;
end $$;

select pg_catalog.set_config('request.jwt.claim.sub', id::text, true) from boundary_people where kind = 'mentor';
do $$
declare
    student uuid := (select id from boundary_people where kind = 'student');
    current_window jsonb := (select boundaries from boundary_windows where kind = 'new');
begin
    if public.werdy_day_boundaries(student)->'boundaries' is distinct from current_window then
        raise exception 'cohort watcher cannot read';
    end if;
    begin
        update werdy_private.day_boundary_plans set boundaries = '[]' where owner = student;
        raise exception 'watcher could write the student plan';
    exception when insufficient_privilege then null;
    end;
    perform public.werdy_day_boundaries_replace(current_window);
    if public.werdy_day_boundaries(student)->'boundaries' is distinct from current_window then
        raise exception 'watcher replaced the student plan';
    end if;
end $$;

select pg_catalog.set_config('request.jwt.claim.sub', id::text, true) from boundary_people where kind = 'stranger';
do $$
begin
    perform public.werdy_day_boundaries((select id from boundary_people where kind = 'student'));
    raise exception 'stranger read the student plan';
exception when insufficient_privilege then null;
end $$;

rollback;

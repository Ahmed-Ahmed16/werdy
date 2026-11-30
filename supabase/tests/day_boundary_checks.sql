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

update werdy_private.cohort_settings set value = 2 where key = 'boundary_days_ahead';
set local role authenticated;
select pg_catalog.set_config('request.jwt.claim.sub', id::text, true) from boundary_people where kind = 'student';
do $$
declare student uuid := auth.uid();
begin
    if public.werdy_day_boundary_window() <> 2 or public.werdy_day_boundaries(student) is not null then
        raise exception 'unexpected window before upload';
    end if;
    perform public.werdy_day_boundaries_replace(
        '[{"day":0,"start_ms":0,"end_ms":82800000},{"day":1,"start_ms":82800000,"end_ms":169200000}]');
    if public.werdy_day_boundaries(student)->'boundaries'->0->>'end_ms' is distinct from '82800000' then
        raise exception 'uploaded clock change lost';
    end if;
    begin
        perform public.werdy_day_boundaries_replace(
            '[{"day":0,"start_ms":0,"end_ms":86400000,"latitude":30},{"day":1,"start_ms":86400000,"end_ms":172800000}]');
        raise exception 'unexpected field accepted';
    exception when invalid_parameter_value then null;
    end;
end $$;

reset role;
update werdy_private.cohort_settings set value = 1 where key = 'boundary_days_ahead';
set local role authenticated;
select public.werdy_day_boundaries_replace('[{"day":2,"start_ms":169200000,"end_ms":255600000}]');
do $$
begin
    if public.werdy_day_boundaries(auth.uid()) is distinct from
        '{"first_day":0,"boundaries":[{"day":2,"start_ms":169200000,"end_ms":255600000}]}'::jsonb then
        raise exception 'replace lost first day or kept obsolete rows';
    end if;
end $$;

select pg_catalog.set_config('request.jwt.claim.sub', id::text, true) from boundary_people where kind = 'mentor';
do $$
declare student uuid := (select id from boundary_people where kind = 'student');
begin
    if public.werdy_day_boundaries(student)->'boundaries'->0->>'day' is distinct from '2' then
        raise exception 'cohort watcher cannot read';
    end if;
    begin
        update werdy_private.day_boundary_plans set boundaries = '[]' where owner = student;
        raise exception 'watcher could write the student plan';
    exception when insufficient_privilege then null;
    end;
    perform public.werdy_day_boundaries_replace('[{"day":3,"start_ms":255600000,"end_ms":342000000}]');
    if public.werdy_day_boundaries(student)->'boundaries'->0->>'day' is distinct from '2' then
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

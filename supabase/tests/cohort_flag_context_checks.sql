begin;
set local request.jwt.claim.sub = '';

create temporary table flag_context_people(kind text primary key, id uuid not null);
grant select on flag_context_people to authenticated;
create temporary table flag_context_plan(first_day integer not null, boundaries jsonb not null);
grant select on flag_context_plan to authenticated;
insert into flag_context_plan
    select day, jsonb_build_array(jsonb_build_object('day', day,
        'start_ms', day * 86400000, 'end_ms', (day + 1) * 86400000))
    from (select werdy_private.cohort_server_time() / 86400000 as day) utc;
insert into flag_context_people select kind, pg_catalog.gen_random_uuid()
    from unnest(array['mentor', 'student', 'outside']) kind;
insert into auth.users(id, email) select id, kind || '@cohort-flag-context.test' from flag_context_people;
insert into public.werdy_cohorts(name) values ('Flag context cohort'), ('Outside flag context cohort');
insert into public.werdy_cohort_students(owner, cohort_id)
    select p.id, c.id from flag_context_people p, public.werdy_cohorts c
    where (p.kind = 'student' and c.name = 'Flag context cohort')
       or (p.kind = 'outside' and c.name = 'Outside flag context cohort');
insert into public.werdy_cohort_watchers(cohort_id, watcher)
    select c.id, p.id from flag_context_people p, public.werdy_cohorts c
    where p.kind = 'mentor' and c.name = 'Flag context cohort';
insert into werdy_private.day_boundary_plans(owner, first_day, boundaries)
    select id, first_day, boundaries from flag_context_people, flag_context_plan
    where kind in ('student', 'outside');
update werdy_private.cohort_settings set value = 60 where key = 'under_logged_percent';
update werdy_private.cohort_settings set value = 3 where key = 'flag_run_days';

set local role authenticated;
select pg_catalog.set_config('request.jwt.claim.sub', id::text, true) from flag_context_people where kind = 'mentor';
do $$
declare context jsonb := public.werdy_cohort_flag_context();
begin
    if context->>'under_logged_percent' is distinct from '60'
        or context->>'flag_run_days' is distinct from '3'
        or (context->>'now_ms')::bigint is null
        or context->'plans'->(select id::text from flag_context_people where kind = 'student')
            is distinct from (select to_jsonb(plan) from flag_context_plan plan)
        or context->'plans' ? (select id::text from flag_context_people where kind = 'outside') then
        raise exception 'flag context differs from cohort permissions or settings';
    end if;
end $$;

select pg_catalog.set_config('request.jwt.claim.sub', id::text, true) from flag_context_people where kind = 'outside';
do $$
begin
    if public.werdy_cohort_flag_context()->'plans' is distinct from '{}'::jsonb then
        raise exception 'a caller who watches nobody read flags';
    end if;
end $$;

rollback;

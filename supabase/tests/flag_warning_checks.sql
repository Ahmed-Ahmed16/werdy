begin;
set local request.jwt.claim.sub = '';

create temporary table flag_people(kind text primary key, id uuid not null);
grant select on flag_people to authenticated, service_role;
create temporary table flag_first_push(envelope jsonb not null, retry jsonb);
grant select, insert, update on flag_first_push to service_role;
insert into flag_people select kind, gen_random_uuid()
    from unnest(array['student','never_uploaded','muted','mentor']) kind;
insert into auth.users(id, email) select id, kind || '@flag-warning.test' from flag_people;
insert into public.werdy_cohorts(name) values ('Warning cohort');
insert into public.werdy_cohort_students(owner, cohort_id)
    select p.id, c.id from flag_people p, public.werdy_cohorts c
    where p.kind in ('student', 'never_uploaded') and c.name = 'Warning cohort';
insert into public.werdy_cohort_watchers(cohort_id, watcher)
    select c.id, p.id from flag_people p, public.werdy_cohorts c
    where p.kind in ('muted', 'mentor') and c.name = 'Warning cohort';

set local role authenticated;
select set_config('request.jwt.claim.sub', id::text, true) from flag_people where kind = 'muted';
select public.werdy_flag_warning_preference(false);
select set_config('request.jwt.claim.sub', id::text, true) from flag_people where kind = 'student';
do $$
declare
    day_number bigint := public.werdy_sync_server_time() / 86400000;
    window_size integer := public.werdy_day_boundary_window();
    first_boundary jsonb;
begin
    select jsonb_agg(jsonb_build_object('day', day, 'start_ms', day * 86400000,
        'end_ms', (day + 1) * 86400000) order by day)
        into first_boundary from generate_series(day_number, day_number + window_size - 1) day;
    perform public.werdy_day_boundaries_replace(first_boundary);
    if public.werdy_flag_warnings()->>'enabled' is distinct from 'true' then
        raise exception 'a mentor setting muted the student';
    end if;
    perform public.werdy_flag_push_subscribe(
        '{"endpoint":"https://fcm.googleapis.com/send/student","p256dh":"test_key","auth":"test_secret"}');
    if not public.werdy_flag_push_registered('https://fcm.googleapis.com/send/student') then
        raise exception 'the student could not find the warning subscription';
    end if;
end $$;

select set_config('request.jwt.claim.sub', id::text, true) from flag_people where kind = 'mentor';
do $$
begin
    if public.werdy_flag_push_registered('https://fcm.googleapis.com/send/student') then
        raise exception 'another account read the student push subscription';
    end if;
    begin
        perform public.werdy_flag_push_subscribe(
            '{"endpoint":"https://fcm.googleapis.com/send/student","p256dh":"test_key","auth":"test_secret"}');
        raise exception 'another account took the student push subscription';
    exception when insufficient_privilege then null;
    end;
    begin
        perform public.werdy_flag_scan_claim(10);
        raise exception 'an app account accessed the service scanner';
    exception when insufficient_privilege then null;
    end;
end $$;

reset role;
set local role service_role;
do $$
declare
    work jsonb := public.werdy_flag_scan_claim(10);
    student uuid := (select id from flag_people where kind = 'student');
    scan jsonb := work->0;
    cohort uuid := (scan->>'cohort')::uuid;
    lease uuid := (scan->>'lease')::uuid;
    head bigint := (scan->>'head')::bigint;
    plan_hash text := scan->>'plan_hash';
    pushes jsonb;
begin
    if jsonb_array_length(work) <> 1 or scan->>'owner' is distinct from student::text then
        raise exception 'scanner included a student who never uploaded';
    end if;
    if public.werdy_flag_scan_page(student, 0, head) is distinct from '{"changes":[],"cursor":0}'::jsonb then
        raise exception 'unexpected empty student stream';
    end if;
    if public.werdy_flag_scan_finish(student, cohort, gen_random_uuid(), head, plan_hash, 11, 10, 11)
        or public.werdy_flag_scan_finish(student, cohort, lease, head + 1, plan_hash, 11, 10, 11)
        or public.werdy_flag_scan_finish(student, cohort, lease, head, 'old plan', 11, 10, 11) then
        raise exception 'accepted a stale scan';
    end if;
    if not public.werdy_flag_scan_finish(student, cohort, lease, head, plan_hash, 11, 10, 11) then
        raise exception 'new run rejected';
    end if;
    -- Clearing and restoring the same run does not warn twice.
    perform public.werdy_flag_scan_finish(student, cohort, lease, head, plan_hash, 11, null, null);
    perform public.werdy_flag_scan_finish(student, cohort, lease, head, plan_hash, 11, 10, 11);
    pushes := public.werdy_flag_push_claim(20);
    if jsonb_array_length(pushes) <> 1 or public.werdy_flag_push_claim(20) is distinct from '[]'::jsonb then
        raise exception 'continued run did not produce exactly one push';
    end if;
    insert into flag_first_push(envelope) values(pushes->0);
    -- A late note on day 10 leaves day 11 available for a distinct run.
    perform public.werdy_flag_scan_finish(student, cohort, lease, head, plan_hash, 11, null, null);
    perform public.werdy_flag_scan_finish(student, cohort, lease, head, plan_hash, 12, 11, 12);
    if jsonb_array_length(public.werdy_flag_push_claim(20)) <> 1 then
        raise exception 'distinct new run did not produce a push';
    end if;
    -- Trimming an old day can leave a suffix that already qualified.
    perform public.werdy_flag_scan_finish(student, cohort, lease, head, plan_hash, 14, 11, 12);
    perform public.werdy_flag_scan_finish(student, cohort, lease, head, plan_hash, 14, 12, 13);
    perform public.werdy_flag_scan_finish(student, cohort, lease, head, plan_hash, 16, 12, 13);
    if public.werdy_flag_push_claim(20) is distinct from '[]'::jsonb then
        raise exception 'a suffix that stayed qualified produced another push';
    end if;
    -- The scan limit can move the observed start without changing the run.
    perform public.werdy_flag_scan_finish(student, cohort, lease, head, plan_hash, 377, 12, 13);
    perform public.werdy_flag_scan_finish(student, cohort, lease, head, plan_hash, 378, 13, null);
    perform public.werdy_flag_scan_finish(student, cohort, lease, head, plan_hash, 379, 14, null);
    if public.werdy_flag_push_claim(20) is distinct from '[]'::jsonb then
        raise exception 'continued run produced more than one push';
    end if;
    -- A missed clear scan cannot hide a later day on which the new run qualified.
    perform public.werdy_flag_scan_finish(student, cohort, lease, head, plan_hash, 380, 379, 380);
    if jsonb_array_length(public.werdy_flag_push_claim(20)) <> 1 then
        raise exception 'new run after a missed clear scan did not produce a push';
    end if;
end $$;

reset role;
update werdy_private.flag_push_outbox set available_at = 0
    where notice = (select (envelope->>'notice')::uuid from flag_first_push);
set local role service_role;
do $$
declare
    first_try jsonb := (select envelope from flag_first_push);
    second_try jsonb := public.werdy_flag_push_claim(20)->0;
begin
    if second_try->>'topic' is distinct from first_try->>'topic'
        or second_try->>'lease' is not distinct from first_try->>'lease' then
        raise exception 'retry did not use stable topic and fresh lease';
    end if;
    update flag_first_push set retry = second_try;
    perform public.werdy_flag_push_ack(
        (second_try->>'notice')::uuid, (second_try->>'subscription')::uuid, (first_try->>'lease')::uuid);
end $$;
reset role;
do $$
begin
    if not exists (select 1 from werdy_private.flag_push_outbox
        where notice = (select (envelope->>'notice')::uuid from flag_first_push)) then
        raise exception 'a stale lease acknowledged a current delivery';
    end if;
end $$;
set local role service_role;
select public.werdy_flag_push_ack(
    (retry->>'notice')::uuid, (retry->>'subscription')::uuid, (retry->>'lease')::uuid)
from flag_first_push;
reset role;
do $$
begin
    if exists (select 1 from werdy_private.flag_push_outbox
        where notice = (select (envelope->>'notice')::uuid from flag_first_push)) then
        raise exception 'acknowledged push still queued';
    end if;
end $$;

reset role;
set local role authenticated;
do $$
declare
    expected_count integer;
    account record;
    inbox jsonb;
begin
    for account in select * from flag_people loop
        perform set_config('request.jwt.claim.sub', account.id::text, true);
        expected_count := case when account.kind in ('student', 'mentor') then 3 else 0 end;
        inbox := public.werdy_flag_warnings()->'warnings';
        if jsonb_array_length(inbox) is distinct from expected_count then
            raise exception 'wrong inbox for %', account.kind;
        end if;
        if expected_count > 0 and (inbox->0->>'mine')::boolean is distinct from (account.kind = 'student') then
            raise exception 'wrong warning role';
        end if;
    end loop;
end $$;

rollback;

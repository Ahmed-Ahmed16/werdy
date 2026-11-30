-- A scan gap and a late note warn once (#261), and scans keep a checkpoint (#260).
-- Days 1 to 5 stand for Jan 1 to Jan 5 with a two day threshold. Each student
-- was warned for days 1 and 2. A note then lands on day 2.
begin;
set local request.jwt.claim.sub = '';

create temporary table gap_people(kind text primary key, id uuid not null);
create temporary table gap_claims(kind text primary key, scan jsonb not null);
grant select on gap_people to authenticated, service_role;
grant select, insert on gap_claims to service_role;
insert into gap_people select kind, gen_random_uuid()
    from unnest(array['late_note', 'early_note', 'steady', 'upgraded', 'mentor']) kind;
insert into auth.users(id, email) select id, kind || '@flag-gap.test' from gap_people;
insert into public.werdy_cohorts(name) values ('Gap cohort');
insert into public.werdy_cohort_students(owner, cohort_id)
    select p.id, c.id from gap_people p, public.werdy_cohorts c
    where p.kind <> 'mentor' and c.name = 'Gap cohort';
insert into public.werdy_cohort_watchers(cohort_id, watcher)
    select c.id, p.id from gap_people p, public.werdy_cohorts c
    where p.kind = 'mentor' and c.name = 'Gap cohort';
with browser as (
    insert into public.werdy_push_subscriptions(owner, endpoint, p256dh, auth)
        select id, 'https://fcm.googleapis.com/send/flag-gap-mentor', 'test_key', 'test_secret'
        from gap_people where kind = 'mentor'
        returning id, owner
)
insert into werdy_private.flag_push_subscribers(subscription, owner) select id, owner from browser;

set local role authenticated;
select set_config('request.jwt.claim.sub', id::text, true) from gap_people where kind = 'late_note';
do $$
declare
    student record;
    day_number bigint := public.werdy_sync_server_time() / 86400000;
    plan jsonb;
begin
    select jsonb_agg(jsonb_build_object('day', day, 'start_ms', day * 86400000,
        'end_ms', (day + 1) * 86400000) order by day)
        into plan from generate_series(day_number, day_number + public.werdy_day_boundary_window() - 1) day;
    for student in select id from gap_people where kind <> 'mentor' loop
        perform set_config('request.jwt.claim.sub', student.id::text, true);
        perform public.werdy_day_boundaries_replace(plan);
    end loop;
end $$;

reset role;
set local role service_role;
insert into gap_claims select p.kind, s
    from jsonb_array_elements(public.werdy_flag_scan_claim(10)) s
    join gap_people p on p.id = (s->>'owner')::uuid;

do $$
declare
    first_step jsonb := '[{"finished_day":2,"run_start":1,"qualified_day":2}]';
    accepted boolean;
    who text;
begin
    if (select count(*) from gap_claims) <> 4 then
        raise exception 'expected four claimed students';
    end if;
    -- A student warned by the worker from before checkpoints.
    select public.werdy_flag_scan_finish((c.scan->>'owner')::uuid, (c.scan->>'cohort')::uuid,
        (c.scan->>'lease')::uuid, (c.scan->>'head')::bigint, c.scan->>'plan_hash', 2, 1, 2)
        into accepted from gap_claims c where c.kind = 'upgraded';
    if not accepted then raise exception 'the earlier finish was rejected'; end if;
    if (select public.werdy_flag_scan_resume((c.scan->>'owner')::uuid, (c.scan->>'lease')::uuid)
        from gap_claims c where c.kind = 'upgraded')
        is distinct from '{"checkpoint":null,"base_day":2,"replay":null}'::jsonb then
        raise exception 'an earlier warning did not start the replay at its last flagged day';
    end if;
    -- The new worker replays days 3 to 5 from there, as for late_note below.
    perform public.werdy_flag_scan_finish((c.scan->>'owner')::uuid, (c.scan->>'cohort')::uuid,
        (c.scan->>'lease')::uuid, (c.scan->>'head')::bigint, c.scan->>'plan_hash',
        '[{"finished_day":5,"run_start":1,"qualified_day":2},{"finished_day":5,"run_start":3,"qualified_day":4}]'::jsonb,
        'saved upgraded', '{"base_day":2,"replay":null}')
        from gap_claims c where c.kind = 'upgraded';
    for who in select kind from gap_claims where kind <> 'upgraded' loop
        select public.werdy_flag_scan_finish((c.scan->>'owner')::uuid, (c.scan->>'cohort')::uuid,
            (c.scan->>'lease')::uuid, (c.scan->>'head')::bigint, c.scan->>'plan_hash',
            first_step, 'saved ' || who, '{"base_day":null,"replay":null}')
            into accepted from gap_claims c where c.kind = who;
        if not accepted then raise exception 'a current scan was rejected'; end if;
    end loop;

    -- The note came after day 5 finished. Days 3 to 5 extended the warned run first.
    perform public.werdy_flag_scan_finish((c.scan->>'owner')::uuid, (c.scan->>'cohort')::uuid,
        (c.scan->>'lease')::uuid, (c.scan->>'head')::bigint, c.scan->>'plan_hash',
        '[{"finished_day":5,"run_start":1,"qualified_day":2},{"finished_day":5,"run_start":3,"qualified_day":4}]'::jsonb,
        'saved late_note', '{"base_day":null,"replay":null}')
        from gap_claims c where c.kind = 'late_note';
    -- A scan on day 4 would have seen the same run.
    perform public.werdy_flag_scan_finish((c.scan->>'owner')::uuid, (c.scan->>'cohort')::uuid,
        (c.scan->>'lease')::uuid, (c.scan->>'head')::bigint, c.scan->>'plan_hash',
        '[{"finished_day":4,"run_start":1,"qualified_day":2}]'::jsonb,
        'saved steady', '{"base_day":null,"replay":null}')
        from gap_claims c where c.kind = 'steady';
    perform public.werdy_flag_scan_finish((c.scan->>'owner')::uuid, (c.scan->>'cohort')::uuid,
        (c.scan->>'lease')::uuid, (c.scan->>'head')::bigint, c.scan->>'plan_hash',
        '[{"finished_day":5,"run_start":3,"qualified_day":4}]'::jsonb,
        'saved steady', '{"base_day":null,"replay":null}')
        from gap_claims c where c.kind = 'steady';
    -- The note came during day 3, so days 3 and 4 qualified as a new run.
    perform public.werdy_flag_scan_finish((c.scan->>'owner')::uuid, (c.scan->>'cohort')::uuid,
        (c.scan->>'lease')::uuid, (c.scan->>'head')::bigint, c.scan->>'plan_hash',
        '[{"finished_day":4,"run_start":3,"qualified_day":4},{"finished_day":5,"run_start":3,"qualified_day":4}]'::jsonb,
        'saved early_note', '{"base_day":null,"replay":null}')
        from gap_claims c where c.kind = 'early_note';
end $$;

reset role;
create temporary view gap_warnings as
    select p.kind, count(distinct n.id) as warnings, count(o.subscription) as pushes
    from gap_people p
    left join werdy_private.flag_warning_notices n on n.student = p.id
    left join werdy_private.flag_push_outbox o on o.notice = n.id
    group by p.kind;
do $$
begin
    if (select warnings from gap_warnings where kind = 'late_note') <> 2
        or (select pushes from gap_warnings where kind = 'late_note') <> 1 then
        raise exception 'a note after the gap warned again';
    end if;
    if (select warnings from gap_warnings where kind = 'steady') <> 2
        or (select pushes from gap_warnings where kind = 'steady') <> 1 then
        raise exception 'a scan without a gap warned again';
    end if;
    if (select warnings from gap_warnings where kind = 'upgraded') <> 2
        or (select pushes from gap_warnings where kind = 'upgraded') <> 1 then
        raise exception 'a student warned before checkpoints was warned again';
    end if;
    if (select warnings from gap_warnings where kind = 'early_note') <> 4
        or (select pushes from gap_warnings where kind = 'early_note') <> 2 then
        raise exception 'a run after a cleared flag did not warn once';
    end if;
end $$;

set local role service_role;
-- Checkpoints.
do $$
declare
    scan jsonb := (select c.scan from gap_claims c where c.kind = 'late_note');
    student uuid := (scan->>'owner')::uuid;
    cohort uuid := (scan->>'cohort')::uuid;
    lease uuid := (scan->>'lease')::uuid;
    head bigint := (scan->>'head')::bigint;
    paused jsonb := '{"base_day":5,"replay":{"through":6,"steps":[]}}';
begin
    if public.werdy_flag_scan_resume(student, lease)
        is distinct from '{"checkpoint":"saved late_note","base_day":5,"replay":null}'::jsonb then
        raise exception 'a completed scan did not keep its checkpoint and latest day';
    end if;
    if public.werdy_flag_scan_resume(student, gen_random_uuid()) is not null then
        raise exception 'another lease read the checkpoint';
    end if;
    if public.werdy_flag_scan_save(student, gen_random_uuid(), head, 'stolen', paused)
        or public.werdy_flag_scan_save(student, lease, head + 1, 'ahead', paused) then
        raise exception 'saved a checkpoint from another lease or past the head';
    end if;
    if public.werdy_flag_scan_save(student, lease, head, 'paused', paused) is distinct from true then
        raise exception 'the current lease could not save a paused scan';
    end if;
    if public.werdy_flag_scan_resume(student, lease)
        is distinct from '{"checkpoint":"paused","base_day":5,"replay":{"through":6,"steps":[]}}'::jsonb then
        raise exception 'a paused scan did not keep its place';
    end if;

    -- A stale result keeps a valid checkpoint and warns nobody.
    if public.werdy_flag_scan_finish(student, cohort, lease, head, 'old plan',
        '[{"finished_day":9,"run_start":8,"qualified_day":9}]', 'stale', paused) then
        raise exception 'accepted a result for an old plan';
    end if;
    if public.werdy_flag_scan_finish(student, cohort, lease, head + 1, scan->>'plan_hash',
        '[{"finished_day":9,"run_start":8,"qualified_day":9}]', 'ahead', paused) then
        raise exception 'accepted a result past the head';
    end if;
    if public.werdy_flag_scan_resume(student, lease)->>'checkpoint' is distinct from 'stale' then
        raise exception 'a stale result changed warnings or lost its checkpoint';
    end if;

    begin
        perform public.werdy_flag_scan_finish(student, cohort, lease, head, scan->>'plan_hash',
            '[{"finished_day":6,"run_start":6,"qualified_day":null},{"finished_day":5,"run_start":3,"qualified_day":4}]',
            'x', paused);
        raise exception 'accepted steps out of order';
    exception when invalid_parameter_value then null;
    end;
    begin
        perform public.werdy_flag_scan_finish(student, cohort, lease, head, scan->>'plan_hash', '[]', 'x', paused);
        raise exception 'accepted a scan without steps';
    exception when invalid_parameter_value then null;
    end;
    begin
        perform public.werdy_flag_scan_save(student, lease, head, 'x', '[]');
        raise exception 'accepted a malformed checkpoint';
    exception when invalid_parameter_value then null;
    end;
end $$;

reset role;
do $$
begin
    if (select warnings from gap_warnings where kind = 'late_note') <> 2 then
        raise exception 'a stale result issued a warning';
    end if;
end $$;

-- A checkpoint past the head cannot be from this stream.
update werdy_private.flag_scan_progress set checkpoint_cursor = 7
    where owner = (select id from gap_people where kind = 'late_note');
set local role service_role;
do $$
declare scan jsonb := (select c.scan from gap_claims c where c.kind = 'late_note');
begin
    if public.werdy_flag_scan_resume((scan->>'owner')::uuid, (scan->>'lease')::uuid)
        is distinct from '{"checkpoint":null,"base_day":5,"replay":null}'::jsonb then
        raise exception 'resumed from a checkpoint past the head';
    end if;
end $$;

-- A scan that read no new change sends no checkpoint, and keeps its day ends.
do $$
declare
    scan jsonb := (select c.scan from gap_claims c where c.kind = 'steady');
    student uuid := (scan->>'owner')::uuid;
    lease uuid := (scan->>'lease')::uuid;
    unchanged jsonb := '{"base_day":5,"replay":null,"boundaries":[{"day":7,"start_ms":1,"end_ms":2}]}';
    quiet jsonb := '[{"finished_day":6,"run_start":null,"qualified_day":null}]';
begin
    if public.werdy_flag_scan_finish(student, (scan->>'cohort')::uuid, lease, (scan->>'head')::bigint,
        scan->>'plan_hash', quiet, null, unchanged) is distinct from true then
        raise exception 'an unchanged scan was rejected';
    end if;
    if public.werdy_flag_scan_resume(student, lease) is distinct from
        '{"checkpoint":"saved steady","base_day":6,"replay":null,"boundaries":[{"day":7,"start_ms":1,"end_ms":2}]}'::jsonb then
        raise exception 'an unchanged scan lost its checkpoint or day ends';
    end if;
    begin
        perform public.werdy_flag_scan_save(student, lease, (scan->>'head')::bigint, 'x',
            jsonb_build_object('base_day', 5, 'replay', null, 'boundaries',
                (select jsonb_agg(jsonb_build_object('day', d, 'start_ms', d, 'end_ms', d + 1))
                    from generate_series(1, 501) d)));
        raise exception 'accepted too many day ends';
    exception when invalid_parameter_value then null;
    end;
    begin
        perform public.werdy_flag_scan_save(student, lease, (scan->>'head')::bigint, 'x',
            '{"base_day":5,"replay":null,"boundaries":{}}');
        raise exception 'accepted day ends that are not a list';
    exception when invalid_parameter_value then null;
    end;
end $$;

-- A missing checkpoint never gains progress from a scan that sent none.
reset role;
update werdy_private.flag_scan_progress set checkpoint = null
    where owner = (select id from gap_people where kind = 'steady');
set local role service_role;
do $$
declare scan jsonb := (select c.scan from gap_claims c where c.kind = 'steady');
begin
    perform public.werdy_flag_scan_save((scan->>'owner')::uuid, (scan->>'lease')::uuid,
        (scan->>'head')::bigint, null, '{"base_day":9,"replay":null}');
    if public.werdy_flag_scan_resume((scan->>'owner')::uuid, (scan->>'lease')::uuid)->'base_day'
        is distinct from '6'::jsonb then
        raise exception 'stored progress without its checkpoint';
    end if;
end $$;

-- A student skipped for time goes first in the next claim, under a new lease.
do $$
declare scan jsonb := (select c.scan from gap_claims c where c.kind = 'early_note');
begin
    if public.werdy_flag_scan_release((scan->>'owner')::uuid, gen_random_uuid()) then
        raise exception 'another lease released a student';
    end if;
    if public.werdy_flag_scan_release((scan->>'owner')::uuid, (scan->>'lease')::uuid) is distinct from true then
        raise exception 'the current lease could not release its student';
    end if;
    if public.werdy_flag_scan_resume((scan->>'owner')::uuid, (scan->>'lease')::uuid) is not null then
        raise exception 'a released lease still read the checkpoint';
    end if;
    if public.werdy_flag_scan_claim(1)->0->>'owner' is distinct from scan->>'owner' then
        raise exception 'a released student was not claimed first';
    end if;
end $$;

reset role;
set local role authenticated;
do $$
begin
    perform set_config('request.jwt.claim.sub', (select id::text from gap_people where kind = 'mentor'), true);
    perform public.werdy_flag_scan_resume((select id from gap_people where kind = 'steady'), gen_random_uuid());
    raise exception 'an app account read a scan checkpoint';
exception when insufficient_privilege then null;
end $$;

rollback;

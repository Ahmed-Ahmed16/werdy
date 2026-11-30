-- The scan claim returns students in the order it picked them (PR #269 review).
-- A released student (picked_at = 0) must come before one picked earlier,
-- even when its owner id sorts later, so the worker reaches it first. And with
-- two costly restores, a third student is still reached (PR #275 review).
begin;
set local request.jwt.claim.sub = '';

create temporary table order_people(kind text primary key, id uuid not null);
grant select on order_people to authenticated, service_role;
-- 'released' gets the larger id, so pick order and owner order differ.
insert into order_people values
    ('waited', '00000000-0000-4000-8000-0000000000a1'),
    ('released', '00000000-0000-4000-8000-0000000000a2'),
    ('fresh', '00000000-0000-4000-8000-0000000000a3'),
    ('heavy_a', '00000000-0000-4000-8000-0000000000b1'),
    ('heavy_b', '00000000-0000-4000-8000-0000000000b2'),
    ('light_c', '00000000-0000-4000-8000-0000000000b3');
insert into auth.users(id, email) select id, kind || '@flag-order.test' from order_people;
insert into public.werdy_cohorts(name) values ('Order cohort');
insert into public.werdy_cohort_students(owner, cohort_id)
    select p.id, c.id from order_people p, public.werdy_cohorts c where c.name = 'Order cohort';

set local role authenticated;
select set_config('request.jwt.claim.sub', id::text, true) from order_people where kind = 'waited';
do $$
declare
    student record;
    day_number bigint := public.werdy_sync_server_time() / 86400000;
    plan jsonb;
begin
    select jsonb_agg(jsonb_build_object('day', day, 'start_ms', day * 86400000,
        'end_ms', (day + 1) * 86400000) order by day)
        into plan from generate_series(day_number, day_number + public.werdy_day_boundary_window() - 1) day;
    for student in select id from order_people loop
        perform set_config('request.jwt.claim.sub', student.id::text, true);
        perform public.werdy_day_boundaries_replace(plan);
    end loop;
end $$;

-- Keep the tick students out of the first check with a pick far ahead.
reset role;
insert into werdy_private.flag_scan_progress(owner, picked_at, lease)
    select id, 9000000000000000, gen_random_uuid() from order_people
    where kind in ('heavy_a', 'heavy_b', 'light_c');

-- 'waited' was picked long ago, 'released' was let go, 'fresh' was never
-- picked. Pick order: released and fresh (0, by owner), then waited.
insert into werdy_private.flag_scan_progress(owner, picked_at, lease)
    select id, case kind when 'waited' then 1 else 0 end, gen_random_uuid()
    from order_people where kind in ('waited', 'released');

set local role service_role;
do $$
declare
    order_seen text[];
begin
    select array_agg(p.kind order by s.position) into order_seen
        from jsonb_array_elements(public.werdy_flag_scan_claim(20)) with ordinality s(scan, position)
        join order_people p on p.id = (s.scan->>'owner')::uuid;
    if order_seen is distinct from array['released', 'fresh', 'waited'] then
        raise exception 'the claim did not return students in pick order: %', order_seen;
    end if;
end $$;

-- Ticks with two costly restores. Each tick the worker runs the first student
-- it gets, which uses the whole budget, and releases the rest. Between ticks
-- the picks age past the 45 second wait. light_c must run by tick three.
-- Every tick student starts unpicked; the first check's students leave.
reset role;
delete from werdy_private.flag_scan_progress where owner in (select id from order_people);
delete from public.werdy_cohort_students
    where owner in (select id from order_people where kind in ('waited', 'released', 'fresh'));
do $$
declare
    tick integer;
    scans jsonb;
    scan jsonb;
    ran text;
    order_ran text[] := '{}';
begin
    for tick in 1..3 loop
        scans := public.werdy_flag_scan_claim(20);
        select p.kind into ran from order_people p where p.id = (scans->0->>'owner')::uuid;
        order_ran := order_ran || ran;
        for scan in select value from jsonb_array_elements(scans) with ordinality e(value, n) where n > 1 loop
            perform public.werdy_flag_scan_release((scan->>'owner')::uuid, (scan->>'lease')::uuid);
        end loop;
        update werdy_private.flag_scan_progress
            set picked_at = picked_at - 60000, prior_picked_at = prior_picked_at - 60000
            where owner in (select id from order_people) and picked_at > 0;
    end loop;
    if not 'light_c' = any(order_ran) then
        raise exception 'two costly restores kept a third student waiting: %', order_ran;
    end if;
end $$;

rollback;

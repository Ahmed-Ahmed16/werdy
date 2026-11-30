-- The scan claim returns students in the order it picked them (PR #269 review).
-- A released student (picked_at = 0) must come before one picked earlier,
-- even when its owner id sorts later, so the worker reaches it first.
begin;
set local request.jwt.claim.sub = '';

create temporary table order_people(kind text primary key, id uuid not null);
grant select on order_people to authenticated, service_role;
-- 'released' gets the larger id, so pick order and owner order differ.
insert into order_people values
    ('waited', '00000000-0000-4000-8000-0000000000a1'),
    ('released', '00000000-0000-4000-8000-0000000000a2'),
    ('fresh', '00000000-0000-4000-8000-0000000000a3');
insert into auth.users(id, email) select id, kind || '@flag-order.test' from order_people;
insert into public.werdy_cohorts(name) values ('Order cohort');
insert into public.werdy_cohort_students(owner, cohort_id)
    select p.id, c.id from order_people p, public.werdy_cohorts c where c.name = 'Order cohort';

set local role authenticated;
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

-- 'waited' was picked long ago, 'released' was let go, 'fresh' was never
-- picked. Pick order: released and fresh (0, by owner), then waited.
reset role;
insert into werdy_private.flag_scan_progress(owner, picked_at, lease)
    select id, case kind when 'waited' then 1 else 0 end, gen_random_uuid()
    from order_people where kind <> 'fresh';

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

rollback;

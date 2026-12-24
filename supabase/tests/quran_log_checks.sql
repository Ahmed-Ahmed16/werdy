-- Quran logs and the Quran plan (issue #530). The server accepts their two
-- forms and no other, a person who follows may read them, nobody else can read
-- them, and only the owner can write them. Rust reads the same forms, so the
-- server and the app agree. Run as the database owner after every migration.
-- Everything rolls back.
begin;
set local request.jwt.claim.sub = '';

do $$
begin
    assert not pg_catalog.has_function_privilege('anon', 'werdy_private.sync_valid(jsonb,text)', 'execute');
    assert not pg_catalog.has_function_privilege('authenticated', 'werdy_private.sync_valid(jsonb,text)', 'execute');
end $$;

-- A memorised log, then one field replaced.
create function pg_temp.log(field text default null, value jsonb default null,
    id text default '0000000000000000000000000000000a')
returns jsonb language sql as $$
    select pg_catalog.jsonb_build_object('QuranLog', pg_catalog.jsonb_build_object('id', id, 'log',
        '{"kind":"memorised","day":20807,"ranges":[[0,2]],"filled":[],"entered_on":20807}'::jsonb
            || case when field is null then '{}'::jsonb
                else pg_catalog.jsonb_build_object(field, value) end))
$$;

create function pg_temp.apart(count integer) returns jsonb language sql as $$
    select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_array(at * 2, at * 2 + 1) order by at)
    from pg_catalog.generate_series(0, count - 1) as at
$$;

create function pg_temp.deeds(count integer) returns jsonb language sql as $$
    select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('install', pg_catalog.repeat('a', 128),
        'sequence', 18446744073709551615 - at) order by at)
    from pg_catalog.generate_series(0, count - 1) as at
$$;

create function pg_temp.largest() returns jsonb language sql as $$
    select pg_catalog.jsonb_set(pg_temp.log('ranges', pg_temp.apart(200)),
        '{QuranLog,log,filled}', pg_temp.deeds(8))
$$;

create temporary table quran_cases(label text, change jsonb, expected boolean) on commit drop;
insert into quran_cases values
    ('memorised', pg_temp.log(), true),
    ('revised', pg_temp.log('kind', '"revised"'), true),
    ('the whole Quran', pg_temp.log('ranges', '[[0,12472]]'), true),
    ('200 ranges', pg_temp.log('ranges', pg_temp.apart(200)), true),
    ('8 deeds', pg_temp.log('filled', pg_temp.deeds(8)), true),
    ('the largest log', pg_temp.largest(), true),
    ('before', '{"QuranLog":{"id":"00000000000000000000000000000001","log":{"kind":"before","day":null,"ranges":[[0,10]],"filled":[],"entered_on":20807}}}', true),
    ('before with nothing', '{"QuranLog":{"id":"00000000000000000000000000000001","log":{"kind":"before","day":null,"ranges":[],"filled":[],"entered_on":20807}}}', true),
    ('deleted', '{"QuranLog":{"id":"ffffffffffffffffffffffffffffffff","log":null}}', true),
    ('plan', '{"Setting":{"QuranPlan":{"direction":"from_naas","new_paused":false}}}', true),
    ('plan with no direction', '{"Setting":{"QuranPlan":{"direction":null,"new_paused":true}}}', true),
    ('a direction added later', '{"Setting":{"QuranPlan":{"direction":"from_the_middle","new_paused":false}}}', true),
    -- Invalid logs.
    ('reversed range', pg_temp.log('ranges', '[[2,0]]'), false),
    ('empty range', pg_temp.log('ranges', '[[2,2]]'), false),
    ('out of order', pg_temp.log('ranges', '[[4,6],[0,2]]'), false),
    ('overlapping', pg_temp.log('ranges', '[[0,5],[4,8]]'), false),
    ('touching', pg_temp.log('ranges', '[[0,5],[5,8]]'), false),
    ('past the end', pg_temp.log('ranges', '[[0,12473]]'), false),
    ('below zero', pg_temp.log('ranges', '[[-1,2]]'), false),
    ('a fraction', pg_temp.log('ranges', '[[0,2.5]]'), false),
    ('a range of one', pg_temp.log('ranges', '[[0]]'), false),
    ('a range of three', pg_temp.log('ranges', '[[0,2,4]]'), false),
    ('a range that is no array', pg_temp.log('ranges', '[0]'), false),
    ('ranges that are no array', pg_temp.log('ranges', '{}'), false),
    ('201 ranges', pg_temp.log('ranges', pg_temp.apart(201)), false),
    ('nothing memorised', pg_temp.log('ranges', '[]'), false),
    ('9 deeds', pg_temp.log('filled', pg_temp.deeds(9)), false),
    ('a bad deed', pg_temp.log('filled', '[{"install":"t","sequence":0}]'), false),
    ('deeds that are no array', pg_temp.log('filled', 'null'), false),
    ('unknown kind', pg_temp.log('kind', '"listened"'), false),
    ('before under another id', pg_temp.log('kind', '"before"'), false),
    ('before with a day', '{"QuranLog":{"id":"00000000000000000000000000000001","log":{"kind":"before","day":20807,"ranges":[],"filled":[],"entered_on":20807}}}', false),
    ('a day on the before id', pg_temp.log(id => '00000000000000000000000000000001'), false),
    ('memorised with no day', pg_temp.log('day', 'null'), false),
    ('a day as text', pg_temp.log('day', '"20807"'), false),
    ('no entry day', pg_temp.log('entered_on', 'null'), false),
    ('an extra field', pg_temp.log('location', '"home"'), false),
    ('a missing field', pg_temp.log() #- '{QuranLog,log,filled}', false),
    ('zero id', pg_temp.log(id => '00000000000000000000000000000000'), false),
    ('short id', pg_temp.log(id => 'a'), false),
    ('id with capitals', pg_temp.log(id => '0000000000000000000000000000000A'), false),
    ('a number id', '{"QuranLog":{"id":5,"log":null}}', false),
    ('no log key', '{"QuranLog":{"id":"0000000000000000000000000000000a"}}', false),
    ('log that is a word', '{"QuranLog":{"id":"0000000000000000000000000000000a","log":"all"}}', false),
    ('two changes in one', pg_temp.log() || '{"ChosenSet":{"key":"prayers","chosen":true}}', false),
    -- Invalid plans.
    ('empty direction', '{"Setting":{"QuranPlan":{"direction":"","new_paused":false}}}', false),
    ('a long direction', pg_catalog.jsonb_build_object('Setting', pg_catalog.jsonb_build_object('QuranPlan',
        pg_catalog.jsonb_build_object('direction', pg_catalog.repeat('a', 129), 'new_paused', false))), false),
    ('pause as text', '{"Setting":{"QuranPlan":{"direction":null,"new_paused":"yes"}}}', false),
    ('no pause', '{"Setting":{"QuranPlan":{"direction":null}}}', false),
    ('a plan with amounts', '{"Setting":{"QuranPlan":{"direction":null,"new_paused":false,"revise":20}}}', false),
    ('plan and theme together', '{"Setting":{"QuranPlan":{"direction":null,"new_paused":false},"Theme":"dark"}}', false);

do $$
declare
    c record;
    got boolean;
begin
    for c in select * from quran_cases loop
        got := werdy_private.sync_valid(c.change, 'change');
        assert got is not distinct from c.expected,
            pg_catalog.format('%s: gave %s, wanted %s', c.label, got, c.expected);
        -- The same change on the path a push takes.
        got := werdy_private.sync_valid(pg_catalog.jsonb_build_object(
            'install', 'quran_test', 'operation', 1, 'change', c.change), 'pending');
        assert got is not distinct from c.expected,
            pg_catalog.format('%s: pending gave %s, wanted %s', c.label, got, c.expected);
    end loop;
end $$;

-- Who can read and write them. The owner is a cohort student of the mentor and
-- is followed by a family watcher. The third person follows nobody.
create temporary table quran_people(name text primary key, id uuid not null) on commit drop;
insert into quran_people select name, pg_catalog.gen_random_uuid()
    from pg_catalog.unnest(array['owner', 'family', 'mentor', 'third', 'cohort']) as name;
grant select on quran_people to authenticated;
insert into auth.users(id, email)
    select id, name || '@quran.test' from quran_people where name <> 'cohort';

create function pg_temp.person(wanted text) returns uuid language sql as $$
    select id from quran_people where name = wanted
$$;

create function pg_temp.act_as(wanted text) returns void language sql as $$
    select pg_catalog.set_config('request.jwt.claims',
        pg_catalog.jsonb_build_object('sub', pg_temp.person(wanted), 'role', 'authenticated')::text, true)
$$;

-- Runs as the caller and proves the statement is refused with one SQLSTATE.
create function pg_temp.refused(statement text, expected text) returns void
language plpgsql as $$
begin
    begin
        execute statement;
    exception when others then
        if sqlstate = expected then return; end if;
        raise exception 'wrong error % (wanted %) for: %', sqlstate, expected, statement;
    end;
    raise exception 'was not refused: %', statement;
end $$;

do $$
declare
    cohort uuid;
begin
    cohort := werdy_private.cohort_create('Quran logs');
    update quran_people set id = cohort where name = 'cohort';
    perform werdy_private.cohort_appoint('Quran logs', 'mentor@quran.test');
    insert into public.werdy_shares(owner, watcher, created_at, cohort_consent)
        values (pg_temp.person('owner'), pg_temp.person('mentor'), 1, true);
    insert into public.werdy_shares(owner, watcher, created_at)
        values (pg_temp.person('owner'), pg_temp.person('family'), 1);
end $$;

select pg_temp.act_as('mentor');
select public.werdy_cohort_set_student(pg_temp.person('owner'), pg_temp.person('cohort'));

-- The owner pushes the largest log, another one, its deletion and the plan.
select pg_temp.act_as('owner');
set local role authenticated;
do $$
declare
    reply jsonb;
begin
    reply := public.werdy_sync_push(pg_catalog.jsonb_build_array(
        pg_catalog.jsonb_build_object('install', 'phone', 'operation', 1, 'change',
            pg_temp.largest()),
        pg_catalog.jsonb_build_object('install', 'phone', 'operation', 2, 'change',
            pg_temp.log(id => '0000000000000000000000000000000b')),
        '{"install":"phone","operation":3,"change":{"QuranLog":{"id":"0000000000000000000000000000000b","log":null}}}'::jsonb,
        '{"install":"phone","operation":4,"change":{"Setting":{"QuranPlan":{"direction":"from_naas","new_paused":true}}}}'::jsonb));
    assert reply->>'cursor' = '4', 'the owner push was not saved';
end $$;
reset role;

-- A family watcher reads them and writes nothing.
select pg_temp.act_as('family');
set local role authenticated;
do $$
declare
    owner_id uuid := pg_temp.person('owner');
    op text := pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
        'install', 'cohort_family', 'operation', 1, 'change', pg_temp.log()))::text;
    pulled jsonb;
begin
    pulled := public.werdy_watch_pull(owner_id, 0, 50);
    assert pg_catalog.jsonb_array_length(pulled->'changes') = 4, 'the watcher does not get every row';
    assert pulled #>> '{changes,0,pending,change,QuranLog,log,kind}' = 'memorised', 'no log';
    assert pulled #> '{changes,2,pending,change,QuranLog,log}' = 'null'::jsonb, 'no deletion';
    assert pulled #>> '{changes,3,pending,change,Setting,QuranPlan,new_paused}' = 'true', 'no plan';
    assert not exists (select 1 from public.werdy_sync_changes c where c.owner = owner_id),
        'the table shows rows of another person';
    perform pg_temp.refused(pg_catalog.format(
        'insert into public.werdy_sync_changes(owner, sequence, received_at, install, operation, pending)
            values (%L, 9, 0, ''intruder'', 1, ''{}'')', owner_id), '42501');
    perform pg_temp.refused('update public.werdy_sync_changes set received_at = 0', '42501');
    perform pg_temp.refused('delete from public.werdy_sync_changes', '42501');
    perform pg_temp.refused(pg_catalog.format(
        'select public.werdy_watcher_push(%L, %L::jsonb)', owner_id, op), '42501');
end $$;
reset role;

-- A mentor reads them too, and every way a mentor can write refuses them.
select pg_temp.act_as('mentor');
set local role authenticated;
do $$
declare
    owner_id uuid := pg_temp.person('owner');
    cohort uuid := pg_temp.person('cohort');
    change jsonb;
    op jsonb;
begin
    assert pg_catalog.jsonb_array_length(public.werdy_watch_pull(owner_id, 0, 50)->'changes') = 4,
        'the mentor does not get every row';
    foreach change in array array[
        pg_temp.log(),
        '{"QuranLog":{"id":"0000000000000000000000000000000a","log":null}}'::jsonb,
        '{"Setting":{"QuranPlan":{"direction":null,"new_paused":false}}}'::jsonb
    ] loop
        op := pg_catalog.jsonb_build_object('install', 'cohort_mentor', 'operation', 1, 'change', change);
        perform pg_temp.refused(pg_catalog.format('select public.werdy_watcher_push(%L, %L::jsonb)',
            owner_id, pg_catalog.jsonb_build_array(op)), '42501');
        perform pg_temp.refused(pg_catalog.format('select public.werdy_cohort_push(%L, %L::jsonb)',
            cohort, pg_catalog.jsonb_build_array(op)), '42501');
        perform pg_temp.refused(pg_catalog.format(
            'select public.werdy_watcher_save_deed_note(%L, %L::jsonb, 4, false)', owner_id, op), '42501');
        perform pg_temp.refused(pg_catalog.format(
            'select public.werdy_watcher_archive_deed_note(%L, %L::jsonb)', owner_id, op), '42501');
        perform pg_temp.refused(pg_catalog.format(
            'select public.werdy_watcher_archive_note(%L, %L::jsonb)', owner_id, op), '42501');
        -- Only a starter deed header gets past this one's own check.
        perform pg_temp.refused(pg_catalog.format(
            'select public.werdy_watcher_edit_starter(%L, %L::jsonb, 4)', owner_id, op), '22023');
    end loop;
end $$;
reset role;

-- A person who does not follow can not read them.
select pg_temp.act_as('third');
set local role authenticated;
do $$
declare
    owner_id uuid := pg_temp.person('owner');
begin
    assert not exists (select 1 from public.werdy_sync_changes c where c.owner = owner_id),
        'the table shows rows to a stranger';
    perform pg_temp.refused(pg_catalog.format('select public.werdy_watch_pull(%L, 0, 50)', owner_id), '42501');
end $$;
reset role;

set local role anon;
do $$
begin
    perform pg_temp.refused('select 1 from public.werdy_sync_changes', '42501');
    perform pg_temp.refused(pg_catalog.format('select public.werdy_watch_pull(%L, 0, 50)',
        pg_catalog.gen_random_uuid()), '42501');
end $$;
reset role;

do $$
begin
    assert (select pg_catalog.count(*) from public.werdy_sync_changes c
        where c.owner = pg_temp.person('owner')) = 4, 'a watcher changed the owner stream';
    assert not exists (select 1 from werdy_private.cohort_ops o
        where o.cohort_id = pg_temp.person('cohort')), 'a cohort write was logged';
end $$;

rollback;

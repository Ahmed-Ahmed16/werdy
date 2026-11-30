-- Run as the database owner after every migration, including
-- 20261201000000_cohorts.sql. Everything rolls back. If a check fails, issue
-- "rollback" before running another script.
-- Decision 0053, tickets #232, #233, #234, #242.
begin;
set local request.jwt.claim.sub = '';

create temporary table ct(name text primary key, id uuid not null);
grant select on ct to authenticated;
insert into ct select n, pg_catalog.gen_random_uuid()
    from unnest(array['m1','m2','m3','m4','s1','s2','s3','fam','x','y','c1','c2']) as n;
insert into auth.users(id, email)
    select id, name || '@cohort.test' from ct where name not in ('c1','c2');

-- A helper that proves a statement is refused with one exact SQLSTATE. It runs
-- as the caller, so a role change before the call applies to the statement.
create function public.test_refused(stmt text, expected text) returns void
language plpgsql as $$
begin
    begin
        execute stmt;
    exception when others then
        if sqlstate = expected then return; end if;
        raise exception 'wrong error % (wanted %) for: %', sqlstate, expected, stmt;
    end;
    raise exception 'was not refused: %', stmt;
end $$;
grant execute on function public.test_refused(text, text) to authenticated;

-- Owner setup: two cohorts, three mentors, the limit, shares (accepted watch requests).
do $$
declare c1 uuid; c2 uuid;
begin
    c1 := werdy_private.cohort_create('Cohort 1');
    c2 := werdy_private.cohort_create('Cohort 2');
    update ct set id = c1 where name = 'c1';
    update ct set id = c2 where name = 'c2';
    perform werdy_private.cohort_appoint('Cohort 1', 'M1@cohort.test');
    perform werdy_private.cohort_appoint('cohort 1', 'm2@cohort.test');
    perform werdy_private.cohort_appoint('Cohort 1', 'm3@cohort.test');
    perform werdy_private.cohort_appoint('Cohort 2', 'm1@cohort.test');
    -- A fourth mentor is refused, and an appoint twice is not a second mentor.
    perform public.test_refused($q$select werdy_private.cohort_appoint('Cohort 1', 'm4@cohort.test')$q$, 'P0001');
    perform werdy_private.cohort_appoint('Cohort 1', 'm1@cohort.test');
    if (select count(*) from public.werdy_cohort_watchers where cohort_id = c1) <> 3 then
        raise exception 'mentor count wrong';
    end if;
    -- A deleted setting row falls back to 3, it does not break the limit.
    delete from werdy_private.cohort_settings where key = 'cohort_watcher_limit';
    perform public.test_refused($q$select werdy_private.cohort_appoint('Cohort 1', 'm4@cohort.test')$q$, 'P0001');
    insert into werdy_private.cohort_settings values ('cohort_watcher_limit', 3);
    -- Settings rows exist.
    if (select count(*) from werdy_private.cohort_settings where key in
        ('cohort_watcher_limit','under_logged_percent','flag_run_days','boundary_days_ahead')) <> 4 then
        raise exception 'settings rows missing';
    end if;
    -- Unknown cohort and unknown email are errors, not crashes.
    perform public.test_refused($q$select werdy_private.cohort_appoint('Nope', 'm1@cohort.test')$q$, '22023');
    perform public.test_refused($q$select werdy_private.cohort_appoint('Cohort 2', 'nobody@cohort.test')$q$, '22023');
    perform public.test_refused($q$select werdy_private.cohort_create('Cohort 1')$q$, '23505');
    -- Dismiss then appoint another.
    perform werdy_private.cohort_dismiss('Cohort 1', 'm3@cohort.test');
    perform werdy_private.cohort_appoint('Cohort 1', 'm4@cohort.test');
    perform werdy_private.cohort_dismiss('Cohort 1', 'm4@cohort.test');
    perform werdy_private.cohort_appoint('Cohort 1', 'm3@cohort.test');
    if jsonb_array_length(werdy_private.cohort_list()->'cohorts') <> 2
        or (werdy_private.cohort_list()->>'limit')::int <> 3 then
        raise exception 'list wrong';
    end if;
end $$;
-- Accepted watch requests: s1, s2, s3 each share with m1; s1 also with a family watcher.
insert into public.werdy_shares(owner, watcher, created_at, cohort_consent)
    select s.id, m.id, 1, true from ct s, ct m where s.name in ('s1','s2') and m.name = 'm1';
insert into public.werdy_shares(owner, watcher, created_at)
    select s.id, f.id, 1 from ct s, ct f where s.name = 's1' and f.name = 'fam';
-- A family share still permits reads but does not establish cohort consent.
insert into public.werdy_shares(owner, watcher, created_at)
    select s.id, m.id, 1 from ct s, ct m where s.name = 'x' and m.name = 'm1';

-- An existing family share stays live through a legacy acceptance and an
-- upgrade where both people explicitly consent.
insert into public.werdy_shares(owner, watcher, created_at)
    select s.id, m.id, 1 from ct s, ct m where s.name = 's3' and m.name = 'm1';
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 's3';
set local role authenticated;
select public.test_refused($q$select public.werdy_request_send('m1@cohort.test', 'watch_me')$q$, '22023');
select public.werdy_request_send('m1@cohort.test', 'watch_me', true);
reset role;
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm1';
set local role authenticated;
do $$
declare c1 uuid := (select id from ct where name = 'c1');
        s3 uuid := (select id from ct where name = 's3');
        ordinary jsonb := public.werdy_request_incoming()->0;
        modern jsonb := public.werdy_request_incoming_with_consent()->0;
begin
    if ordinary ? 'cohort_consent' or modern->>'cohort_consent' is distinct from 'true' then
        raise exception 'incoming response does not preserve both contracts';
    end if;
    if public.werdy_request_accept((ordinary->>'id')::uuid)->>'ok' is distinct from 'true' then
        raise exception 'legacy accept should retain family sharing';
    end if;
    if jsonb_array_length(public.werdy_watch_pull(s3, 0, 5)->'changes') <> 0 then
        raise exception 'existing ordinary share lost access';
    end if;
    perform public.test_refused(format('select public.werdy_cohort_set_student(%L, %L)', s3, c1), '42501');
end $$;
reset role;
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 's3';
set local role authenticated;
select public.werdy_request_send('m1@cohort.test', 'watch_me', true);
reset role;
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm1';
set local role authenticated;
select public.werdy_request_accept((public.werdy_request_incoming_with_consent()->0->>'id')::uuid, true);
reset role;
do $$
begin
    if not exists (select 1 from public.werdy_shares s join ct student on student.id = s.owner
        join ct mentor on mentor.id = s.watcher where student.name = 's3' and mentor.name = 'm1'
            and s.cohort_consent and s.created_at = 1) then
        raise exception 'explicit upgrade replaced or failed to update the family share';
    end if;
end $$;

-- Projecting a mixed crossing into a share preserves read only access.
-- A later crossing with explicit consent in both directions can upgrade it.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'y';
set local role authenticated;
select public.werdy_request_send('m1@cohort.test', 'watch_me');
reset role;
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm1';
set local role authenticated;
select public.werdy_request_send('y@cohort.test', 'watch_them', true);
do $$
declare c1 uuid := (select id from ct where name = 'c1');
        y uuid := (select id from ct where name = 'y');
begin
    if jsonb_array_length(public.werdy_watch_pull(y, 0, 5)->'changes') <> 0 then
        raise exception 'mixed request did not establish a regular share';
    end if;
    perform public.test_refused(format('select public.werdy_cohort_set_student(%L, %L)', y, c1), '42501');
end $$;
reset role;
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'y';
set local role authenticated;
select public.werdy_request_send('m1@cohort.test', 'watch_me', true);
reset role;
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm1';
set local role authenticated;
select public.werdy_request_send('y@cohort.test', 'watch_them', true);
do $$
declare c1 uuid := (select id from ct where name = 'c1');
        y uuid := (select id from ct where name = 'y');
begin
    if not exists (select 1 from jsonb_array_elements(public.werdy_cohort_candidates(c1)) candidate
        where candidate->>'id' = y::text) then
        raise exception 'explicit crossing is missing from enrollment candidates';
    end if;
    perform public.werdy_share_leave(y);
end $$;
reset role;

-- m1, a watcher, connects students.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm1';
set local role authenticated;
do $$
declare c1 uuid := (select id from ct where name = 'c1');
        s1 uuid := (select id from ct where name = 's1');
        s2 uuid := (select id from ct where name = 's2');
        s3 uuid := (select id from ct where name = 's3');
        x uuid := (select id from ct where name = 'x');
begin
    if jsonb_array_length(public.werdy_cohort_candidates(c1)) <> 3 then
        raise exception 'wrong enrollment candidates';
    end if;
    -- A family share alone does not allow enrollment.
    perform public.test_refused(format('select public.werdy_cohort_set_student(%L, %L)', x, c1), '42501');
    -- s3 accepted m1 in setup, so m1 may. First show a mentor without a share can not (m2 below).
    perform public.werdy_cohort_set_student(s1, c1);
    perform public.werdy_cohort_set_student(s2, c1);
    perform public.test_refused(format('select public.werdy_cohort_set_student(%L, %L, true)', s1,
        (select id from ct where name = 'c2')), '22023');
    -- Idempotent.
    perform public.werdy_cohort_set_student(s1, c1);
    if jsonb_array_length(public.werdy_cohort_mine()) <> 2 then raise exception 'm1 watches two cohorts'; end if;
    if (select jsonb_array_length(e->'students') from jsonb_array_elements(public.werdy_cohort_mine()) e
        where e->>'name' = 'Cohort 1') <> 2 then raise exception 'students list wrong'; end if;
    -- A student in a cohort is in one cohort only: the table key forbids a second row.
    perform public.test_refused(format('insert into public.werdy_cohort_students(owner, cohort_id) values (%L, %L)', s1, c1), '42501');
end $$;
reset role;
-- At most one cohort per student, checked as owner.
do $$
begin
    perform public.test_refused(format('insert into public.werdy_cohort_students(owner, cohort_id) values (%L, %L)',
        (select id from ct where name = 's1'), (select id from ct where name = 'c2')), '23505');
end $$;

-- m2 is a watcher of cohort 1 but has no share with anyone: the cohort still works for s1.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm2';
set local role authenticated;
do $$
declare s1 uuid := (select id from ct where name = 's1');
        s3 uuid := (select id from ct where name = 's3');
        c1 uuid := (select id from ct where name = 'c1');
        reply jsonb;
begin
    -- m2 can read s1 (a cohort student) with no share of their own.
    reply := public.werdy_watch_pull(s1, 0, 10);
    if reply->'changes' <> '[]'::jsonb then raise exception 'new student stream is empty at first'; end if;
    -- m2 can not put s3 in the cohort: s3 never accepted m2.
    perform public.test_refused(format('select public.werdy_cohort_set_student(%L, %L)', s3, c1), '42501');
    -- m2 can not read s3 (not in a cohort, no share).
    perform public.test_refused(format('select public.werdy_watch_pull(%L, 0, 10)', s3), '42501');
end $$;
reset role;

-- Watcher writes for one student.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm1';
set local role authenticated;
do $$
declare s1 uuid := (select id from ct where name = 's1');
        s3 uuid := (select id from ct where name = 's3');
        pulled jsonb;
        deed jsonb := '{"install":"cohort_m1","operation":1,"change":{"Deed":{"id":{"install":"cohort_m1","sequence":1},"row":{"created_on":20754,"archived_from":null,"past_archives":[],"name":{"text":"Read a page"},"starter_key":null}}}}';
        rule jsonb := '{"install":"cohort_m1","operation":2,"change":{"Rule":{"id":{"install":"cohort_m1","sequence":1},"from_day":20754,"rule":{"schedule":"every_day","target":null,"category":"quran","slot":"morning"}}}}';
        note jsonb := '{"install":"cohort_m1","operation":3,"change":{"Note":{"day":20754,"note":{"text":"Well done","credit":"half","entered_on":20755}}}}';
begin
    perform public.werdy_watcher_push(s1, jsonb_build_array(deed, rule, note));
    -- A retry of the same operations is a no op.
    perform public.werdy_watcher_push(s1, jsonb_build_array(deed, rule, note));
    pulled := public.werdy_watch_pull(s1, 0, 50);
    if jsonb_array_length(pulled->'changes') <> 3 then raise exception 'watcher writes missing, got %', pulled; end if;
    -- A failed batch cannot add an orphan rule or a partial deed.
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        jsonb_build_array(jsonb_set(note, '{operation}', '50'),
            jsonb_set(jsonb_set(rule, '{operation}', '51'), '{change,Rule,id,sequence}', '50'))), '22023');
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        jsonb_build_array(jsonb_set(jsonb_set(deed, '{operation}', '50'),
            '{change,Deed,id,sequence}', '50'))), '22023');
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        jsonb_build_array(jsonb_set(jsonb_set(deed, '{operation}', '50'), '{change,Deed,id,sequence}', '50'),
            jsonb_set(jsonb_set(jsonb_set(rule, '{operation}', '51'), '{change,Rule,id,sequence}', '50'),
                '{change,Rule,from_day}', '20755'),
            jsonb_set(jsonb_set(rule, '{operation}', '52'), '{change,Rule,id,sequence}', '50'))), '22023');
    -- Building a deed must still succeed after an attempted date or history edit.
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        jsonb_build_array(jsonb_set(jsonb_set(deed, '{operation}', '53'),
            '{change,Deed,row,created_on}', '20755'))), '22023');
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        jsonb_build_array(jsonb_set(jsonb_set(rule, '{operation}', '54'),
            '{change,Rule,from_day}', '20753'))), '22023');
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        jsonb_build_array(jsonb_set(jsonb_set(deed, '{operation}', '55'),
            '{change,Deed,row,past_archives}', '[[20755,20759],[20758,20761]]'))), '22023');
    if public.werdy_watch_pull(s1, 0, 50) is distinct from pulled then
        raise exception 'an invalid watcher batch changed the student stream';
    end if;
    -- Same id, different body: refused.
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        jsonb_build_array(jsonb_set(deed, '{change,Deed,row,name,text}', '"Other"'))), '22023');
    -- A mark is refused.
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        '[{"install":"cohort_m1","operation":9,"change":{"Mark":{"id":{"install":"cohort_m1","sequence":1},"day":20754,"entry":{"mark":"done","entered_on":20754}}}}]'), '42501');
    -- A setting is refused.
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        '[{"install":"cohort_m1","operation":9,"change":{"Setting":{"Theme":"dark"}}}]'), '42501');
    -- No hard delete of a deed or a note.
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        '[{"install":"cohort_m1","operation":9,"change":{"Deed":{"id":{"install":"cohort_m1","sequence":1},"row":null}}}]'), '42501');
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        '[{"install":"cohort_m1","operation":9,"change":{"Note":{"day":20754,"note":null}}}]'), '42501');
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        '[{"install":"cohort_m1","operation":91,"change":{"Note":{"day":20754,"note":{"text":"","credit":"none","entered_on":20754}}}}]'), '22023');
    -- Archive works: a deed row with archived_from.
    perform public.werdy_watcher_push(s1, '[{"install":"cohort_m1","operation":4,"change":{"Deed":{"id":{"install":"cohort_m1","sequence":1},"row":{"created_on":20754,"archived_from":20760,"past_archives":[],"name":{"text":"Read a page"},"starter_key":null}}}}]');
    -- Not under a cohort install: refused, and a student deed id is refused.
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        '[{"install":"phone","operation":9,"change":{"Note":{"day":1,"note":{"text":"a","credit":"none","entered_on":1}}}}]'), '22023');
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        '[{"install":"cohort_m1","operation":9,"change":{"Deed":{"id":{"install":"phone","sequence":1},"row":{"created_on":1,"archived_from":null,"past_archives":[],"name":null,"starter_key":null}}}}]'), '22023');
    -- Garbage is refused, not a crash.
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1, '"nope"'), '22023');
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1, '[{"x":1}]'), '22023');
    -- A student not in any cohort: refused (s3 is not in a cohort).
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s3, jsonb_build_array(deed)), '42501');
end $$;
reset role;

-- Cohort wide deed, then a late joiner.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm1';
set local role authenticated;
do $$
declare c1 uuid := (select id from ct where name = 'c1');
        c2 uuid := (select id from ct where name = 'c2');
        m1 uuid := (select id from ct where name = 'm1');
        m2 uuid := (select id from ct where name = 'm2');
        pulled jsonb;
        s2 uuid := (select id from ct where name = 's2');
        s3 uuid := (select id from ct where name = 's3');
        deed jsonb := '{"install":"cohort_m1","operation":20,"change":{"Deed":{"id":{"install":"cohort_m1","sequence":20},"row":{"created_on":20754,"archived_from":null,"past_archives":[],"name":{"text":"Fajr with the group"},"starter_key":null}}}}';
        rule jsonb := '{"install":"cohort_m1","operation":21,"change":{"Rule":{"id":{"install":"cohort_m1","sequence":20},"from_day":20754,"rule":{"schedule":"every_day","target":null,"category":"prayer","slot":"fajr"}}}}';
        edit jsonb := '{"install":"cohort_m1","operation":22,"change":{"Rule":{"id":{"install":"cohort_m1","sequence":20},"from_day":20760,"rule":{"schedule":"every_day","target":{"amount":2,"unit":"page"},"category":"prayer","slot":"fajr"}}}}';
begin
    -- The cohort log must be valid even while it has no students.
    perform public.test_refused(format('select public.werdy_cohort_push(%L, %L::jsonb)', c2,
        jsonb_build_array(deed)), '22023');
    perform public.werdy_cohort_push(c2, jsonb_build_array(deed, rule));
    perform public.test_refused(format('select public.werdy_cohort_push(%L, %L::jsonb)', c2,
        jsonb_build_array(jsonb_set(jsonb_set(rule, '{operation}', '53'),
            '{change,Rule,from_day}', '20753'))), '22023');
    perform set_config('request.jwt.claims', jsonb_build_object('sub', m2, 'role', 'authenticated')::text, true);
    perform public.werdy_cohort_push(c1, jsonb_build_array(deed, rule));
    perform public.werdy_cohort_push(c1, jsonb_build_array(deed, rule));
    -- s2 has the cohort deed and rule.
    if jsonb_array_length(public.werdy_watch_pull(s2, 0, 50)->'changes') <> 2 then
        raise exception 'cohort copy missing for s2';
    end if;
    -- A later edit (a new dated rule) reaches every copy from that day on.
    perform public.werdy_cohort_push(c1, jsonb_build_array(edit));
    if jsonb_array_length(public.werdy_watch_pull(s2, 0, 50)->'changes') <> 3 then
        raise exception 'cohort edit missing for s2';
    end if;
    perform public.test_refused(format('select public.werdy_cohort_push(%L, %L::jsonb)', c1,
        jsonb_build_array(jsonb_set(jsonb_set(deed, '{operation}', '53'),
            '{change,Deed,row,created_on}', '20755'))), '22023');
    if jsonb_array_length(public.werdy_watch_pull(s2, 0, 50)->'changes') <> 3 then
        raise exception 'an invalid cohort edit changed a student stream';
    end if;
    -- A watcher marks nothing, for the cohort either.
    perform public.test_refused(format('select public.werdy_cohort_push(%L, %L::jsonb)', c1,
        '[{"install":"cohort_m1","operation":30,"change":{"Mark":{"id":{"install":"cohort_m1","sequence":20},"day":20754,"entry":{"mark":"done","entered_on":20754}}}}]'), '42501');
    perform public.test_refused(format('select public.werdy_cohort_push(%L, %L::jsonb)', c1,
        jsonb_build_array(jsonb_set(rule, '{change,Rule,id,sequence}', '1'))), '42501');
    -- Notes are for one student.
    perform public.test_refused(format('select public.werdy_cohort_push(%L, %L::jsonb)', c1,
        '[{"install":"cohort_m1","operation":31,"change":{"Note":{"day":20754,"note":{"text":"a","credit":"none","entered_on":1}}}}]'), '22023');
    -- Not a watcher of that cohort: stranger cohort id.
    perform public.test_refused(format('select public.werdy_cohort_push(%L, %L::jsonb)', pg_catalog.gen_random_uuid(), jsonb_build_array(deed)), '42501');
    -- Late joiner s3 (accepted m1 in setup) gets the cohort deeds, edits included.
    perform set_config('request.jwt.claims', jsonb_build_object('sub', m1, 'role', 'authenticated')::text, true);
    perform public.werdy_cohort_set_student(s3, c1);
    pulled := public.werdy_watch_pull(s3, 0, 50);
    if jsonb_array_length(pulled->'changes') <> 3 then
        raise exception 'late joiner did not get the cohort deeds';
    end if;
    if (pulled #>> '{changes,0,pending,change,Deed,row,cohort_deed,added_by}') is distinct from m2::text
        or (pulled #>> '{changes,0,pending,change,Deed,row,cohort_deed,cohort_locked}') is distinct from 'true' then
        raise exception 'late joiner did not get the original creator and lock';
    end if;
end $$;
reset role;
-- m3 (a Cohort 1 mentor) can write cohort deeds; m4 (not appointed) can not.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm4';
set local role authenticated;
do $$
declare c1 uuid := (select id from ct where name = 'c1');
        s1 uuid := (select id from ct where name = 's1');
begin
    perform public.test_refused(format('select public.werdy_cohort_push(%L, %L::jsonb)', c1, '[]'), '42501');
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1, '[]'), '42501');
    perform public.test_refused(format('select public.werdy_watch_pull(%L, 0, 10)', s1), '42501');
    perform public.test_refused(format('select public.werdy_cohort_set_student(%L, null)', s1), '42501');
    if public.werdy_cohort_mine() <> '[]'::jsonb then raise exception 'stranger sees cohorts'; end if;
end $$;
reset role;

-- The student s1.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 's1';
set local role authenticated;
do $$
declare s1 uuid := (select id from ct where name = 's1');
        m1 uuid := (select id from ct where name = 'm1');
        fam uuid := (select id from ct where name = 'fam');
        c2 uuid := (select id from ct where name = 'c2');
        mine jsonb;
begin
    -- The student reads the cohort name and its watchers, read only.
    mine := public.werdy_my_cohort();
    if mine->>'name' is distinct from 'Cohort 1'
        or jsonb_array_length(mine->'watchers') is distinct from 3 then
        raise exception 'student can not see the cohort: %', mine;
    end if;
    -- The student's own deed stays editable.
    perform public.werdy_sync_push('[{"install":"phone","operation":1,"change":{"Deed":{"id":{"install":"phone","sequence":1},"row":{"created_on":20754,"archived_from":null,"past_archives":[],"name":{"text":"Own deed"},"starter_key":null}}}}]');
    perform public.werdy_sync_push('[{"install":"phone","operation":2,"change":{"Deed":{"id":{"install":"phone","sequence":1},"row":{"created_on":20754,"archived_from":20800,"past_archives":[],"name":{"text":"Own deed"},"starter_key":null}}}}]');
    -- The student marks a locked deed, which is theirs to do.
    perform public.werdy_sync_push('[{"install":"phone","operation":3,"change":{"Mark":{"id":{"install":"cohort_m1","sequence":1},"day":20754,"entry":{"mark":"done","entered_on":20754}}}}]');
    -- The student can not edit, archive or delete a watcher deed or its rules.
    perform public.test_refused($q$select public.werdy_sync_push('[{"install":"phone","operation":4,"change":{"Deed":{"id":{"install":"cohort_m1","sequence":1},"row":{"created_on":20754,"archived_from":null,"past_archives":[],"name":{"text":"Mine now"},"starter_key":null}}}}]')$q$, '42501');
    perform public.test_refused($q$select public.werdy_sync_push('[{"install":"phone","operation":4,"change":{"Deed":{"id":{"install":"cohort_m1","sequence":1},"row":null}}}]')$q$, '42501');
    perform public.test_refused($q$select public.werdy_sync_push('[{"install":"phone","operation":4,"change":{"Rule":{"id":{"install":"cohort_m1","sequence":20},"from_day":20770,"rule":{"schedule":"every_day","target":null,"category":"prayer","slot":"fajr"}}}}]')$q$, '42501');
    -- A whole batch with one locked edit writes nothing.
    perform public.test_refused($q$select public.werdy_sync_push('[{"install":"phone","operation":5,"change":{"Note":{"day":1,"note":null}}},{"install":"phone","operation":6,"change":{"Deed":{"id":{"install":"cohort_m1","sequence":20},"row":null}}}]')$q$, '42501');
    if exists (select 1 from public.werdy_sync_changes c where c.owner = s1 and c.install = 'phone' and c.operation = 5) then
        raise exception 'half a batch was written';
    end if;
    -- The student can not use a cohort install.
    perform public.test_refused($q$select public.werdy_sync_push('[{"install":"cohort_phone","operation":1,"change":{"Note":{"day":1,"note":null}}}]')$q$, '42501');
    -- The student can not remove a cohort watcher, nor set a cohort, nor write watcher rows.
    perform public.test_refused(format('select public.werdy_share_revoke(%L)', m1), '42501');
    perform public.test_refused(format('select public.werdy_cohort_set_student(%L, %L)', s1, c2), '22023');
    perform public.test_refused(format('select public.werdy_cohort_set_student(%L, null)', s1), '22023');
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1, '[]'), '42501');
    perform public.test_refused(format('delete from public.werdy_cohort_watchers where watcher = %L', m1), '42501');
    perform public.test_refused(format('update public.werdy_cohort_students set cohort_id = %L', c2), '42501');
    perform public.test_refused('select * from werdy_private.cohort_locks', '42501');
    -- A family share stays revocable.
    perform public.werdy_share_revoke(fam);
end $$;
reset role;

-- Family watcher (a share, not a cohort watcher): read only, now revoked, and never a write.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'fam';
set local role authenticated;
do $$
declare s1 uuid := (select id from ct where name = 's1');
        c1 uuid := (select id from ct where name = 'c1');
begin
    perform public.test_refused(format('select public.werdy_watch_pull(%L, 0, 10)', s1), '42501');
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1, '[]'), '42501');
    perform public.test_refused(format('select public.werdy_cohort_set_student(%L, %L)', s1, c1), '42501');
end $$;
reset role;
-- A family share still reads while it lasts (re-added by the owner for the check).
insert into public.werdy_shares(owner, watcher, created_at)
    select s.id, f.id, 2 from ct s, ct f where s.name = 's1' and f.name = 'fam';
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'fam';
set local role authenticated;
do $$
declare s1 uuid := (select id from ct where name = 's1');
begin
    if jsonb_array_length(public.werdy_watch_pull(s1, 0, 100)->'changes') < 3 then raise exception 'family read failed'; end if;
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1,
        '[{"install":"cohort_fam","operation":1,"change":{"Note":{"day":1,"note":{"text":"a","credit":"none","entered_on":1}}}}]'), '42501');
end $$;
reset role;

-- Leaving: the copies stay and unlock, the cohort mentors lose access.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm1';
set local role authenticated;
do $$
declare s1 uuid := (select id from ct where name = 's1');
        m1 uuid := (select id from ct where name = 'm1');
        m2 uuid := (select id from ct where name = 'm2');
        before_cursor bigint;
        unlocks jsonb;
begin
    before_cursor := (public.werdy_watch_pull(s1, 0, 100)->>'cursor')::bigint;
    perform public.werdy_cohort_set_student(s1, null);
    unlocks := public.werdy_watch_pull(s1, before_cursor, 100)->'changes';
    if jsonb_array_length(unlocks) <> 2 or not exists (
        select 1 from jsonb_array_elements(unlocks) change
        where change #>> '{pending,change,Deed,id,sequence}' = '1'
            and change #>> '{pending,change,Deed,row,cohort_deed,archived_from}' = '20760'
            and change #>> '{pending,change,Deed,row,cohort_deed,added_by}' = m1::text
            and change #>> '{pending,change,Deed,row,cohort_deed,cohort_locked}' = 'false'
    ) or not exists (
        select 1 from jsonb_array_elements(unlocks) change
        where change #>> '{pending,change,Deed,id,sequence}' = '20'
            and change #>> '{pending,change,Deed,row,cohort_deed,added_by}' = m2::text
            and change #>> '{pending,change,Deed,row,cohort_deed,cohort_locked}' = 'false'
    ) then
        raise exception 'leaving should preserve deeds and publish unlocked copies: %', unlocks;
    end if;
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', s1, '[]'), '42501');
end $$;
reset role;
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 's1';
set local role authenticated;
do $$
declare
    receipt jsonb;
    before_cursor bigint;
    unseen_id jsonb := jsonb_build_object('install', 'cohort_m1', 'sequence', 99999);
    header jsonb := '{"install":"phone","operation":10,"change":{"Deed":{"id":{"install":"cohort_m1","sequence":1},"row":{"created_on":20754,"archived_from":null,"past_archives":[],"name":{"text":"Mine now"},"starter_key":null}}}}';
    rule_change jsonb;
begin
    if public.werdy_my_cohort() is not null then raise exception 'student still in a cohort'; end if;
    -- Unlocked now: the student edits the former watcher deed.
    receipt := public.werdy_sync_push(jsonb_build_array(header));
    if receipt->'changes' is distinct from public.werdy_sync_pull((receipt->>'cursor')::bigint - 1)->'changes' then
        raise exception 'owner push receipt does not match the pull stream';
    end if;
    perform public.werdy_sync_push('[{"install":"phone","operation":11,"change":{"Deed":{"id":{"install":"cohort_m1","sequence":20},"row":null}}}]');
    -- The existing owner sync API can also change the unlocked copy's schedule.
    rule_change := jsonb_build_object(
        'install', 'phone',
        'operation', 1040,
        'change', jsonb_build_object('Rule', jsonb_build_object(
            'id', jsonb_build_object('install', 'cohort_m1', 'sequence', 1),
            'from_day', 20755,
            'rule', jsonb_build_object(
                'schedule', 'every_day', 'target', null, 'category', 'prayer', 'slot', 'fajr'
            )
        ))
    );
    receipt := public.werdy_sync_push(jsonb_build_array(rule_change));
    if receipt #>> '{changes,0,pending,change,Rule,from_day}' is distinct from '20755' then
        raise exception 'the owner could not change the schedule of an unlocked copy';
    end if;
    before_cursor := (receipt->>'cursor')::bigint;

    -- An unlocked copy can be edited only after Support has allocated its id.
    perform public.test_refused(format('select public.werdy_sync_push(%L::jsonb)',
        jsonb_build_array(jsonb_set(jsonb_set(header, '{operation}', '1041'),
            '{change,Deed,id}', unseen_id))), '42501');
    perform public.test_refused(format('select public.werdy_sync_push(%L::jsonb)',
        jsonb_build_array(jsonb_set(jsonb_set(rule_change, '{operation}', '1042'),
            '{change,Rule,id}', unseen_id))), '42501');

    -- An unlocked copy keeps its original creation day and rule history.
    perform public.test_refused(format('select public.werdy_sync_push(%L::jsonb)',
        jsonb_build_array(jsonb_set(jsonb_set(header, '{operation}', '1043'),
            '{change,Deed,row,created_on}', '20755'))), '22023');
    perform public.test_refused(format('select public.werdy_sync_push(%L::jsonb)',
        jsonb_build_array(jsonb_set(jsonb_set(rule_change, '{operation}', '1044'),
            '{change,Rule,from_day}', '20753'))), '22023');
    if public.werdy_sync_pull(before_cursor)->'changes' is distinct from '[]'::jsonb then
        raise exception 'a refused owner change reached the sync stream';
    end if;
end $$;
reset role;
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm2';
set local role authenticated;
do $$
begin
    -- m2 has no share with s1, so after leaving m2 can not read.
    perform public.test_refused(format('select public.werdy_watch_pull(%L, 0, 10)', (select id from ct where name = 's1')), '42501');
end $$;
reset role;

-- An allocated id belongs to the stream that received its original header.
do $$
declare
    student uuid := (select id from ct where name = 's1');
    mentor uuid := (select id from ct where name = 'm2');
    allocated jsonb := jsonb_build_object('install', 'cohort_m1', 'sequence', 1);
    unallocated jsonb := jsonb_build_object('install', 'cohort_m1', 'sequence', 99999);
begin
    if werdy_private.cohort_deed_creation(student, allocated) is distinct from 20754 then
        raise exception 'an unlocked copy lost its original creation day';
    end if;
    if werdy_private.cohort_deed_creation(mentor, allocated) is not null
        or werdy_private.cohort_deed_creation(student, unallocated) is not null then
        raise exception 'provenance exists without an original header in this stream';
    end if;
end $$;

-- Archiving keeps the note and its credit and removes it from the active day.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm1';
set local role authenticated;
do $$
declare
    student uuid := (select id from ct where name = 's2');
    note jsonb := '{"install":"cohort_archive","operation":1,"change":{"Note":{"day":20755,"note":{"text":"Keep this","credit":"half","entered_on":20755}}}}';
    archival jsonb;
    page jsonb;
begin
    perform public.werdy_watcher_push(student, jsonb_build_array(note));
    archival := jsonb_set(note, '{operation}', '2');
    perform public.test_refused(format('select public.werdy_watcher_archive_note(%L,%L)', student,
        jsonb_set(archival,'{change,Note,note,text}','"Earlier"')), 'PT409');
    perform public.werdy_watcher_archive_note(student, archival);
    perform public.werdy_watcher_archive_note(student, archival);
    page := public.werdy_watch_pull(student, 0, 100);
    if (page->'changes'->-1 #> '{pending,change,Note,note}') is distinct from 'null'::jsonb then
        raise exception 'archived note still active';
    end if;
end $$;
reset role;
do $$
begin
    if (select count(*) from werdy_private.archived_cohort_notes where
        original_note = '{"text":"Keep this","credit":"half","entered_on":20755}') <> 1 then
        raise exception 'archive did not preserve the original note exactly once';
    end if;
end $$;

-- Support saves one student's deed note, then archives the exact saved version.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 's2';
set local role authenticated;
select public.werdy_sync_push('[
    {"install":"student_note_deed","operation":1,"change":{"Deed":{"id":{"install":"student_note_deed","sequence":1},"row":{"created_on":20754,"archived_from":null,"past_archives":[],"name":{"text":"Read a page"},"starter_key":null}}}},
    {"install":"student_note_deed","operation":2,"change":{"Rule":{"id":{"install":"student_note_deed","sequence":1},"from_day":20754,"rule":{"schedule":"every_day","target":null,"category":"quran","slot":"morning"}}}},
    {"install":"student_note_deed","operation":3,"change":{"Mark":{"id":{"install":"student_note_deed","sequence":1},"day":20755,"entry":{"mark":{"partial":{"numerator":1,"denominator":2}},"entered_on":20755}}}}
]');
reset role;
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm1';
set local role authenticated;
do $$
declare
    student uuid := (select id from ct where name = 's2');
    other_student uuid := (select id from ct where name = 's3');
    cohort uuid := (select id from ct where name = 'c1');
    note jsonb := '{"install":"cohort_deed_note","operation":1,"change":{"DeedNote":{"id":51,"note":{"day":20755,"text":"Keep this deed note","credit":"half","deeds":[{"install":"student_note_deed","sequence":1}],"entered_on":20755}}}}';
    edited jsonb;
    archival jsonb;
    cursor bigint;
    note_cursor bigint;
    edited_cursor bigint;
    latest_cursor bigint;
    changes jsonb;
begin
    cursor := (public.werdy_watch_pull(student, 0, 100)->>'cursor')::bigint;
    perform public.werdy_watcher_save_deed_note(student, note, cursor, false);
    perform public.werdy_watcher_save_deed_note(student, note, cursor, false);
    changes := public.werdy_watch_pull(student, cursor, 100)->'changes';
    if jsonb_array_length(changes) <> 1 or changes->0->'pending' is distinct from note then
        raise exception 'watcher deed note was not stored exactly once';
    end if;
    note_cursor := (changes->0 #>> '{stamp,sequence}')::bigint;

    perform public.test_refused(format('select public.werdy_watcher_save_deed_note(%L, %L, %L, false)', other_student,
        note, public.werdy_watch_pull(other_student, 0, 100)->>'cursor'), '42501');
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', student,
        jsonb_build_array(note)), '42501');
    perform public.test_refused(format('select public.werdy_cohort_push(%L, %L::jsonb)', cohort,
        jsonb_build_array(note)), '22023');
    perform public.test_refused(format('select public.werdy_watcher_push(%L, %L::jsonb)', student,
        '[{"install":"cohort_deed_note","operation":2,"change":{"Mark":{"id":{"install":"student_note_deed","sequence":1},"day":20755,"entry":null}}}]'), '42501');
    edited := jsonb_set(note, '{operation}', '2');
    perform public.test_refused(format('select public.werdy_watcher_save_deed_note(%L, %L, %L, true)', student,
        jsonb_set(edited, '{change,DeedNote,note}', 'null'), note_cursor), '42501');
    perform public.test_refused(format('select public.werdy_watcher_save_deed_note(%L, %L, %L, false)', student,
        edited, note_cursor), 'PT409');
    perform public.test_refused(format('select public.werdy_watcher_save_deed_note(%L, %L, %L, true)', student,
        jsonb_set(edited, '{change,DeedNote,note,day}', '20756'), note_cursor), '22023');
    edited := jsonb_set(edited, '{change,DeedNote,note,text}', '"Updated deed note"');
    perform public.werdy_watcher_save_deed_note(student, edited, note_cursor, true);
    perform public.test_refused(format('select public.werdy_watcher_save_deed_note(%L, %L, %L, true)', student,
        jsonb_set(note, '{operation}', '10'), note_cursor), 'PT409');
    edited_cursor := (public.werdy_watch_pull(student, note_cursor, 100)->>'cursor')::bigint;

    perform set_config('request.jwt.claims', jsonb_build_object('sub', student, 'role', 'authenticated')::text, true);
    perform public.werdy_sync_push('[{"install":"student_note_deed","operation":4,"change":{"Mark":{"id":{"install":"student_note_deed","sequence":1},"day":20755,"entry":{"mark":"missed","entered_on":20755}}}}]');
    perform set_config('request.jwt.claims', jsonb_build_object('sub', (select id from ct where name = 'm1'), 'role', 'authenticated')::text, true);
    perform public.test_refused(format('select public.werdy_watcher_save_deed_note(%L, %L, %L, false)', student,
        jsonb_set(jsonb_set(note, '{operation}', '11'), '{change,DeedNote,id}', '52'), edited_cursor), 'PT409');
    changes := public.werdy_watch_pull(student, note_cursor, 100)->'changes';
    if jsonb_array_length(changes) <> 2
        or changes->0 #> '{pending,change,DeedNote}' is distinct from edited #> '{change,DeedNote}'
        or changes->1 #>> '{pending,change,Mark,entry,mark}' is distinct from 'missed' then
        raise exception 'changing a mark changed the saved deed note coverage';
    end if;

    archival := jsonb_set(edited, '{operation}', '3');
    perform public.test_refused(format('select public.werdy_watcher_archive_deed_note(%L,%L)', student,
        jsonb_set(note, '{operation}', '3')), 'PT409');
    perform public.werdy_watcher_archive_deed_note(student, archival);
    perform public.werdy_watcher_archive_deed_note(student, archival);
    perform public.werdy_watcher_save_deed_note(student, edited, note_cursor, true);
    latest_cursor := (public.werdy_watch_pull(student, edited_cursor, 100)->>'cursor')::bigint;
    perform public.test_refused(format('select public.werdy_watcher_save_deed_note(%L, %L, %L, true)', student,
        jsonb_set(edited, '{operation}', '4'), latest_cursor), 'PT409');
    changes := public.werdy_watch_pull(student, cursor, 100)->'changes';
    if jsonb_array_length(changes) <> 4
        or changes->3 #> '{pending,change,DeedNote,note}' is distinct from 'null'::jsonb then
        raise exception 'watcher archive must clear the active note exactly once';
    end if;
end $$;
reset role;
do $$
begin
    if (select count(*) from werdy_private.archived_cohort_notes
        where install = 'cohort_deed_note' and original_note #>> '{note,text}' = 'Updated deed note') <> 1 then
        raise exception 'archive did not preserve the edited deed note exactly once';
    end if;
end $$;

-- Rejoining restores a formerly unlocked cohort deed that the student deleted.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm1';
set local role authenticated;
do $$
declare s1 uuid := (select id from ct where name = 's1');
        c1 uuid := (select id from ct where name = 'c1');
        m2 uuid := (select id from ct where name = 'm2');
        before_cursor bigint;
        restored jsonb;
begin
    before_cursor := (public.werdy_watch_pull(s1, 0, 100)->>'cursor')::bigint;
    perform public.werdy_cohort_set_student(s1, c1);
    select change #> '{pending,change,Deed,row,cohort_deed}' into restored
        from jsonb_array_elements(public.werdy_watch_pull(s1, before_cursor, 100)->'changes') change
        where change #>> '{pending,change,Deed,id,sequence}' = '20';
    if restored #>> '{name,text}' is distinct from 'Fajr with the group'
        or restored->>'added_by' is distinct from m2::text
        or restored->>'cohort_locked' is distinct from 'true' then
        raise exception 'rejoining did not restore the cohort deed and lock: %', restored;
    end if;
end $$;
reset role;
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 's1';
set local role authenticated;
select public.test_refused($q$select public.werdy_sync_push('[{"install":"phone","operation":12,"change":{"Deed":{"id":{"install":"cohort_m1","sequence":20},"row":null}}}]')$q$, '42501');
reset role;

-- A watcher of both cohorts still needs the student's consent to move them.
select werdy_private.cohort_appoint('Cohort 2', 'm2@cohort.test');
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm2';
set local role authenticated;
select public.test_refused(format('select public.werdy_cohort_set_student(%L, %L)',
    (select id from ct where name = 's1'), (select id from ct where name = 'c2')), '42501');
reset role;

-- A delayed retry of a deed from the old cohort cannot lock it again.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm1';
set local role authenticated;
do $$
declare student uuid := (select id from ct where name = 's1');
        target uuid := (select id from ct where name = 'c2');
        mentor uuid := (select id from ct where name = 'm1');
        before_cursor bigint;
        new_id jsonb := jsonb_build_object('install', 'cohort_m1', 'sequence', 99999);
        assigned jsonb;
        original jsonb := '{"install":"cohort_m1","operation":1,"change":{"Deed":{"id":{"install":"cohort_m1","sequence":1},"row":{"created_on":20754,"archived_from":null,"past_archives":[],"name":{"text":"Read a page"},"starter_key":null}}}}';
begin
    perform public.werdy_cohort_set_student(student, target);
    before_cursor := (public.werdy_watch_pull(student, 0, 100)->>'cursor')::bigint;
    perform public.werdy_watcher_push(student, jsonb_build_array(original));
    if public.werdy_watch_pull(student, before_cursor, 100)->'changes' is distinct from '[]'::jsonb then
        raise exception 'watcher retry added a new stream entry';
    end if;

    -- Support can assign the previously unallocated id with its initial rule.
    perform public.werdy_watcher_push(student, jsonb_build_array(
        jsonb_set(jsonb_set(original, '{operation}', '1200'), '{change,Deed,id}', new_id),
        jsonb_build_object('install', 'cohort_m1', 'operation', 1201, 'change',
            jsonb_build_object('Rule', jsonb_build_object(
                'id', new_id, 'from_day', 20754, 'rule',
                jsonb_build_object('schedule', 'every_day', 'target', null,
                    'category', 'quran', 'slot', 'morning')
            ))
        )
    ));
    assigned := public.werdy_watch_pull(student, before_cursor, 100)->'changes';
    if jsonb_array_length(assigned) is distinct from 2
        or assigned #> '{0,pending,change,Deed,id}' is distinct from new_id
        or assigned #>> '{0,pending,change,Deed,row,cohort_deed,added_by}' is distinct from mentor::text
        or assigned #>> '{0,pending,change,Deed,row,cohort_deed,cohort_locked}' is distinct from 'true'
        or assigned #> '{1,pending,change,Rule,id}' is distinct from new_id
        or assigned #>> '{1,pending,change,Rule,from_day}' is distinct from '20754' then
        raise exception 'a later mentor assignment did not create a locked deed with its first rule';
    end if;
end $$;
reset role;
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 's1';
set local role authenticated;
select public.werdy_sync_push('[{"install":"phone","operation":1100,"change":{"Deed":{"id":{"install":"cohort_m1","sequence":1},"row":{"created_on":20754,"archived_from":null,"past_archives":[],"name":{"text":"Still mine"},"starter_key":null}}}}]');
reset role;

-- A cohort only mentor can read the student's mark until dismissal.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'm2';
set local role authenticated;
do $$
declare student uuid := (select id from ct where name = 's1');
begin
    if not exists (select 1 from jsonb_array_elements(public.werdy_watch_pull(student, 0, 100)->'changes') item
        where item #>> '{pending,change,Mark,id,install}' = 'cohort_m1'
            and item #>> '{pending,change,Mark,id,sequence}' = '1'
            and item #>> '{pending,change,Mark,day}' = '20754'
            and item #>> '{pending,change,Mark,entry,mark}' = 'done') then
        raise exception 'cohort mentor can not read the student mark';
    end if;
end $$;
reset role;
select werdy_private.cohort_dismiss('Cohort 2', 'm2@cohort.test');
set local role authenticated;
select public.test_refused(format('select public.werdy_watch_pull(%L, 0, 100)',
    (select id from ct where name = 's1')), '42501');
reset role;

-- Deleting a mentor's account cleans up. Clean install of no leaks: tables are closed.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from ct where name = 'x';
set local role authenticated;
do $$
begin
    perform public.test_refused('select * from public.werdy_cohorts', '42501');
    perform public.test_refused('select * from public.werdy_cohort_watchers', '42501');
    perform public.test_refused('select * from public.werdy_cohort_students', '42501');
    perform public.test_refused('select werdy_private.cohort_create(''Sneaky'')', '42501');
    perform public.test_refused(format('select public.werdy_watch_pull(%L, 0, 10)', (select id from ct where name = 's2')), '42501');
    if public.werdy_my_cohort() is not null then raise exception 'stranger has a cohort'; end if;
end $$;
reset role;
delete from auth.users where id = (select id from ct where name = 'm2');
do $$
begin
    if exists (select 1 from public.werdy_cohort_watchers w join ct on ct.id = w.watcher where ct.name = 'm2') then
        raise exception 'deleted mentor still a watcher';
    end if;
    if werdy_private.cohort_deed_creation(
        (select id from ct where name = 's1'),
        jsonb_build_object('install', 'cohort_m1', 'sequence', 20)
    ) is distinct from 20754 then
        raise exception 'an existing cohort deed lost provenance after its creator left';
    end if;
end $$;
rollback;

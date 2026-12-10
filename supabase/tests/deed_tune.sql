-- Run as database owner after all migrations. Fixtures and helpers roll back.
begin;

create temporary table tune_users(name text primary key, id uuid not null);
grant select on tune_users to authenticated;
insert into tune_users select name, pg_catalog.gen_random_uuid()
    from unnest(array['student','cohort_student','mentor','co_mentor','other_mentor','family','outsider']) as name;
insert into auth.users(id, email)
    select id, name || '@tune.test' from tune_users;

create function public.test_tune_refused(stmt text, expected text)
returns void language plpgsql as $$
begin
    execute stmt;
    raise exception 'accepted statement that should fail: %', stmt;
exception when others then
    if sqlstate <> expected then
        raise exception 'got %, expected % for %: %', sqlstate, expected, stmt, sqlerrm;
    end if;
end $$;
grant execute on function public.test_tune_refused(text, text) to authenticated;

insert into public.werdy_cohorts(name) values ('Tune test'), ('Other tune test');
insert into public.werdy_cohort_watchers(cohort_id, watcher)
    select c.id, u.id from public.werdy_cohorts c cross join tune_users u
    where (c.name = 'Tune test' and u.name in ('mentor','co_mentor'))
        or (c.name = 'Other tune test' and u.name = 'other_mentor');
insert into public.werdy_cohort_students(owner, cohort_id)
    select u.id, c.id from tune_users u cross join public.werdy_cohorts c
    where u.name in ('student', 'cohort_student') and c.name = 'Tune test';
insert into public.werdy_shares(owner, watcher, created_at)
    select s.id, f.id, 1 from tune_users s cross join tune_users f
    where s.name = 'student' and f.name = 'family';

select set_config('request.jwt.claim.sub', id::text, true) from tune_users where name = 'student';
set local role authenticated;
select public.werdy_sync_push('[
    {"install":"student_test","operation":1,"change":{"Deed":{
        "id":{"install":"student_test","sequence":1},
        "row":{"name":{"text":"Read"},"starter_key":null,"created_on":20000,"archived_from":null,"past_archives":[]}
    }}},
    {"install":"student_test","operation":2,"change":{"Rule":{
        "id":{"install":"student_test","sequence":1},"from_day":20000,
        "rule":{"schedule":"every_day","target":null,"category":"prayer","slot":"fajr"}
    }}}
]');
reset role;

do $$
declare
    student uuid := (select id from tune_users where name = 'student');
    cohort uuid := (select id from public.werdy_cohorts where name = 'Tune test');
    mentor uuid := (select id from tune_users where name = 'mentor');
    co_mentor uuid := (select id from tune_users where name = 'co_mentor');
    deed_id jsonb := '{"install":"student_test","sequence":1}';
    first_op jsonb := jsonb_build_object('install', 'cohort_first', 'operation', 1,
        'change', jsonb_build_object('Tune', jsonb_build_object(
            'id', deed_id, 'from_day', 20001, 'weight', '{"set":3}'::jsonb, 'catch_up', '{"set":false}'::jsonb)));
    second_op jsonb := jsonb_build_object('install', 'cohort_second', 'operation', 1,
        'change', jsonb_build_object('Tune', jsonb_build_object(
            'id', deed_id, 'from_day', 20001, 'weight', '"release"'::jsonb)));
    third_op jsonb := jsonb_build_object('install', 'cohort_second', 'operation', 2,
        'change', jsonb_build_object('Tune', jsonb_build_object(
            'id', deed_id, 'from_day', 20002, 'catch_up', '"release"'::jsonb)));
    owner_rule jsonb := jsonb_build_object('install', 'student_test', 'operation', 3,
        'change', jsonb_build_object('Rule', jsonb_build_object('id', deed_id, 'from_day', 20001,
            'rule', '{"schedule":"every_day","target":null,"category":"prayer","slot":"fajr","weight":5}'::jsonb)));
    mark_op jsonb := jsonb_build_object('install', 'cohort_second', 'operation', 3,
        'change', jsonb_build_object('Mark', jsonb_build_object(
            'id', deed_id, 'day', 20001, 'entry', 'null'::jsonb)));
    note_op jsonb := '{"install":"cohort_second","operation":3,"change":{"Note":{
        "day":20001,"note":{"text":"Read today","credit":"none","entered_on":20001}
    }}}';
    checkpoint jsonb;
    body jsonb;
    bad_op jsonb;
    caller record;
begin
    assert werdy_private.sync_valid(first_op, 'pending');
    assert werdy_private.sync_valid(first_op->'change', 'change');
    bad_op := jsonb_set(first_op, '{change,Tune,weight}', '{"set":6}');
    assert not werdy_private.sync_valid(bad_op, 'pending');
    assert not werdy_private.sync_valid(bad_op->'change', 'change');

    perform set_config('request.jwt.claim.sub', mentor::text, true);
    set local role authenticated;
    perform public.werdy_watcher_push(student, jsonb_build_array(first_op));
    perform public.werdy_watcher_push(student, jsonb_build_array(first_op));
    perform public.test_tune_refused(format('select public.werdy_cohort_push(%L,%L)',
        cohort, jsonb_build_array(first_op)), '42501');
    perform public.test_tune_refused(format('select public.werdy_watcher_push(%L,%L)',
        student, jsonb_build_array(jsonb_set(first_op, '{install}', '"student_test"'))), '22023');
    perform public.test_tune_refused(format('select public.werdy_watcher_push(%L,%L)',
        student, jsonb_build_array(jsonb_set(first_op, '{change,Tune,id,sequence}', '99'))), '42501');
    perform public.test_tune_refused(format('select public.werdy_watcher_push(%L,%L)',
        student, jsonb_build_array(first_op || jsonb_build_object('added_by', co_mentor))), '22023');
    for body in select jsonb_array_elements('[
        {}, {"weight":null}, {"weight":"3"}, {"weight":3}, {"weight":{"set":null}},
        {"weight":{"set":0}}, {"weight":{"set":6}}, {"weight":{"set":1.5}}, {"weight":{"set":2.0}},
        {"weight":{"set":"2"}}, {"weight":{"set":true}}, {"weight":{"set":2,"extra":true}},
        {"weight":{"release":true}}, {"catch_up":false}, {"catch_up":null},
        {"catch_up":{"set":0}}, {"catch_up":{"set":"false"}}, {"catch_up":{"set":null}},
        {"catch_up":"Release"}, {"weight":{"set":1},"added_by":"forged"},
        {"catch_up":{"set":true},"from_day":2147483648},
        {"weight":{"set":5},"from_day":"20001"}, {"weight":{"set":5},"id":null}
    ]') loop
        bad_op := jsonb_set(third_op, '{change,Tune}',
            jsonb_build_object('id', deed_id, 'from_day', 20001) || body);
        perform public.test_tune_refused(format('select public.werdy_watcher_push(%L,%L)',
            student, jsonb_build_array(bad_op)), '22023');
    end loop;
    reset role;

    for caller in select * from tune_users where name in ('student','other_mentor','family','outsider') loop
        perform set_config('request.jwt.claim.sub', caller.id::text, true);
        set local role authenticated;
        if caller.name = 'family' then
            assert public.werdy_watch_pull(student, 2, 10)->>'cursor' = '3';
        end if;
        perform public.test_tune_refused(format('select public.werdy_watcher_push(%L,%L)',
            student, jsonb_build_array(second_op)), '42501');
        reset role;
    end loop;

    perform set_config('request.jwt.claim.sub', student::text, true);
    set local role authenticated;
    perform public.test_tune_refused(format('select public.werdy_sync_push(%L)',
        jsonb_build_array(owner_rule, jsonb_set(second_op, '{install}', '"student_test"'))), '42501');
    assert public.werdy_sync_pull(0)->>'cursor' = '3', 'mixed owner batch partially applied';
    assert public.werdy_sync_push(jsonb_build_array(owner_rule))->>'cursor' = '4', 'owner rule refused';
    reset role;

    perform set_config('request.jwt.claim.sub', co_mentor::text, true);
    set local role authenticated;
    perform public.test_tune_refused(format('select public.werdy_watcher_push(%L,%L)',
        student, jsonb_build_array(second_op, mark_op)), '42501');
    perform public.test_tune_refused(format('select public.werdy_watcher_push(%L,%L)',
        student, jsonb_build_array(note_op, second_op)), '42501');
    assert public.werdy_watch_pull(student, 4, 10)->'changes' = '[]'::jsonb, 'mixed watch batch partially applied';
    perform public.werdy_watcher_push(student, jsonb_build_array(second_op, third_op));
    checkpoint := public.werdy_watch_pull(student, 0, 10) - 'has_more';
    assert checkpoint->>'cursor' = '6';
    assert checkpoint #> '{changes,2,pending}' = first_op;
    assert checkpoint #> '{changes,4,pending}' = second_op;
    assert checkpoint #> '{changes,5,pending}' = third_op;
    assert checkpoint #>> '{changes,2,added_by}' = mentor::text;
    assert checkpoint #>> '{changes,4,added_by}' = co_mentor::text;
    assert checkpoint #>> '{changes,5,added_by}' = co_mentor::text;
    assert not ((checkpoint #> '{changes,3}') ? 'added_by');
    assert checkpoint #>> '{changes,2,stamp,sequence}' = '3';
    assert checkpoint #>> '{changes,4,stamp,sequence}' = '5';
    assert checkpoint #>> '{changes,5,stamp,sequence}' = '6';
    assert (checkpoint #>> '{changes,2,stamp,received_at}')::bigint > 0;
    assert (checkpoint #>> '{changes,4,stamp,received_at}')::bigint >=
        (checkpoint #>> '{changes,2,stamp,received_at}')::bigint;
    reset role;

    perform werdy_private.cohort_dismiss('Tune test', 'mentor@tune.test');
    perform set_config('request.jwt.claim.sub', mentor::text, true);
    set local role authenticated;
    perform public.test_tune_refused(format('select public.werdy_watcher_push(%L,%L)',
        student, jsonb_build_array(jsonb_set(first_op, '{operation}', '2'))), '42501');
    reset role;

    -- The owner still sees the accepted author and time after leaving Support.
    perform set_config('request.jwt.claim.sub', student::text, true);
    set local role authenticated;
    perform public.werdy_cohort_leave(cohort);
    assert public.werdy_sync_pull(0) = checkpoint;
    reset role;

    set local role service_role;
    assert public.werdy_flag_scan_page(student, 0, 6) = checkpoint;
    reset role;
end $$;

do $$
declare
    student uuid := (select id from tune_users where name = 'cohort_student');
    mentor uuid := (select id from tune_users where name = 'co_mentor');
    tune jsonb := '{"install":"cohort_support","operation":3,"change":{"Tune":{
        "id":{"install":"cohort_support","sequence":1},"from_day":20001,
        "weight":{"set":5},"catch_up":{"set":true}
    }}}';
    accepted jsonb;
begin
    perform set_config('request.jwt.claim.sub', mentor::text, true);
    set local role authenticated;
    perform public.werdy_watcher_push(student, '[
        {"install":"cohort_support","operation":1,"change":{"Deed":{
            "id":{"install":"cohort_support","sequence":1},
            "row":{"name":{"text":"Read"},"starter_key":null,"created_on":20000,"archived_from":null,"past_archives":[]}
        }}},
        {"install":"cohort_support","operation":2,"change":{"Rule":{
            "id":{"install":"cohort_support","sequence":1},"from_day":20000,
            "rule":{"schedule":"every_day","target":null,"category":"prayer","slot":"fajr"}
        }}}
    ]'::jsonb || jsonb_build_array(tune));
    accepted := public.werdy_watch_pull(student, 2, 10)->'changes'->0;
    assert accepted->'pending' = tune;
    assert accepted->>'added_by' = mentor::text;
    reset role;
end $$;

rollback;

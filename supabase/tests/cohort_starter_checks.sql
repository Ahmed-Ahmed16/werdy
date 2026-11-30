begin;
set local request.jwt.claim.sub = '';

create temporary table cohort_starter_fixture (unused integer);

create function pg_temp.starter_batch(sender text, number integer, starter text, day integer)
returns jsonb language sql as $$
    select jsonb_build_array(
        jsonb_build_object('install', sender, 'operation', number, 'change', jsonb_build_object(
            'Deed', jsonb_build_object('id', jsonb_build_object('install', sender, 'sequence', number),
                'row', jsonb_build_object('created_on', day, 'archived_from', null, 'past_archives', '[]'::jsonb,
                    'name', '{"text":"Quran reading"}'::jsonb, 'starter_key', starter)))),
        jsonb_build_object('install', sender, 'operation', number + 1, 'change', jsonb_build_object(
            'Rule', jsonb_build_object('id', jsonb_build_object('install', sender, 'sequence', number),
                'from_day', day, 'rule', '{"schedule":"every_day","target":null,"category":"quran","slot":"morning"}'::jsonb))))
$$;

do $$
declare
    mentor uuid := gen_random_uuid();
    other_mentor uuid := gen_random_uuid();
    current_owner uuid := gen_random_uuid();
    missing_owner uuid := gen_random_uuid();
    late_owner uuid := gen_random_uuid();
    offline_owner uuid := gen_random_uuid();
    leaving_owner uuid := gen_random_uuid();
    archived_owner uuid := gen_random_uuid();
    two_copy_owner uuid := gen_random_uuid();
    replay_current uuid := gen_random_uuid();
    replay_late uuid := gen_random_uuid();
    cohort uuid;
    former_cohort uuid;
    replay_cohort uuid;
    student uuid;
    personal jsonb := pg_temp.starter_batch('phone', 1, 'quran_reading', 20753);
    template jsonb := pg_temp.starter_batch('cohort_mentor', 1, 'quran_reading', 20754);
    stale_pick jsonb := pg_temp.starter_batch('cohort_other', 1, 'quran_reading', 20754);
    mark jsonb := '{"install":"phone","operation":3,"change":{"Mark":{"id":{"install":"phone","sequence":1},"day":20754,"entry":{"mark":"done","entered_on":20754}}}}';
    template_edit jsonb := jsonb_set(jsonb_set(template->1, '{operation}', '3'), '{change,Rule,from_day}', '20755');
    offline_batch jsonb := pg_temp.starter_batch('phone', 1, 'quran_reading', 20755)
        || jsonb_build_array(jsonb_set(jsonb_set(mark, '{change,Mark,day}', '20755'), '{change,Mark,entry,entered_on}', '20755'));
    personal_archive jsonb := jsonb_set(jsonb_set(offline_batch->0, '{operation}', '4'),
        '{change,Deed,row,archived_from}', '20756');
    template_rename jsonb := jsonb_set(jsonb_set(template->0, '{operation}', '4'),
        '{change,Deed,row,name,text}', '"Read a page"');
    owner_support_header jsonb := jsonb_set(template->0, '{install}', '"phone"');
    support_archive jsonb := jsonb_set(jsonb_set(owner_support_header, '{operation}', '4'),
        '{change,Deed,row,archived_from}', '20755');
    support_restore jsonb := jsonb_set(owner_support_header, '{operation}', '5');
    student_rename jsonb := jsonb_set(jsonb_set(template->0, '{operation}', '5'),
        '{change,Deed,row}', (template #> '{0,change,Deed,row}') ||
            '{"archived_from":20755,"name":{"text":"One page daily"}}'::jsonb);
    earlier_pick jsonb := pg_temp.starter_batch('cohort_earlier', 1, 'quran_reading', 20753);
    replay_second jsonb := pg_temp.starter_batch('cohort_other', 1, 'quran_reading', 20755);
    first_copy_archive jsonb := jsonb_set(jsonb_set(template->0, '{operation}', '6'),
        '{change,Deed,row,archived_from}', '20755');
    second_copy_archive jsonb := jsonb_set(jsonb_set(earlier_pick->0, '{operation}', '3'),
        '{change,Deed,row,archived_from}', '20756');
    cursor_before_edit bigint;
    acknowledgement jsonb;
begin
    insert into auth.users(id, email) values
        (mentor, 'mentor@starter.test'), (other_mentor, 'second@starter.test'),
        (current_owner, 'current@starter.test'), (missing_owner, 'missing@starter.test'),
        (late_owner, 'late@starter.test'), (offline_owner, 'offline@starter.test'),
        (leaving_owner, 'leaving@starter.test'), (archived_owner, 'archived@starter.test'),
        (two_copy_owner, 'two-copy@starter.test'),
        (replay_current, 'replay-current@starter.test'), (replay_late, 'replay-late@starter.test');
    cohort := werdy_private.cohort_create('Starter test');
    perform werdy_private.cohort_appoint('Starter test', 'mentor@starter.test');
    perform werdy_private.cohort_appoint('Starter test', 'second@starter.test');
    former_cohort := werdy_private.cohort_create('Earlier starter test');
    perform werdy_private.cohort_appoint('Earlier starter test', 'mentor@starter.test');
    replay_cohort := werdy_private.cohort_create('Replay starter test');
    perform werdy_private.cohort_appoint('Replay starter test', 'mentor@starter.test');
    foreach student in array array[current_owner, missing_owner, late_owner, offline_owner, leaving_owner,
        archived_owner, two_copy_owner, replay_current, replay_late] loop
        insert into public.werdy_shares(owner, watcher, created_at, cohort_consent)
            values (student, mentor, 1, true);
    end loop;
    foreach student in array array[current_owner, late_owner] loop
        perform set_config('request.jwt.claims', jsonb_build_object('sub', student, 'role', 'authenticated')::text, true);
        perform public.werdy_sync_push(personal || jsonb_build_array(mark));
    end loop;
    perform set_config('request.jwt.claims', jsonb_build_object('sub', archived_owner, 'role', 'authenticated')::text, true);
    perform public.werdy_sync_push(offline_batch || jsonb_build_array(personal_archive));
    perform set_config('request.jwt.claims', jsonb_build_object('sub', mentor, 'role', 'authenticated')::text, true);
    perform public.werdy_cohort_set_student(current_owner, cohort);
    perform public.werdy_cohort_set_student(missing_owner, cohort);
    perform public.werdy_cohort_set_student(offline_owner, cohort);
    perform public.werdy_cohort_set_student(leaving_owner, cohort);
    perform public.werdy_cohort_push(cohort, template);
    perform public.werdy_cohort_push(cohort, template);
    perform public.werdy_cohort_set_student(archived_owner, cohort);
    acknowledgement := public.werdy_watch_pull(archived_owner, 0, 50);
    if acknowledgement #> '{changes,5,pending,change,Deed,row,cohort_deed,past_archives}'
            is distinct from '[[20755,20756]]'::jsonb
        or acknowledgement #> '{changes,5,pending,change,Deed,row,cohort_deed,archived_from}' is distinct from 'null'::jsonb
    then
        raise exception 'an archived personal deed blocked the later days of an existing template at enrollment';
    end if;
    perform set_config('request.jwt.claims', jsonb_build_object('sub', offline_owner, 'role', 'authenticated')::text, true);
    acknowledgement := public.werdy_sync_push(offline_batch);
    if jsonb_array_length(acknowledgement->'changes') <> 3
        or public.werdy_sync_push(offline_batch) is distinct from acknowledgement then
        raise exception 'the offline personal batch did not keep its receipts on retry';
    end if;
    perform set_config('request.jwt.claims', jsonb_build_object('sub', mentor, 'role', 'authenticated')::text, true);
    perform public.werdy_cohort_set_student(leaving_owner, null);
    perform set_config('request.jwt.claims', jsonb_build_object('sub', leaving_owner, 'role', 'authenticated')::text, true);
    perform public.werdy_sync_push(offline_batch || jsonb_build_array(personal_archive));
    acknowledgement := public.werdy_sync_pull(0);
    if acknowledgement #> '{changes,7,pending,change,Deed,row,cohort_deed,past_archives}'
            is distinct from '[[20755,20756]]'::jsonb
        or acknowledgement #>> '{changes,7,pending,change,Deed,row,cohort_deed,cohort_locked}' is distinct from 'false'
    then
        raise exception 'owner sync after leaving did not preserve the unlocked copy outside the overlap';
    end if;
    perform public.werdy_sync_push('[{"install":"phone","operation":5,"change":{"Deed":{"id":{"install":"cohort_mentor","sequence":1},"row":null}}}]');
    perform set_config('request.jwt.claims', jsonb_build_object('sub', mentor, 'role', 'authenticated')::text, true);
    perform public.werdy_cohort_set_student(leaving_owner, cohort);
    acknowledgement := public.werdy_watch_pull(leaving_owner, 0, 50);
    if acknowledgement #> '{changes,-1,pending,change,Deed,row,cohort_deed,past_archives}'
            is distinct from '[[20755,20756]]'::jsonb
        or acknowledgement #>> '{changes,-1,pending,change,Deed,row,cohort_deed,cohort_locked}' is distinct from 'true'
    then
        raise exception 'rejoin restored a deleted copy without excluding the overlapping days';
    end if;
    perform public.werdy_cohort_set_student(late_owner, cohort);
    perform public.werdy_cohort_set_student(late_owner, null);
    perform public.werdy_cohort_set_student(late_owner, cohort);
    perform public.werdy_cohort_push(cohort, jsonb_build_array(template_edit));

    perform set_config('request.jwt.claims', jsonb_build_object('sub', other_mentor, 'role', 'authenticated')::text, true);
    -- The second mentor picked the same starter using a snapshot before the first commit.
    begin
        perform public.werdy_watcher_push(missing_owner, stale_pick);
        raise exception 'a stale single student pick duplicated a starter';
    exception when sqlstate 'PT409' then
        null;
    end;
    foreach student in array array[current_owner, late_owner] loop
        if (select count(*) from public.werdy_sync_changes c where c.owner = student) <> 3
            or not exists (select 1 from public.werdy_sync_changes c where c.owner = student and c.pending = mark)
            or exists (select 1 from werdy_private.cohort_locks l where l.owner = student) then
            raise exception 'a skipped copy changed the personal deed or its marks';
        end if;
    end loop;
    if (select count(*) from public.werdy_sync_changes c where c.owner = missing_owner) <> 3
        or not exists (select 1 from public.werdy_sync_changes c where c.owner = missing_owner and c.pending = template_edit)
        or (select count(*) from werdy_private.cohort_locks l where l.owner = missing_owner) <> 1 then
        raise exception 'student without a starter must receive one complete, editable template';
    end if;
    acknowledgement := public.werdy_watch_pull(offline_owner, 0, 50);
    if jsonb_array_length(acknowledgement->'changes') <> 7
        or acknowledgement #> '{changes,4,pending}' is distinct from offline_batch->2
        or acknowledgement #>> '{changes,5,pending,change,Deed,row,cohort_deed,archived_from}' is distinct from '20755'
        or acknowledgement #>> '{changes,5,pending,change,Deed,row,cohort_deed,created_on}' is distinct from '20754'
    then
        raise exception 'offline starter did not preserve personal marks and stop Support scoring on the overlap';
    end if;
    cursor_before_edit := (acknowledgement->>'cursor')::bigint;
    perform set_config('request.jwt.claims', jsonb_build_object('sub', offline_owner, 'role', 'authenticated')::text, true);
    perform public.werdy_sync_push(jsonb_build_array(personal_archive));
    acknowledgement := public.werdy_sync_pull(0);
    if acknowledgement #> '{changes,-1,pending,change,Deed,row,cohort_deed,past_archives}'
            is distinct from '[[20755,20756]]'::jsonb
        or acknowledgement #> '{changes,-1,pending,change,Deed,row,cohort_deed,archived_from}' is distinct from 'null'::jsonb
    then
        raise exception 'archiving the personal starter did not restore later Support days';
    end if;
    perform set_config('request.jwt.claims', jsonb_build_object('sub', mentor, 'role', 'authenticated')::text, true);
    begin
        perform public.werdy_watcher_edit_starter(offline_owner, student_rename, cursor_before_edit);
        raise exception 'a stale mentor rename reset restored days';
    exception when sqlstate 'PT409' then
        null;
    end;
    cursor_before_edit := (acknowledgement->>'cursor')::bigint;
    student_rename := jsonb_set(student_rename, '{change,Deed,row,archived_from}', 'null');
    student_rename := jsonb_set(student_rename, '{change,Deed,row,past_archives}', '[[20755,20756]]');
    begin
        perform public.werdy_watcher_push(offline_owner, jsonb_build_array(student_rename));
        raise exception 'the older edit endpoint wrote a starter without a cursor';
    exception when sqlstate 'PT409' then
        null;
    end;
    perform public.werdy_watcher_edit_starter(offline_owner, student_rename, cursor_before_edit);
    perform public.werdy_watcher_edit_starter(offline_owner, student_rename, cursor_before_edit);
    acknowledgement := public.werdy_watch_pull(offline_owner, 0, 50);
    if acknowledgement #>> '{changes,-1,pending,change,Deed,row,cohort_deed,name,text}' is distinct from 'One page daily'
        or acknowledgement #> '{changes,-1,pending,change,Deed,row,cohort_deed,past_archives}'
            is distinct from '[[20755,20756]]'::jsonb
    then
        raise exception 'a fresh mentor rename or its retry changed the archive';
    end if;
    perform public.werdy_cohort_push(cohort, jsonb_build_array(template_rename));
    acknowledgement := public.werdy_watch_pull(leaving_owner, 0, 50);
    if acknowledgement #> '{changes,-1,pending,change,Deed,row,cohort_deed,past_archives}'
            is distinct from '[[20755,20756]]'::jsonb
        or acknowledgement #>> '{changes,-1,pending,change,Deed,row,cohort_deed,cohort_locked}' is distinct from 'true'
        or acknowledgement #>> '{changes,-1,pending,change,Deed,row,cohort_deed,name,text}' is distinct from 'Read a page'
        or acknowledgement #> '{changes,-1,pending,change,Deed,row,cohort_deed,archived_from}' is distinct from 'null'::jsonb
    then
        raise exception 'rejoin and later edits lost the finite archive or later dates';
    end if;
    perform public.werdy_cohort_set_student(missing_owner, null);
    perform set_config('request.jwt.claims', jsonb_build_object('sub', missing_owner, 'role', 'authenticated')::text, true);
    perform public.werdy_sync_push(jsonb_build_array(support_archive));
    perform public.werdy_sync_push(offline_batch);
    perform public.werdy_sync_push(jsonb_build_array(support_restore));
    acknowledgement := public.werdy_sync_pull(0);
    if acknowledgement #>> '{changes,-1,pending,change,Deed,row,cohort_deed,archived_from}' is distinct from '20755'
        or acknowledgement #>> '{changes,-1,pending,change,Deed,row,cohort_deed,cohort_locked}' is distinct from 'false'
    then
        raise exception 'restoring an unlocked Support deed made it count beside the personal starter';
    end if;
    perform set_config('request.jwt.claims', jsonb_build_object('sub', mentor, 'role', 'authenticated')::text, true);
    perform public.werdy_cohort_push(former_cohort, earlier_pick);
    perform public.werdy_cohort_set_student(two_copy_owner, cohort);
    acknowledgement := public.werdy_watch_pull(two_copy_owner, 0, 50);
    perform public.werdy_watcher_edit_starter(two_copy_owner, first_copy_archive, (acknowledgement->>'cursor')::bigint);
    perform public.werdy_cohort_set_student(two_copy_owner, former_cohort);
    perform set_config('request.jwt.claims', jsonb_build_object('sub', two_copy_owner, 'role', 'authenticated')::text, true);
    perform public.werdy_sync_push(jsonb_build_array(support_restore));
    perform set_config('request.jwt.claims', jsonb_build_object('sub', mentor, 'role', 'authenticated')::text, true);
    acknowledgement := public.werdy_watch_pull(two_copy_owner, 0, 50);
    perform public.werdy_watcher_edit_starter(two_copy_owner, second_copy_archive, (acknowledgement->>'cursor')::bigint);
    acknowledgement := public.werdy_watch_pull(two_copy_owner, 0, 50);
    if acknowledgement #>> '{changes,-1,pending,change,Deed,id,install}' is distinct from 'cohort_mentor'
        or acknowledgement #> '{changes,-1,pending,change,Deed,row,cohort_deed,past_archives}'
            is distinct from '[[20754,20756]]'::jsonb
        or acknowledgement #> '{changes,-1,pending,change,Deed,row,cohort_deed,archived_from}' is distinct from 'null'::jsonb
    then
        raise exception 'archiving one Support copy did not restore the other outside the overlap';
    end if;

    -- Phone B removes the overlap before Phone A syncs its cached rename.
    perform set_config('request.jwt.claims', jsonb_build_object('sub', missing_owner, 'role', 'authenticated')::text, true);
    perform public.werdy_sync_push(jsonb_build_array(jsonb_set(personal_archive, '{operation}', '6')));
    acknowledgement := public.werdy_sync_pull(0);
    if acknowledgement #> '{changes,-1,pending,change,Deed,row,cohort_deed,past_archives}'
            is distinct from '[[20755,20756]]'::jsonb then
        raise exception 'expected a finite overlap before the offline rename';
    end if;
    perform public.werdy_sync_push('[{"install":"phone_b","operation":1,"change":{"Deed":{"id":{"install":"phone","sequence":1},"row":null}}}]');
    student_rename := jsonb_set(owner_support_header, '{operation}', '7');
    student_rename := jsonb_set(student_rename, '{change,Deed,row}', (student_rename #> '{change,Deed,row}')
        || '{"name":{"text":"Offline new name"},"past_archives":[[20755,20756]],"starter_edit":{"rename":true,"archive":"keep"}}'::jsonb);
    acknowledgement := public.werdy_sync_push(jsonb_build_array(student_rename));
    if public.werdy_sync_push(jsonb_build_array(student_rename)) is distinct from acknowledgement then
        raise exception 'the cached rename did not keep its receipt on retry';
    end if;
    acknowledgement := public.werdy_sync_pull(0);
    if acknowledgement #>> '{changes,-1,pending,change,Deed,row,cohort_deed,name,text}' is distinct from 'Offline new name'
        or acknowledgement #> '{changes,-1,pending,change,Deed,row,cohort_deed,past_archives}' is distinct from '[]'::jsonb
        or acknowledgement #> '{changes,-1,pending,change,Deed,row,cohort_deed,archived_from}' is distinct from 'null'::jsonb
    then
        raise exception 'the cached rename archived the days that no longer overlapped';
    end if;
    -- Deliberate archive and restore still affect the saved Support schedule.
    perform public.werdy_sync_push(jsonb_build_array(
        jsonb_set(jsonb_set(jsonb_set(student_rename, '{install}', '"phone_b"'), '{operation}', '2'),
            '{change,Deed,row,name,text}', '"Second phone name"')));
    support_archive := jsonb_set(student_rename, '{operation}', '8');
    support_archive := jsonb_set(support_archive, '{change,Deed,row}', (support_archive #> '{change,Deed,row}')
        || '{"archived_from":20758,"past_archives":[],"starter_edit":{"rename":false,"archive":{"archive":20758}}}'::jsonb);
    perform public.werdy_sync_push(jsonb_build_array(support_archive));
    support_restore := jsonb_set(student_rename, '{operation}', '9');
    support_restore := jsonb_set(support_restore, '{change,Deed,row}', (support_restore #> '{change,Deed,row}')
        || '{"past_archives":[[20758,20760]],"starter_edit":{"rename":false,"archive":{"restore":20760}}}'::jsonb);
    perform public.werdy_sync_push(jsonb_build_array(support_restore));
    acknowledgement := public.werdy_sync_pull(0);
    if acknowledgement #> '{changes,-1,pending,change,Deed,row,cohort_deed,past_archives}'
            is distinct from '[[20758,20760]]'::jsonb
        or acknowledgement #>> '{changes,-1,pending,change,Deed,row,cohort_deed,name,text}'
            is distinct from 'Second phone name'
    then
        raise exception 'the owner could not archive and restore without changing the other phone name';
    end if;

    -- Both templates exist before the first is archived. A later enrollee sees
    -- the same scoring periods as the student who received each edit live.
    perform set_config('request.jwt.claims', jsonb_build_object('sub', mentor, 'role', 'authenticated')::text, true);
    perform public.werdy_cohort_set_student(replay_current, replay_cohort);
    perform public.werdy_cohort_push(replay_cohort, template);
    perform public.werdy_cohort_push(replay_cohort, replay_second);
    perform public.werdy_cohort_push(replay_cohort, jsonb_build_array(
        jsonb_set(first_copy_archive, '{change,Deed,row,archived_from}', '20756')));
    perform public.werdy_cohort_set_student(replay_late, replay_cohort);
    foreach student in array array[replay_current, replay_late] loop
        if werdy_private.starter_active_days(
                werdy_private.latest_starter_deed(student, template #> '{0,change,Deed,id}')->'row')
                is distinct from '{[20754,20756)}'::int8multirange
            or werdy_private.starter_active_days(
                werdy_private.latest_starter_deed(student, replay_second #> '{0,change,Deed,id}')->'row')
                is distinct from '{[20756,)}'::int8multirange
        then
            raise exception 'live and replayed templates must score one copy on each day';
        end if;
    end loop;
end $$;

rollback;

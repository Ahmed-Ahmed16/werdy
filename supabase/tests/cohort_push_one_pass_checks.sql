-- A cohort write walks the students once (issue #449, migration
-- 20261212200000_cohort_push_one_pass.sql). The old push, which walked every
-- student for each operation, is kept below as pg_temp.cohort_push_per_operation.
-- Two cohorts with the same students get the same batches, one through each
-- push, and every student must end with the same stream, locks and starter
-- state. Run as the database owner after every migration. Everything rolls back.
begin;
set local request.jwt.claim.sub = '';

-- The push as it was in 20261202060000_cohort_starter_skips.sql.
create function pg_temp.cohort_push_per_operation(cohort uuid, batch jsonb)
returns jsonb language plpgsql volatile set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    op jsonb;
    kind text;
    logged werdy_private.cohort_ops%rowtype;
    student uuid;
begin
    perform werdy_private.cohort_batch_check(batch);
    perform 1 from public.werdy_cohorts c where c.id = cohort for update;
    if not found or not werdy_private.cohort_watches(cohort, caller) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    for op in select pg_catalog.jsonb_array_elements(batch) loop
        kind := werdy_private.watcher_op_kind(op);
        if kind = 'Note' then
            raise exception 'notes belong to one student' using errcode = '22023';
        end if;
        if kind = 'Rule' and not exists (
            select 1 from werdy_private.cohort_ops o where o.cohort_id = cohort
                and o.pending #> '{change,Deed,id}' = op #> '{change,Rule,id}'
        ) then
            raise exception 'rule needs a deed in this cohort' using errcode = '42501';
        end if;
        select o.* into logged from werdy_private.cohort_ops o
            where o.cohort_id = cohort and o.install = op->>'install'
                and o.operation = (op->>'operation')::numeric;
        if found then
            if logged.pending <> op then
                raise exception 'operation id reused for different change' using errcode = '22023';
            end if;
            continue;
        end if;
        perform werdy_private.check_watcher_deed(cohort, true, op, batch);
        insert into werdy_private.cohort_ops(cohort_id, install, operation, pending, added_by)
            values (cohort, op->>'install', (op->>'operation')::numeric, op, caller) returning * into logged;
        for student in select s.owner from public.werdy_cohort_students s
            where s.cohort_id = cohort order by s.owner loop
            perform 1 from public.werdy_sync_heads h where h.owner = student for update;
            perform werdy_private.apply_cohort_template(student, logged, batch);
        end loop;
    end loop;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

-- Everything a cohort write can change for one student. Receive times are
-- left out: they come from the clock.
create function pg_temp.student_state(student uuid) returns jsonb language sql as $$
    select pg_catalog.jsonb_build_object(
        'stream', (select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_array(
                c.sequence, c.install, c.operation, c.pending, c.cohort_added_by, c.cohort_locked)
                order by c.sequence), '[]'::jsonb)
            from public.werdy_sync_changes c where c.owner = student),
        'head', (select h.last_sequence from public.werdy_sync_heads h where h.owner = student),
        'locks', (select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_array(
                l.deed_install, l.deed_sequence, l.added_by)
                order by l.deed_install, l.deed_sequence), '[]'::jsonb)
            from werdy_private.cohort_locks l where l.owner = student),
        'skips', (select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_array(
                s.deed_id, s.base_header) order by s.deed_id), '[]'::jsonb)
            from werdy_private.cohort_starter_skips s where s.owner = student))
$$;

create function pg_temp.cohort_log(cohort uuid) returns jsonb language sql as $$
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_array(
            o.install, o.operation, o.pending, o.added_by) order by o.seq), '[]'::jsonb)
    from werdy_private.cohort_ops o where o.cohort_id = cohort
$$;

create function pg_temp.deed(sequence integer, operation integer, day integer, name text,
    starter text, archived integer default null)
returns jsonb language sql as $$
    select pg_catalog.jsonb_build_object('install', 'cohort_mentor', 'operation', operation,
        'change', pg_catalog.jsonb_build_object('Deed', pg_catalog.jsonb_build_object(
            'id', pg_catalog.jsonb_build_object('install', 'cohort_mentor', 'sequence', sequence),
            'row', pg_catalog.jsonb_build_object('created_on', day, 'archived_from', archived,
                'past_archives', '[]'::jsonb, 'name', pg_catalog.jsonb_build_object('text', name),
                'starter_key', starter))))
$$;

create function pg_temp.rule(sequence integer, operation integer, day integer)
returns jsonb language sql as $$
    select pg_catalog.jsonb_build_object('install', 'cohort_mentor', 'operation', operation,
        'change', pg_catalog.jsonb_build_object('Rule', pg_catalog.jsonb_build_object(
            'id', pg_catalog.jsonb_build_object('install', 'cohort_mentor', 'sequence', sequence),
            'from_day', day,
            'rule', '{"schedule":"every_day","target":null,"category":"quran","slot":"morning"}'::jsonb)))
$$;

-- Sends one batch to the cohort on the new push and to its twin on the old
-- push, then checks that each pair of students and the two logs agree.
create function pg_temp.push_both(fresh uuid, old uuid, batch jsonb, pairs uuid[][])
returns void language plpgsql as $$
declare
    pair uuid[];
begin
    perform public.werdy_cohort_push(fresh, batch);
    perform pg_temp.cohort_push_per_operation(old, batch);
    if pg_temp.cohort_log(fresh) is distinct from pg_temp.cohort_log(old) then
        raise exception 'the cohort logs differ after %', batch;
    end if;
    foreach pair slice 1 in array pairs loop
        if pg_temp.student_state(pair[1]) is distinct from pg_temp.student_state(pair[2]) then
            raise exception 'a student copy differs after %: % against %', batch,
                pg_temp.student_state(pair[1]), pg_temp.student_state(pair[2]);
        end if;
    end loop;
end $$;

do $$
declare
    mentor uuid := gen_random_uuid();
    fresh_cohort uuid;
    old_cohort uuid;
    -- Each student has a twin with the same history in the other cohort.
    plain_new uuid := gen_random_uuid();
    plain_old uuid := gen_random_uuid();
    starter_new uuid := gen_random_uuid();
    starter_old uuid := gen_random_uuid();
    marks_new uuid := gen_random_uuid();
    marks_old uuid := gen_random_uuid();
    pairs uuid[][];
    student uuid;
    personal_starter jsonb := '[
        {"install":"phone","operation":1,"change":{"Deed":{"id":{"install":"phone","sequence":1},"row":{"created_on":20753,"archived_from":null,"past_archives":[],"name":{"text":"Quran reading"},"starter_key":"quran_reading"}}}},
        {"install":"phone","operation":2,"change":{"Rule":{"id":{"install":"phone","sequence":1},"from_day":20753,"rule":{"schedule":"every_day","target":null,"category":"quran","slot":"morning"}}}}]';
    personal_marks jsonb := '[
        {"install":"phone","operation":1,"change":{"Deed":{"id":{"install":"phone","sequence":1},"row":{"created_on":20750,"archived_from":null,"past_archives":[],"name":{"text":"Walk"},"starter_key":null}}}},
        {"install":"phone","operation":2,"change":{"Rule":{"id":{"install":"phone","sequence":1},"from_day":20750,"rule":{"schedule":"every_day","target":null,"category":"health","slot":"morning"}}}},
        {"install":"phone","operation":3,"change":{"Mark":{"id":{"install":"phone","sequence":1},"day":20754,"entry":{"mark":"done","entered_on":20754}}}}]';
    refused text;
begin
    insert into auth.users(id, email) values
        (mentor, 'mentor@one-pass.test'),
        (plain_new, 'plain-new@one-pass.test'), (plain_old, 'plain-old@one-pass.test'),
        (starter_new, 'starter-new@one-pass.test'), (starter_old, 'starter-old@one-pass.test'),
        (marks_new, 'marks-new@one-pass.test'), (marks_old, 'marks-old@one-pass.test');
    fresh_cohort := werdy_private.cohort_create('One pass new');
    old_cohort := werdy_private.cohort_create('One pass old');
    perform werdy_private.cohort_appoint('One pass new', 'mentor@one-pass.test');
    perform werdy_private.cohort_appoint('One pass old', 'mentor@one-pass.test');
    pairs := array[[plain_new, plain_old], [starter_new, starter_old], [marks_new, marks_old]];
    foreach student in array array[plain_new, plain_old, starter_new, starter_old, marks_new, marks_old] loop
        insert into public.werdy_shares(owner, watcher, created_at, cohort_consent)
            values (student, mentor, 1, true);
    end loop;
    foreach student in array array[starter_new, starter_old] loop
        perform set_config('request.jwt.claims', jsonb_build_object('sub', student, 'role', 'authenticated')::text, true);
        perform public.werdy_sync_push(personal_starter);
    end loop;
    foreach student in array array[marks_new, marks_old] loop
        perform set_config('request.jwt.claims', jsonb_build_object('sub', student, 'role', 'authenticated')::text, true);
        perform public.werdy_sync_push(personal_marks);
    end loop;
    perform set_config('request.jwt.claims', jsonb_build_object('sub', mentor, 'role', 'authenticated')::text, true);
    foreach student in array array[plain_new, starter_new, marks_new] loop
        perform public.werdy_cohort_set_student(student, fresh_cohort);
    end loop;
    foreach student in array array[plain_old, starter_old, marks_old] loop
        perform public.werdy_cohort_set_student(student, old_cohort);
    end loop;

    -- A plain deed with its first rule.
    perform pg_temp.push_both(fresh_cohort, old_cohort,
        jsonb_build_array(pg_temp.deed(1, 1, 20754, 'Read a page', null), pg_temp.rule(1, 2, 20754)), pairs);
    -- A ready pick the starter student already tracks, so that copy is skipped.
    perform pg_temp.push_both(fresh_cohort, old_cohort,
        jsonb_build_array(pg_temp.deed(3, 3, 20754, 'Quran reading', 'quran_reading'), pg_temp.rule(3, 4, 20754)),
        pairs);
    -- Three operations in one batch: a rename, a new rule and a starter archive.
    perform pg_temp.push_both(fresh_cohort, old_cohort, jsonb_build_array(
        pg_temp.deed(1, 5, 20754, 'Read two pages', null),
        pg_temp.rule(1, 6, 20760),
        pg_temp.deed(3, 7, 20754, 'Quran reading', 'quran_reading', 20758)), pairs);
    -- A retry of the first batch with one new operation: only the new one lands.
    perform pg_temp.push_both(fresh_cohort, old_cohort, jsonb_build_array(
        pg_temp.deed(1, 1, 20754, 'Read a page', null), pg_temp.rule(1, 2, 20754),
        pg_temp.rule(3, 8, 20759)), pairs);
    -- A plain retry writes nothing.
    perform pg_temp.push_both(fresh_cohort, old_cohort,
        jsonb_build_array(pg_temp.deed(1, 1, 20754, 'Read a page', null), pg_temp.rule(1, 2, 20754)), pairs);

    -- The checks above must have compared real copies.
    if jsonb_array_length(pg_temp.student_state(plain_new)->'stream') <> 8
        or jsonb_array_length(pg_temp.student_state(starter_new)->'skips') <> 1
        or pg_temp.student_state(starter_new) #> '{skips,0,1}' <> 'null'::jsonb
        or jsonb_array_length(pg_temp.cohort_log(fresh_cohort)) <> 8 then
        raise exception 'the fixture did not copy what it should: %, %',
            pg_temp.student_state(plain_new), pg_temp.student_state(starter_new);
    end if;

    -- A batch whose last operation is refused writes nothing, on either push,
    -- with the same error.
    foreach refused in array array[
        format('select public.werdy_cohort_push(%L, %L::jsonb)', fresh_cohort, jsonb_build_array(
            pg_temp.deed(9, 9, 20755, 'Fast', null), pg_temp.rule(9, 10, 20755), pg_temp.rule(99, 11, 20755))),
        format('select pg_temp.cohort_push_per_operation(%L, %L::jsonb)', old_cohort, jsonb_build_array(
            pg_temp.deed(9, 9, 20755, 'Fast', null), pg_temp.rule(9, 10, 20755), pg_temp.rule(99, 11, 20755)))]
    loop
        begin
            execute refused;
            raise exception 'was not refused: %', refused;
        exception when sqlstate '42501' then
            null;
        end;
    end loop;
    if jsonb_array_length(pg_temp.cohort_log(fresh_cohort)) <> 8
        or jsonb_array_length(pg_temp.student_state(plain_new)->'stream') <> 8 then
        raise exception 'a refused batch left a change behind';
    end if;
    perform pg_temp.push_both(fresh_cohort, old_cohort, '[]'::jsonb, pairs);

    -- A cohort with no students still logs the batch.
    perform werdy_private.cohort_create('One pass empty');
    perform werdy_private.cohort_appoint('One pass empty', 'mentor@one-pass.test');
    perform public.werdy_cohort_push((select c.id from public.werdy_cohorts c where c.name = 'One pass empty'),
        jsonb_build_array(pg_temp.deed(1, 1, 20754, 'Read a page', null), pg_temp.rule(1, 2, 20754)));
    if jsonb_array_length(pg_temp.cohort_log(
        (select c.id from public.werdy_cohorts c where c.name = 'One pass empty'))) <> 2 then
        raise exception 'a cohort with no students lost its log';
    end if;
end $$;

rollback;

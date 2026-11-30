begin;
set local request.jwt.claim.sub = '';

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

-- Two Support copies of one starter created on the same day. The second copy's
-- deed id sorts before the first, as a random watcher install suffix can.
-- The copy the student received first keeps its days and its marks still score.
do $$
declare
    mentor uuid := gen_random_uuid();
    other_mentor uuid := gen_random_uuid();
    student uuid := gen_random_uuid();
    cohort uuid;
    first_copy jsonb := pg_temp.starter_batch('cohort_mentor', 1, 'quran_reading', 20754);
    second_copy jsonb := pg_temp.starter_batch('cohort_aaa', 1, 'quran_reading', 20754);
    mark jsonb := '{"install":"phone","operation":1,"change":{"Mark":{"id":{"install":"cohort_mentor","sequence":1},"day":20754,"entry":{"mark":"done","entered_on":20754}}}}';
begin
    if second_copy #> '{0,change,Deed,id}' >= first_copy #> '{0,change,Deed,id}' then
        raise exception 'fixture: the second copy must sort before the first by deed id';
    end if;
    insert into auth.users(id, email) values
        (mentor, 'mentor@tie.test'), (other_mentor, 'second@tie.test'), (student, 'student@tie.test');
    cohort := werdy_private.cohort_create('Starter tie test');
    perform werdy_private.cohort_appoint('Starter tie test', 'mentor@tie.test');
    perform werdy_private.cohort_appoint('Starter tie test', 'second@tie.test');
    insert into public.werdy_shares(owner, watcher, created_at, cohort_consent)
        values (student, mentor, 1, true), (student, other_mentor, 1, true);

    perform set_config('request.jwt.claims', jsonb_build_object('sub', mentor, 'role', 'authenticated')::text, true);
    perform public.werdy_cohort_set_student(student, cohort);
    perform public.werdy_cohort_push(cohort, first_copy);
    perform set_config('request.jwt.claims', jsonb_build_object('sub', student, 'role', 'authenticated')::text, true);
    perform public.werdy_sync_push(jsonb_build_array(mark));
    perform set_config('request.jwt.claims', jsonb_build_object('sub', other_mentor, 'role', 'authenticated')::text, true);
    perform public.werdy_cohort_push(cohort, second_copy);

    if werdy_private.starter_active_days(
            werdy_private.latest_starter_deed(student, first_copy #> '{0,change,Deed,id}')->'row')
            is distinct from '{[20754,)}'::int8multirange
        or not pg_catalog.isempty(werdy_private.starter_active_days(
            werdy_private.latest_starter_deed(student, second_copy #> '{0,change,Deed,id}')->'row'))
    then
        raise exception 'a same day Support copy took the days of the copy the student already marked';
    end if;
    if not exists (select 1 from public.werdy_sync_changes c where c.owner = student and c.pending = mark) then
        raise exception 'the mark on the first copy was lost';
    end if;
end $$;

rollback;

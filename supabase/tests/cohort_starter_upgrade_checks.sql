begin;
set local request.jwt.claim.sub = '';

do $$
declare
    mentor uuid := gen_random_uuid();
    student uuid := gen_random_uuid();
    cohort uuid;
    legacy_deed jsonb := '{"install":"cohort_legacy","operation":1,"change":{"Deed":{
        "id":{"install":"cohort_legacy","sequence":1},"row":{"created_on":20754,"archived_from":null,
        "past_archives":[],"name":{"text":"Original Support name"},"starter_key":"quran_reading"}}}}';
    legacy_rule jsonb := '{"install":"cohort_legacy","operation":2,"change":{"Rule":{
        "id":{"install":"cohort_legacy","sequence":1},"from_day":20754,
        "rule":{"schedule":"every_day","target":null,"category":"quran","slot":"morning"}}}}';
    legacy_id jsonb := legacy_deed #> '{change,Deed,id}';
    deleted_id jsonb := '{"install":"cohort_legacy","sequence":3}';
    personal_id jsonb := '{"install":"phone","sequence":1}';
    owner_header jsonb := jsonb_set(jsonb_set(
        legacy_deed, '{install}', '"phone"'), '{change,Deed,row,name,text}', '"Renamed by student"');
    owner_ordinary jsonb := jsonb_set(jsonb_set(jsonb_set(owner_header, '{operation}', '2'),
        '{change,Deed,id}', '{"install":"phone","sequence":2}'), '{change,Deed,row,starter_key}', '"duha"');
    owner_rule jsonb := jsonb_set(jsonb_set(legacy_rule, '{install}', '"phone"'), '{operation}', '7');
    personal_deed jsonb := jsonb_set(jsonb_set(jsonb_set(owner_header, '{operation}', '4'),
        '{change,Deed,id}', personal_id), '{change,Deed,row,created_on}', '20755');
    personal_mark jsonb := '{"install":"phone","operation":5,"change":{"Mark":{
        "id":{"install":"phone","sequence":1},"day":20755,"entry":{"mark":"done","entered_on":20755}}}}';
    support_mark jsonb := jsonb_set(jsonb_set(personal_mark, '{operation}', '8'), '{change,Mark,id}', legacy_id);
    prior_head bigint;
    first_pull jsonb;
begin
    insert into auth.users(id, email) values
        (mentor, 'mentor@starter-upgrade.test'), (student, 'student@starter-upgrade.test');
    cohort := werdy_private.cohort_create('Starter upgrade test');
    perform werdy_private.cohort_appoint('Starter upgrade test', 'mentor@starter-upgrade.test');
    insert into public.werdy_shares(owner, watcher, created_at, cohort_consent)
        values (student, mentor, 1, true);
    perform set_config('request.jwt.claims', jsonb_build_object('sub', mentor, 'role', 'authenticated')::text, true);
    perform public.werdy_cohort_set_student(student, cohort);

    -- The old watcher RPC wrote the header and rule through append_change,
    -- with no saved intent. Both copies are unlocked when the student leaves.
    perform werdy_private.append_change(student, legacy_deed, mentor, cohort);
    perform werdy_private.append_change(student, legacy_rule, mentor, cohort);
    perform werdy_private.append_change(student, jsonb_set(jsonb_set(legacy_deed, '{operation}', '3'),
        '{change,Deed,id}', deleted_id), mentor, cohort);
    perform werdy_private.append_change(student, jsonb_set(jsonb_set(legacy_rule, '{operation}', '4'),
        '{change,Rule,id}', deleted_id), mentor, cohort);
    perform public.werdy_cohort_set_student(student, null);

    perform set_config('request.jwt.claims', jsonb_build_object('sub', student, 'role', 'authenticated')::text, true);
    -- Recreate owner stream rows from before intent was recorded.
    perform werdy_private.append_change(student, owner_header, student, null);
    perform werdy_private.append_change(student, owner_ordinary, student, null);
    perform werdy_private.append_change(student, jsonb_set(owner_rule,
        '{change,Rule,id}', '{"install":"phone","sequence":2}'), student, null);
    perform werdy_private.append_change(student, jsonb_set(jsonb_set(owner_header, '{operation}', '3'),
        '{change,Deed}', jsonb_build_object('id', deleted_id, 'row', null)), student, null);
    perform werdy_private.append_change(student, personal_deed, student, null);
    perform werdy_private.append_change(student, jsonb_set(jsonb_set(jsonb_set(owner_rule, '{operation}', '6'),
        '{change,Rule,id}', personal_id), '{change,Rule,from_day}', '20755'), student, null);
    perform werdy_private.append_change(student, personal_mark, student, null);
    perform werdy_private.append_change(student, support_mark, student, null);
    select last_sequence into prior_head from public.werdy_sync_heads where owner = student;
    if exists (select 1 from werdy_private.cohort_starter_skips where owner = student)
        or exists (select 1 from werdy_private.cohort_locks where owner = student) then
        raise exception 'fixture must begin with no saved intent or current locks';
    end if;

    perform werdy_private.backfill_support_starter_intent();
    if (select count(*) from werdy_private.cohort_starter_skips where owner = student) <> 1
        or not exists (select 1 from werdy_private.cohort_starter_skips
            where owner = student and deed_id = legacy_id and base_header = owner_header #> '{change,Deed,row}') then
        raise exception 'upgrade must seed only the current Support starter and keep its unprojected intent';
    end if;

    first_pull := public.werdy_sync_pull(prior_head);
    if jsonb_array_length(first_pull->'changes') <> 1
        or first_pull #> '{changes,0,pending,change,Deed,id}' is distinct from legacy_id
        or first_pull #> '{changes,0,pending,change,Deed,row,cohort_deed,archived_from}' is distinct from '20755'::jsonb
        or first_pull #> '{changes,0,pending,change,Deed,row,cohort_deed,cohort_locked}' is distinct from 'false'::jsonb
    then
        raise exception 'first pull after upgrade must show the corrected unlocked Support copy';
    end if;
    if (werdy_private.latest_starter_deed(student, personal_id)->'row') is distinct from personal_deed #> '{change,Deed,row}'
        or (select count(*) from public.werdy_sync_changes where owner = student and pending in (personal_mark, support_mark)) <> 2 then
        raise exception 'upgrade must preserve the personal header and both original marks';
    end if;
    perform werdy_private.backfill_support_starter_intent();
    if public.werdy_sync_pull(prior_head) is distinct from first_pull
        or not exists (select 1 from werdy_private.cohort_starter_skips
            where owner = student and deed_id = legacy_id and base_header = owner_header #> '{change,Deed,row}') then
        raise exception 'repeating upgrade must preserve the projection and saved intent';
    end if;
end $$;

rollback;

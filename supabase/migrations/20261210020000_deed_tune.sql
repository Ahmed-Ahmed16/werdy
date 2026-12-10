-- Mentors can set or release dated weight and catch up overrides for one student.
-- Every accepted change keeps its author and its position in the student stream.
begin;

do $$
begin
    if pg_catalog.to_regprocedure('werdy_private.sync_valid_before_tune(jsonb,text)') is null then
        alter function werdy_private.sync_valid(jsonb, text) rename to sync_valid_before_tune;
    end if;
end $$;

create or replace function werdy_private.sync_valid(v jsonb, kind text)
returns boolean language plpgsql immutable set search_path = '' as $$
declare
    body jsonb := v->'Tune';
    weight jsonb := body->'weight';
    catch_up jsonb := body->'catch_up';
begin
    if kind = 'pending' and (v->'change') ? 'Tune' then
        return werdy_private.sync_object(v, array['install','operation','change'])
            and werdy_private.sync_valid_before_tune(v->'install', 'install')
            and werdy_private.sync_valid_before_tune(v->'operation', 'positive_u64')
            and werdy_private.sync_valid(v->'change', 'change');
    end if;
    if kind is distinct from 'change' or not coalesce(v ? 'Tune', false) then
        return werdy_private.sync_valid_before_tune(v, kind);
    end if;
    if pg_catalog.jsonb_typeof(body) is distinct from 'object' then
        return false;
    end if;
    return werdy_private.sync_object(v, array['Tune'])
        and werdy_private.sync_object(body - array['weight','catch_up'], array['id','from_day'])
        and werdy_private.sync_valid_before_tune(body->'id', 'id')
        and werdy_private.sync_valid_before_tune(body->'from_day', 'day')
        and (weight is not null or catch_up is not null)
        and (weight is null or weight = '"release"'::jsonb
            or (werdy_private.sync_object(weight, array['set'])
                and pg_catalog.jsonb_typeof(weight->'set') = 'number'
                and weight->>'set' ~ '^[1-5]$'))
        and (catch_up is null or catch_up = '"release"'::jsonb
            or (werdy_private.sync_object(catch_up, array['set'])
                and pg_catalog.jsonb_typeof(catch_up->'set') = 'boolean'));
end $$;

create or replace function werdy_private.watcher_op_kind(op jsonb)
returns text language plpgsql immutable set search_path = '' as $$
declare kind text;
begin
    if not werdy_private.sync_valid(op, 'pending') then
        raise exception 'invalid sync operation' using errcode = '22023';
    end if;
    if pg_catalog.left(op->>'install', 7) <> 'cohort_' or op->>'install' = 'cohort_server' then
        raise exception 'watcher installs start with cohort_' using errcode = '22023';
    end if;
    select k into strict kind from pg_catalog.jsonb_object_keys(op->'change') as k;
    if kind = 'Deed' then
        if op #> '{change,Deed,row}' = 'null'::jsonb then
            raise exception 'a watcher can not delete a deed' using errcode = '42501';
        end if;
    elsif kind in ('Note', 'DeedNote') then
        if op #> array['change', kind, 'note'] = 'null'::jsonb then
            raise exception 'a watcher can not delete a note' using errcode = '42501';
        end if;
        -- Both note kinds belong to one student and stay out of cohort pushes.
        return 'Note';
    elsif kind not in ('Rule', 'Tune') then
        raise exception 'a watcher can not write this' using errcode = '42501';
    end if;
    if kind in ('Deed', 'Rule')
        and pg_catalog.left(op #>> array['change', kind, 'id', 'install'], 7) <> 'cohort_' then
        raise exception 'watcher deeds use a cohort install' using errcode = '22023';
    end if;
    return kind;
end $$;

create or replace function werdy_private.append_change(owner_id uuid, op jsonb,
    who uuid, cohort uuid, locked boolean default null)
returns void language plpgsql volatile security definer set search_path = '' as $$
declare
    head public.werdy_sync_heads%rowtype;
    receipt public.werdy_sync_changes%rowtype;
    kind text;
    creator uuid := who;
begin
    insert into public.werdy_sync_heads(owner) values (owner_id) on conflict (owner) do nothing;
    select h.* into strict head from public.werdy_sync_heads h where h.owner = owner_id for update;
    select c.* into receipt from public.werdy_sync_changes c
        where c.owner = owner_id and c.install = op->>'install'
            and c.operation = (op->>'operation')::numeric;
    if found then
        if receipt.pending <> op then
            raise exception 'operation id reused for different change' using errcode = '22023';
        end if;
        return;
    end if;
    if cohort is not null then
        select k into strict kind from pg_catalog.jsonb_object_keys(op->'change') as k;
        perform werdy_private.lock_deed(owner_id, op, kind, who, cohort);
        if kind = 'Deed' then
            select l.added_by into creator from werdy_private.cohort_locks l
                where l.owner = owner_id and l.deed_install = op #>> '{change,Deed,id,install}'
                    and l.deed_sequence = (op #>> '{change,Deed,id,sequence}')::numeric;
            locked := true;
        end if;
    end if;
    if head.last_sequence = 9223372036854775807 then
        raise exception 'sync sequence exhausted' using errcode = '22003';
    end if;
    head.last_sequence := head.last_sequence + 1;
    head.last_received_at := greatest(head.last_received_at,
        pg_catalog.floor(extract(epoch from pg_catalog.clock_timestamp()) * 1000)::bigint);
    insert into public.werdy_sync_changes(owner, sequence, received_at, install, operation, pending,
        cohort_added_by, cohort_locked)
        values (owner_id, head.last_sequence, head.last_received_at, op->>'install',
            (op->>'operation')::numeric, op, case when locked is not null or kind = 'Tune' then creator end, locked);
    update public.werdy_sync_heads h set last_sequence = head.last_sequence,
        last_received_at = head.last_received_at where h.owner = owner_id;
end $$;

create or replace function werdy_private.watcher_push_with_starter_cursor(
    owner_id uuid, batch jsonb, expected_cursor numeric)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    cohort uuid;
    observed_cohort uuid;
    op jsonb;
    current_cursor bigint;
    current_deed jsonb;
    current_starter text;
    starter text;
    has_receipt boolean;
    has_tune boolean;
    has_note boolean;
begin
    perform werdy_private.cohort_batch_check(batch);
    select pg_catalog.bool_or(item->'change' ? 'Tune'),
        pg_catalog.bool_or(item->'change' ?| array['Note', 'DeedNote'])
        into has_tune, has_note
        from pg_catalog.jsonb_array_elements(batch) as item;
    if has_tune and has_note then
        raise exception 'a batch cannot mix tunes and notes' using errcode = '42501';
    end if;
    select s.cohort_id into cohort from public.werdy_cohort_students s where s.owner = owner_id;
    if cohort is null or caller = owner_id or not werdy_private.cohort_watches(cohort, caller) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    observed_cohort := cohort;
    -- A new deed lock references the cohort. Take its lock before the stream head.
    perform 1 from public.werdy_cohorts c where c.id = observed_cohort for share;
    select h.last_sequence into current_cursor from public.werdy_sync_heads h where h.owner = owner_id for update;
    select s.cohort_id into cohort from public.werdy_cohort_students s where s.owner = owner_id for share;
    if cohort is distinct from observed_cohort then
        raise exception 'cohort membership changed' using errcode = '40001';
    end if;
    perform 1 from public.werdy_cohort_watchers w where w.cohort_id = cohort and w.watcher = caller for share;
    if not found then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    for op in select pg_catalog.jsonb_array_elements(batch) loop
        if op->'change' ? 'DeedNote' then
            raise exception 'a deed note needs a checked save' using errcode = '42501';
        end if;
        if op->'change' ? 'Tune' then
            -- An exact retry retains its original receipt even if the header changed.
            if pg_catalog.jsonb_typeof(werdy_private.latest_starter_deed(owner_id,
                    op #> '{change,Tune,id}')->'row') is distinct from 'object'
                and not exists (select 1 from public.werdy_sync_changes c where c.owner = owner_id
                    and c.install = op->>'install' and c.operation = (op->>'operation')::numeric
                    and c.pending = op) then
                raise exception 'tune needs a live deed' using errcode = '42501';
            end if;
            perform werdy_private.append_change(owner_id, op, caller, cohort);
            continue;
        end if;
        perform werdy_private.check_watcher_deed(owner_id, false, op, batch);
        if not (op->'change' ? 'Deed') then
            perform werdy_private.append_change(owner_id, op, caller, cohort);
            continue;
        end if;

        current_deed := werdy_private.latest_starter_deed(owner_id, op #> '{change,Deed,id}');
        current_starter := current_deed #>> '{row,starter_key}';
        starter := op #>> '{change,Deed,row,starter_key}';
        select exists (
            select 1 from public.werdy_sync_changes c where c.owner = owner_id
                and c.install = op->>'install' and c.operation = (op->>'operation')::numeric
        ) into has_receipt;
        if not has_receipt then
            if current_starter is not null and current_cursor is distinct from expected_cursor then
                raise exception 'student records changed before starter edit' using errcode = 'PT409';
            end if;
            if current_starter is not null and starter is distinct from current_starter then
                raise exception 'starter key can not change' using errcode = '22023';
            end if;
            if current_deed is null and starter is not null and not pg_catalog.isempty(
                werdy_private.starter_overlap_days(owner_id, op #> '{change,Deed}')) then
                raise exception 'student already tracks this starter deed' using errcode = 'PT409';
            end if;
            perform werdy_private.keep_support_starter_intent(owner_id, op #> '{change,Deed}', current_deed->'row');
        end if;
        perform werdy_private.append_change(owner_id, op, caller, cohort);
        if starter is not null and not has_receipt then
            perform werdy_private.reconcile_starter_key(owner_id, starter);
        end if;
    end loop;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

create or replace function public.werdy_cohort_push(cohort uuid, batch jsonb)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    op jsonb;
    kind text;
    logged werdy_private.cohort_ops%rowtype;
    student uuid;
begin
    perform werdy_private.cohort_batch_check(batch);
    -- Lock order everywhere: cohort row first, then a student's head.
    perform 1 from public.werdy_cohorts c where c.id = cohort for update;
    if not found or not werdy_private.cohort_watches(cohort, caller) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    for op in select pg_catalog.jsonb_array_elements(batch) loop
        kind := werdy_private.watcher_op_kind(op);
        if kind = 'Tune' then
            raise exception 'tune belongs to one student' using errcode = '42501';
        end if;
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

create or replace function werdy_private.cohort_accepted(c public.werdy_sync_changes)
returns jsonb language sql immutable set search_path = '' as $$
    select pg_catalog.jsonb_build_object(
        'pending', werdy_private.cohort_pending(c),
        'stamp', pg_catalog.jsonb_build_object('received_at', c.received_at, 'sequence', c.sequence))
        || case when c.pending->'change' ? 'Tune'
            then pg_catalog.jsonb_build_object('added_by', c.cohort_added_by)
            else '{}'::jsonb end
$$;

create or replace function public.werdy_sync_pull(after_cursor numeric)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    owner_id uuid := auth.uid();
    cursor bigint;
    changes jsonb;
begin
    if owner_id is null then raise exception 'sign in required' using errcode = '42501'; end if;
    if after_cursor is null or after_cursor < 0 or after_cursor > 9223372036854775807
        or after_cursor <> pg_catalog.trunc(after_cursor) then
        raise exception 'invalid sync cursor' using errcode = '22023';
    end if;
    select h.last_sequence into cursor from public.werdy_sync_heads as h where h.owner = owner_id;
    cursor := coalesce(cursor, 0);
    if after_cursor > cursor then raise exception 'cursor is ahead of server' using errcode = '22023'; end if;
    select coalesce(pg_catalog.jsonb_agg(werdy_private.cohort_accepted(c) order by c.sequence), '[]'::jsonb)
        into changes from public.werdy_sync_changes as c
        where c.owner = owner_id and c.sequence > after_cursor and c.sequence <= cursor;
    return pg_catalog.jsonb_build_object('changes', changes, 'cursor', cursor);
end
$$;

create or replace function public.werdy_watch_pull(owner_id uuid, after_cursor numeric, page_limit integer)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    changes jsonb;
    next_cursor bigint;
    head bigint;
begin
    -- The share lock makes revoke wait for this read. The next call is refused
    -- after revoke commits. Sync table SELECT policies remain owner only.
    -- A cohort watcher is checked the same way against the cohort rows.
    perform 1 from public.werdy_shares s where s.owner = owner_id and s.watcher = caller for share;
    if not found then
        perform 1 from public.werdy_cohort_students s
            join public.werdy_cohort_watchers w on w.cohort_id = s.cohort_id
            where s.owner = owner_id and w.watcher = caller for share of s, w;
        if not found then raise exception 'share access denied' using errcode = '42501'; end if;
    end if;
    if after_cursor is null or after_cursor < 0 or after_cursor > 9223372036854775807
        or after_cursor <> pg_catalog.trunc(after_cursor) or page_limit is null or page_limit not between 1 and 500 then
        raise exception 'invalid watch cursor or limit' using errcode = '22023';
    end if;
    select coalesce(h.last_sequence, 0) into head from public.werdy_sync_heads h where h.owner = owner_id;
    head := coalesce(head, 0);
    if after_cursor > head then raise exception 'cursor is ahead of server' using errcode = '22023'; end if;
    select coalesce(pg_catalog.jsonb_agg(werdy_private.cohort_accepted(c.item) order by c.sequence), '[]'::jsonb),
        coalesce(pg_catalog.max(c.sequence), after_cursor::bigint)
        into changes, next_cursor from (select stream as item, stream.received_at, stream.sequence
            from public.werdy_sync_changes stream
            where stream.owner = owner_id and stream.sequence > after_cursor and stream.sequence <= head
            order by stream.sequence limit page_limit) c;
    return pg_catalog.jsonb_build_object('changes', changes, 'cursor', next_cursor, 'has_more', next_cursor < head);
end $$;

create or replace function public.werdy_flag_scan_page(student uuid, after_cursor bigint, scan_head bigint)
returns jsonb language sql stable security definer set search_path = '' as $$
    select pg_catalog.jsonb_build_object(
        'changes', coalesce(pg_catalog.jsonb_agg(werdy_private.cohort_accepted(c.item) order by c.sequence), '[]'::jsonb),
        'cursor', coalesce(pg_catalog.max(c.sequence), after_cursor))
    from (select stream as item, stream.received_at, stream.sequence from public.werdy_sync_changes stream
        where stream.owner = student and stream.sequence > after_cursor and stream.sequence <= scan_head
        order by stream.sequence limit 500) c
$$;

create or replace function public.werdy_sync_push(batch jsonb)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    owner_id uuid := auth.uid();
    head public.werdy_sync_heads%rowtype;
    receipt public.werdy_sync_changes%rowtype;
    operation_json jsonb;
    deed_id jsonb;
    creation_day integer;
    previous_sequence bigint;
    replies jsonb := '[]'::jsonb;
begin
    if owner_id is null then raise exception 'sign in required' using errcode = '42501'; end if;
    if batch is null or pg_catalog.jsonb_typeof(batch) <> 'array' then
        raise exception 'batch must be an array' using errcode = '22023';
    end if;
    if pg_catalog.jsonb_array_length(batch) > 1024 or pg_catalog.octet_length(batch::text) > 1048576 then
        raise exception 'batch exceeds sync limits' using errcode = '22023';
    end if;
    -- Validate before obtaining the lock. Any later failure rolls back the batch.
    for operation_json in select pg_catalog.jsonb_array_elements(batch) loop
        if not werdy_private.owner_operation_valid(operation_json) then
            raise exception 'invalid sync operation' using errcode = '22023';
        end if;
        if operation_json->'change' ? 'Tune' then
            raise exception 'only a cohort watcher can tune a deed' using errcode = '42501';
        end if;
    end loop;
    insert into public.werdy_sync_heads(owner) values (owner_id) on conflict (owner) do nothing;
    select h.* into strict head from public.werdy_sync_heads as h where h.owner = owner_id for update;
    previous_sequence := head.last_sequence;
    for operation_json in select pg_catalog.jsonb_array_elements(batch) loop
        if pg_catalog.left(operation_json->>'install', 7) = 'cohort_' then
            raise exception 'cohort installs are reserved' using errcode = '42501';
        end if;

    end loop;
    for operation_json in select pg_catalog.jsonb_array_elements(batch) loop
        select c.* into receipt from public.werdy_sync_changes as c
            where c.owner = owner_id and c.install = operation_json->>'install'
                and c.operation = (operation_json->>'operation')::numeric;
        if found then
            if receipt.pending <> operation_json then
                raise exception 'operation id reused for different change' using errcode = '22023';
            end if;
        else
            deed_id := coalesce(operation_json #> '{change,Deed,id}',
                operation_json #> '{change,Rule,id}');
            if exists (select 1 from werdy_private.cohort_locks l
                where l.owner = owner_id and l.deed_install = deed_id->>'install'
                    and l.deed_sequence = (deed_id->>'sequence')::numeric) then
                raise exception 'deed is locked by a cohort watcher' using errcode = '42501';
            end if;
            if pg_catalog.left(deed_id->>'install', 7) = 'cohort_' then
                creation_day := werdy_private.cohort_deed_creation(owner_id, deed_id);
                if creation_day is null then
                    raise exception 'cohort deed has no verified origin' using errcode = '42501';
                end if;
                if pg_catalog.jsonb_typeof(operation_json #> '{change,Deed,row}') = 'object'
                    and (operation_json #>> '{change,Deed,row,created_on}')::integer <> creation_day then
                    raise exception 'deed creation day can not change' using errcode = '22023';
                end if;
                if operation_json #>> '{change,Deed,row,starter_key}' is not null then
                    perform werdy_private.keep_support_starter_intent(owner_id, operation_json #> '{change,Deed}',
                        werdy_private.latest_starter_deed(owner_id, deed_id)->'row');
                end if;
                if (operation_json #>> '{change,Rule,from_day}')::integer < creation_day then
                    raise exception 'rule precedes creation day' using errcode = '22023';
                end if;
            end if;
            if head.last_sequence = 9223372036854775807 then
                raise exception 'sync sequence exhausted' using errcode = '22003';
            end if;
            head.last_sequence := head.last_sequence + 1;
            head.last_received_at := greatest(head.last_received_at,
                pg_catalog.floor(extract(epoch from pg_catalog.clock_timestamp()) * 1000)::bigint);
            insert into public.werdy_sync_changes(owner, sequence, received_at, install, operation, pending)
                values (owner_id, head.last_sequence, head.last_received_at, operation_json->>'install',
                    (operation_json->>'operation')::numeric, operation_json) returning * into receipt;
        end if;
        replies := replies || pg_catalog.jsonb_build_array(werdy_private.cohort_accepted(receipt));
    end loop;
    update public.werdy_sync_heads as h set last_sequence = head.last_sequence,
        last_received_at = head.last_received_at where h.owner = owner_id;
    if head.last_sequence > previous_sequence then
        perform werdy_private.reconcile_changed_starters(owner_id, previous_sequence);
    end if;
    return pg_catalog.jsonb_build_object('changes', replies, 'cursor',
        (select h.last_sequence from public.werdy_sync_heads h where h.owner = owner_id));
end
$$;

revoke all on function werdy_private.sync_valid(jsonb, text), werdy_private.sync_valid_before_tune(jsonb, text),
    werdy_private.cohort_accepted(public.werdy_sync_changes) from public, anon, authenticated;
commit;

-- Keep an existing starter deed and its marks when applying Support picks.
begin;

create table if not exists werdy_private.cohort_starter_skips (
    owner uuid not null references auth.users(id) on delete cascade,
    deed_id jsonb not null,
    -- A null range means the student never received this copy.
    excluded_days int8multirange,
    primary key (owner, deed_id)
);
alter table werdy_private.cohort_starter_skips enable row level security;
revoke all on werdy_private.cohort_starter_skips from public, anon, authenticated;

create index if not exists werdy_sync_starter_header_history on public.werdy_sync_changes
    (owner, (pending #> '{change,Deed,id}'), sequence desc) where pending->'change' ? 'Deed';

-- Subtract past archive windows so only overlapping active days can conflict.
create or replace function werdy_private.starter_active_days(header jsonb)
returns int8multirange language sql immutable set search_path = '' as $$
    select pg_catalog.int8multirange(pg_catalog.int8range(
        (header->>'created_on')::bigint, (header->>'archived_from')::bigint))
        - coalesce(pg_catalog.range_agg(pg_catalog.int8range(
            (archived->>0)::bigint, (archived->>1)::bigint)), '{}'::int8multirange)
    from pg_catalog.jsonb_array_elements(header->'past_archives') as archived
$$;

-- The stream head must be locked first. Old versions and deleted deeds
-- cannot block a pick.
create or replace function werdy_private.starter_overlap_days(student uuid, candidate jsonb)
returns int8multirange language sql stable set search_path = '' as $$
    select coalesce(pg_catalog.range_agg(
        werdy_private.starter_active_days(latest.header)
            * werdy_private.starter_active_days(candidate->'row')), '{}'::int8multirange)
        from (
            select distinct on (c.pending #> '{change,Deed,id}') c.pending #> '{change,Deed,row}' as header
            from public.werdy_sync_changes c
            where c.owner = student and c.pending->'change' ? 'Deed'
                and c.pending #> '{change,Deed,id}' <> candidate->'id'
            order by c.pending #> '{change,Deed,id}', c.sequence desc
        ) latest
        where latest.header->>'starter_key' = candidate #>> '{row,starter_key}'
$$;

create or replace function werdy_private.keep_starter_exclusions(student uuid, target_deed_id jsonb, overlap int8multirange)
returns void language sql volatile set search_path = '' as $$
    insert into werdy_private.cohort_starter_skips as s values (student, target_deed_id, overlap)
        on conflict (owner, deed_id) do update set excluded_days = s.excluded_days + excluded.excluded_days
$$;

-- Preserve the template operation and its receipt. A separate server header
-- projects the overlapping dates as archives for every stream reader.
create or replace function werdy_private.apply_starter_exclusions(student uuid, target_deed_id jsonb)
returns void language plpgsql volatile set search_path = '' as $$
declare
    excluded_days int8multirange;
    deed_body jsonb;
    header jsonb;
    archives int8multirange;
    past_archives jsonb;
    archived_from bigint;
    creator uuid;
    locked boolean;
    next_event bigint;
begin
    select s.excluded_days into excluded_days from werdy_private.cohort_starter_skips s
        where s.owner = student and s.deed_id = target_deed_id;
    if excluded_days is null then return; end if;
    select c.pending #> '{change,Deed}' into deed_body
        from public.werdy_sync_changes c where c.owner = student and c.pending->'change' ? 'Deed'
            and c.pending #> '{change,Deed,id}' = target_deed_id order by c.sequence desc limit 1;
    header := deed_body->'row';
    if pg_catalog.jsonb_typeof(header) is distinct from 'object'
        or not (werdy_private.starter_active_days(header) && excluded_days) then
        return;
    end if;

    archives := pg_catalog.int8multirange(pg_catalog.int8range((header->>'created_on')::bigint, null))
        - (werdy_private.starter_active_days(header) - excluded_days);
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_array(pg_catalog.lower(span), pg_catalog.upper(span))
            order by pg_catalog.lower(span)) filter (where not pg_catalog.upper_inf(span)), '[]'::jsonb),
        pg_catalog.min(pg_catalog.lower(span)) filter (where pg_catalog.upper_inf(span))
        into past_archives, archived_from from pg_catalog.unnest(archives) as span;
    header := header || pg_catalog.jsonb_build_object('archived_from', archived_from, 'past_archives', past_archives);

    select l.added_by into creator from werdy_private.cohort_locks l where l.owner = student
        and l.deed_install = target_deed_id->>'install' and l.deed_sequence = (target_deed_id->>'sequence')::numeric;
    locked := found;
    if not locked then
        select c.cohort_added_by into creator from public.werdy_sync_changes c where c.owner = student
            and c.pending #> '{change,Deed,id}' = target_deed_id and c.cohort_locked is not null
            order by c.sequence desc limit 1;
    end if;
    select h.last_sequence + 1 into next_event from public.werdy_sync_heads h where h.owner = student;
    perform werdy_private.append_change(student, pg_catalog.jsonb_build_object(
        'install', 'cohort_server', 'operation', next_event, 'change', pg_catalog.jsonb_build_object(
            'Deed', pg_catalog.jsonb_set(deed_body, '{row}', header))), creator, null, locked);
end $$;

-- A skipped template has no student copy to edit or relock.
create or replace function werdy_private.apply_cohort_template(
    student uuid, template werdy_private.cohort_ops, batch jsonb)
returns void language plpgsql volatile set search_path = '' as $$
declare
    op jsonb := template.pending;
    target_deed_id jsonb := coalesce(op #> '{change,Deed,id}', op #> '{change,Rule,id}');
    candidate jsonb := op #> '{change,Deed}';
    current_header jsonb;
    overlap int8multirange;
begin
    if exists (select 1 from werdy_private.cohort_starter_skips s
        where s.owner = student and s.deed_id = target_deed_id and s.excluded_days is null)
    then
        return;
    end if;
    if candidate #>> '{row,starter_key}' is not null then
        select c.pending #> '{change,Deed,row}' into current_header
            from public.werdy_sync_changes c where c.owner = student and c.pending->'change' ? 'Deed'
                and c.pending #> '{change,Deed,id}' = target_deed_id
            order by c.sequence desc limit 1;
        if current_header is null or current_header = 'null'::jsonb then
            if batch is null then
                -- Replay includes archives. Compare the final active days.
                select o.pending #> '{change,Deed}' into candidate
                    from werdy_private.cohort_ops o where o.cohort_id = template.cohort_id
                        and o.pending #> '{change,Deed,id}' = target_deed_id
                    order by o.seq desc limit 1;
            end if;
            overlap := werdy_private.starter_overlap_days(student, candidate);
            if not pg_catalog.isempty(overlap) then
                -- A finished personal deed cannot block later days. An
                -- ongoing overlap means the student already tracks this pick.
                if pg_catalog.isempty(werdy_private.starter_active_days(candidate->'row') - overlap)
                    or exists (select 1 from pg_catalog.unnest(overlap) as span where pg_catalog.upper_inf(span))
                then
                    perform werdy_private.keep_starter_exclusions(student, target_deed_id, null);
                    return;
                end if;
                perform werdy_private.keep_starter_exclusions(student, target_deed_id, overlap);
            end if;
        end if;
    end if;
    if batch is null then
        -- A rejoin can restore a lock even when the old stream receipt exists.
        perform werdy_private.lock_deed(student, op,
            (select k from pg_catalog.jsonb_object_keys(op->'change') as k), template.added_by, template.cohort_id);
    else
        perform werdy_private.check_watcher_deed(student, false, op, batch);
    end if;
    perform werdy_private.append_change(student, op, template.added_by, template.cohort_id);
    if op->'change' ? 'Deed' then
        perform werdy_private.apply_starter_exclusions(student, target_deed_id);
    end if;
end $$;

-- The owner can sync while Support has the stream, or after leaving.
-- Check the Support origin independently of the current lock.
create or replace function werdy_private.archive_conflicting_support_starters(student uuid, previous_sequence bigint)
returns void language plpgsql volatile set search_path = '' as $$
declare
    saved_deed jsonb;
    support jsonb;
    overlap int8multirange;
begin
    for saved_deed in
        select distinct on (c.pending #> '{change,Deed,id}') c.pending #> '{change,Deed}'
        from public.werdy_sync_changes c
        where c.owner = student and c.sequence > previous_sequence and c.pending->'change' ? 'Deed'
        order by c.pending #> '{change,Deed,id}', c.sequence desc
    loop
        if pg_catalog.left(saved_deed #>> '{id,install}', 7) = 'cohort_' then
            perform werdy_private.apply_starter_exclusions(student, saved_deed->'id');
            continue;
        end if;
        if saved_deed #>> '{row,starter_key}' is null then continue; end if;
        for support in
            select latest.body from (
                select distinct on (c.pending #> '{change,Deed,id}') c.pending #> '{change,Deed}' as body
                from public.werdy_sync_changes c where c.owner = student and c.pending->'change' ? 'Deed'
                    and pg_catalog.left(c.pending #>> '{change,Deed,id,install}', 7) = 'cohort_'
                order by c.pending #> '{change,Deed,id}', c.sequence desc
            ) latest where latest.body #>> '{row,starter_key}' = saved_deed #>> '{row,starter_key}'
                and werdy_private.cohort_deed_creation(student, latest.body->'id') is not null
        loop
            overlap := werdy_private.starter_active_days(saved_deed->'row')
                * werdy_private.starter_active_days(support->'row');
            if pg_catalog.isempty(overlap) then continue; end if;
            perform werdy_private.keep_starter_exclusions(student, support->'id', overlap);
            perform werdy_private.apply_starter_exclusions(student, support->'id');
        end loop;
    end loop;
end $$;

revoke all on function werdy_private.starter_active_days(jsonb),
    werdy_private.starter_overlap_days(uuid,jsonb),
    werdy_private.keep_starter_exclusions(uuid,jsonb,int8multirange),
    werdy_private.apply_cohort_template(uuid,werdy_private.cohort_ops,jsonb),
    werdy_private.apply_starter_exclusions(uuid,jsonb),
    werdy_private.archive_conflicting_support_starters(uuid,bigint)
    from public, anon, authenticated;

create or replace function public.werdy_watcher_push(owner_id uuid, batch jsonb)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    cohort uuid;
    observed_cohort uuid;
    op jsonb;
begin
    perform werdy_private.cohort_batch_check(batch);
    select s.cohort_id into cohort from public.werdy_cohort_students s where s.owner = owner_id;
    if cohort is null or caller = owner_id or not werdy_private.cohort_watches(cohort, caller) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    observed_cohort := cohort;
    -- A new deed lock references the cohort. Take its lock before the stream head.
    perform 1 from public.werdy_cohorts c where c.id = observed_cohort for share;
    perform 1 from public.werdy_sync_heads h where h.owner = owner_id for update;
    select s.cohort_id into cohort from public.werdy_cohort_students s where s.owner = owner_id for share;
    if cohort is distinct from observed_cohort then
        raise exception 'cohort membership changed' using errcode = '40001';
    end if;
    if cohort is null or caller = owner_id or not werdy_private.cohort_watches(cohort, caller) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    for op in select pg_catalog.jsonb_array_elements(batch) loop
        if op->'change' ? 'DeedNote' then
            raise exception 'a deed note needs a checked save' using errcode = '42501';
        end if;
        perform werdy_private.check_watcher_deed(owner_id, false, op, batch);
        if op #>> '{change,Deed,row,starter_key}' is not null and not exists (
            select 1 from public.werdy_sync_changes c where c.owner = owner_id
                and c.pending->'change' ? 'Deed'
                and c.pending #> '{change,Deed,id}' = op #> '{change,Deed,id}'
        ) and not pg_catalog.isempty(
            werdy_private.starter_overlap_days(owner_id, op #> '{change,Deed}')) then
            raise exception 'student already tracks this starter deed' using errcode = 'PT409';
        end if;
        perform werdy_private.append_change(owner_id, op, caller, cohort);
        if op->'change' ? 'Deed' then
            perform werdy_private.apply_starter_exclusions(owner_id, op #> '{change,Deed,id}');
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

create or replace function public.werdy_cohort_set_student(owner_id uuid, cohort uuid, only_if_unassigned boolean default false)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    current_cohort uuid;
    observed_cohort uuid;
    logged werdy_private.cohort_ops%rowtype;
    rejoining boolean;
    restored_deed jsonb;
    first_lock uuid;
    second_lock uuid;
begin
    if owner_id is null or caller = owner_id then
        raise exception 'invalid cohort change' using errcode = '22023';
    end if;
    select s.cohort_id into current_cohort from public.werdy_cohort_students s where s.owner = owner_id;
    if cohort is null and current_cohort is null then
        return pg_catalog.jsonb_build_object('ok', true);
    end if;
    -- Lock the cohorts involved in id order, then the student's head.
    observed_cohort := current_cohort;
    first_lock := least(coalesce(current_cohort, cohort), coalesce(cohort, current_cohort));
    second_lock := greatest(coalesce(current_cohort, cohort), coalesce(cohort, current_cohort));
    perform 1 from public.werdy_cohorts c where c.id = first_lock for update;
    if second_lock <> first_lock then
        perform 1 from public.werdy_cohorts c where c.id = second_lock for update;
    end if;
    insert into public.werdy_sync_heads(owner) values (owner_id) on conflict do nothing;
    perform 1 from public.werdy_sync_heads h where h.owner = owner_id for update;
    select s.cohort_id into current_cohort from public.werdy_cohort_students s where s.owner = owner_id;
    if current_cohort is distinct from observed_cohort then
        raise exception 'cohort membership changed' using errcode = '40001';
    end if;
    if only_if_unassigned and current_cohort is not null and current_cohort is distinct from cohort then
        raise exception 'student already belongs to a cohort' using errcode = '22023';
    end if;
    if current_cohort is not null and not werdy_private.cohort_watches(current_cohort, caller) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    if cohort is not null then
        if not exists (select 1 from public.werdy_cohorts c where c.id = cohort)
            or not werdy_private.cohort_watches(cohort, caller) then
            raise exception 'cohort access denied' using errcode = '42501';
        end if;
        if current_cohort is distinct from cohort and not exists (select 1 from public.werdy_shares s
            where s.owner = owner_id and s.watcher = caller and s.cohort_consent for share of s) then
            raise exception 'student has not accepted this watcher' using errcode = '42501';
        end if;
    end if;
    if current_cohort is not distinct from cohort then
        return pg_catalog.jsonb_build_object('ok', true);
    end if;
    -- Keep current copies and notify devices that their locks changed.
    perform werdy_private.publish_cohort_deed_state(owner_id, false);
    delete from werdy_private.cohort_locks l where l.owner = owner_id;
    delete from public.werdy_cohort_students s where s.owner = owner_id;
    if cohort is not null then
        insert into public.werdy_cohort_students(owner, cohort_id, set_by) values (owner_id, cohort, caller);
        select exists (select 1 from werdy_private.cohort_ops o
            join public.werdy_sync_changes c on c.owner = owner_id and c.install = o.install
                and c.operation = o.operation
            where o.cohort_id = cohort) into rejoining;
        for logged in select o.* from werdy_private.cohort_ops o where o.cohort_id = cohort order by o.seq loop
            perform werdy_private.apply_cohort_template(owner_id, logged, null);
        end loop;
        if rejoining then
            perform werdy_private.publish_cohort_deed_state(owner_id, true);
            -- The publisher may restore the raw template after a deletion.
            for restored_deed in
                select s.deed_id from werdy_private.cohort_starter_skips s
                join werdy_private.cohort_locks l on l.owner = s.owner
                    and l.deed_install = s.deed_id->>'install'
                    and l.deed_sequence = (s.deed_id->>'sequence')::numeric
                where s.owner = owner_id and s.excluded_days is not null
            loop
                perform werdy_private.apply_starter_exclusions(owner_id, restored_deed);
            end loop;
        end if;
    end if;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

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
        if pg_catalog.octet_length(operation_json::text) > 16384 or not werdy_private.sync_valid(operation_json,'pending') then
            raise exception 'invalid sync operation' using errcode = '22023';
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
        replies := replies || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
            'pending', werdy_private.cohort_pending(receipt), 'stamp', pg_catalog.jsonb_build_object(
                'received_at', receipt.received_at, 'sequence', receipt.sequence)));
    end loop;
    update public.werdy_sync_heads as h set last_sequence = head.last_sequence,
        last_received_at = head.last_received_at where h.owner = owner_id;
    if head.last_sequence > previous_sequence then
        perform werdy_private.archive_conflicting_support_starters(owner_id, previous_sequence);
    end if;
    return pg_catalog.jsonb_build_object('changes', replies, 'cursor',
        (select h.last_sequence from public.werdy_sync_heads h where h.owner = owner_id));
end
$$;

commit;

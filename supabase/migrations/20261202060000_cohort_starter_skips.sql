-- Keep an existing starter deed and its marks when applying Support picks.
begin;

-- Only the first run needs to find Support copies from the previous schema.
select pg_catalog.set_config('werdy.seed_support_starter_intent',
    (pg_catalog.to_regclass('werdy_private.cohort_starter_skips') is null)::text, true);
create table if not exists werdy_private.cohort_starter_skips (
    owner uuid not null references auth.users(id) on delete cascade,
    deed_id jsonb not null,
    -- A null header means the student never received this copy.
    base_header jsonb,
    primary key (owner, deed_id)
);
alter table werdy_private.cohort_starter_skips enable row level security;
revoke all on werdy_private.cohort_starter_skips from public, anon, authenticated;

-- Writers lock sync heads before writing changes. Drain them in that order
-- before the index locks the changes table for the rest of the transaction.
do $$
begin
    if pg_catalog.current_setting('werdy.seed_support_starter_intent')::boolean then
        lock table public.werdy_sync_heads in exclusive mode;
    end if;
end $$;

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

create or replace function werdy_private.starter_header_with_days(header jsonb, active_days int8multirange)
returns jsonb language sql immutable set search_path = '' as $$
    select header || pg_catalog.jsonb_build_object(
        'past_archives', coalesce(pg_catalog.jsonb_agg(
            pg_catalog.jsonb_build_array(pg_catalog.lower(span), pg_catalog.upper(span))
            order by pg_catalog.lower(span)) filter (where not pg_catalog.upper_inf(span)), '[]'::jsonb),
        'archived_from', pg_catalog.min(pg_catalog.lower(span)) filter (where pg_catalog.upper_inf(span)))
    from pg_catalog.unnest(pg_catalog.int8multirange(pg_catalog.int8range((header->>'created_on')::bigint, null))
        - active_days) as span
$$;

create or replace function werdy_private.latest_starter_deed(student uuid, target_deed_id jsonb)
returns jsonb language sql stable set search_path = '' as $$
    select c.pending #> '{change,Deed}' from public.werdy_sync_changes c
    where c.owner = student and c.pending->'change' ? 'Deed'
        and c.pending #> '{change,Deed,id}' = target_deed_id
    order by c.sequence desc limit 1
$$;

-- Student updates and single student Support edits may echo the projected
-- archives in their request. Save only the change from what they saw.
create or replace function werdy_private.keep_support_starter_intent(
    student uuid, candidate jsonb, previous_projection jsonb)
returns void language plpgsql volatile set search_path = '' as $$
declare
    target_deed_id jsonb := candidate->'id';
    edit jsonb := candidate #> '{row,starter_edit}';
    archive_edit jsonb := edit->'archive';
    header jsonb := (candidate->'row') - 'starter_edit';
    old_intent jsonb;
    previous_days int8multirange;
    requested_days int8multirange;
    intended_days int8multirange;
begin
    if header->>'starter_key' is null then return; end if;
    select s.base_header into old_intent from werdy_private.cohort_starter_skips s
        where s.owner = student and s.deed_id = target_deed_id;
    if edit is not null then
        old_intent := coalesce(old_intent,
            case when pg_catalog.jsonb_typeof(previous_projection) = 'object' then previous_projection end,
            header);
        intended_days := werdy_private.starter_active_days(old_intent);
        if archive_edit ? 'archive' then
            intended_days := intended_days * pg_catalog.int8multirange(
                pg_catalog.int8range(null, (archive_edit->>'archive')::bigint));
        elsif archive_edit ? 'restore' then
            intended_days := intended_days + pg_catalog.int8multirange(
                pg_catalog.int8range((archive_edit->>'restore')::bigint, null));
        end if;
        if edit->'rename' = 'false'::jsonb then
            header := pg_catalog.jsonb_set(header, '{name}', old_intent->'name');
        end if;
        header := werdy_private.starter_header_with_days(header, intended_days);
    elsif old_intent is not null and pg_catalog.jsonb_typeof(previous_projection) = 'object' then
        previous_days := werdy_private.starter_active_days(previous_projection);
        requested_days := werdy_private.starter_active_days(header);
        intended_days := (werdy_private.starter_active_days(old_intent) - (previous_days - requested_days))
            + (requested_days - previous_days);
        if header->>'archived_from' is not null
            and header->'archived_from' is distinct from previous_projection->'archived_from' then
            intended_days := intended_days * pg_catalog.int8multirange(
                pg_catalog.int8range(null, (header->>'archived_from')::bigint));
        end if;
        header := werdy_private.starter_header_with_days(header, intended_days);
    end if;
    insert into werdy_private.cohort_starter_skips values (student, target_deed_id, header)
        on conflict (owner, deed_id) do update set base_header = excluded.base_header;
end $$;

-- Keep the raw operation's receipt. Send the effective days as a separate
-- server header, since every stream reader uses the same deed projection.
create or replace function werdy_private.publish_starter_header(student uuid, deed_body jsonb, header jsonb)
returns void language plpgsql volatile set search_path = '' as $$
declare
    target_deed_id jsonb := deed_body->'id';
    creator uuid;
    locked boolean;
    next_event bigint;
begin
    if header = (deed_body->'row') - 'starter_edit' then return; end if;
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

create or replace function werdy_private.personal_starter_days(student uuid, starter text)
returns int8multirange language sql stable set search_path = '' as $$
    select coalesce(pg_catalog.range_agg(werdy_private.starter_active_days(latest.header)), '{}'::int8multirange)
    from (
        select distinct on (c.pending #> '{change,Deed,id}') c.pending #> '{change,Deed,row}' as header
        from public.werdy_sync_changes c
        where c.owner = student and c.pending->'change' ? 'Deed'
            and pg_catalog.left(c.pending #>> '{change,Deed,id,install}', 7) <> 'cohort_'
        order by c.pending #> '{change,Deed,id}', c.sequence desc
    ) latest where latest.header->>'starter_key' = starter
$$;

-- Personal days come first. Older Support copies get the remaining days
-- first so changes to one copy can free days on another.
create or replace function werdy_private.reconcile_starter_key(student uuid, starter text)
returns void language plpgsql volatile set search_path = '' as $$
declare
    occupied int8multirange := werdy_private.personal_starter_days(student, starter);
    available int8multirange;
    copy record;
begin
    for copy in
        select s.base_header, werdy_private.latest_starter_deed(student, s.deed_id) as current_deed
        from werdy_private.cohort_starter_skips s
        where s.owner = student and s.base_header->>'starter_key' = starter
        order by (s.base_header->>'created_on')::bigint, s.deed_id
    loop
        if pg_catalog.jsonb_typeof(copy.current_deed->'row') is distinct from 'object' then continue; end if;
        available := werdy_private.starter_active_days(copy.base_header) - occupied;
        perform werdy_private.publish_starter_header(student, copy.current_deed,
            werdy_private.starter_header_with_days(copy.base_header, available));
        occupied := occupied + available;
    end loop;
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
        where s.owner = student and s.deed_id = target_deed_id and s.base_header is null)
    then
        return;
    end if;
    if candidate #>> '{row,starter_key}' is not null then
        current_header := werdy_private.latest_starter_deed(student, target_deed_id)->'row';
        if current_header is null or current_header = 'null'::jsonb then
            if batch is null then
                -- Replay includes archives. Compare the final active days.
                select o.pending #> '{change,Deed}' into candidate
                    from werdy_private.cohort_ops o where o.cohort_id = template.cohort_id
                        and o.pending #> '{change,Deed,id}' = target_deed_id
                    order by o.seq desc limit 1;
            end if;
            -- Another Support copy may be archived by a later template event.
            -- Keep both copies so projection can give each its own days.
            overlap := werdy_private.starter_active_days(candidate->'row')
                * werdy_private.personal_starter_days(student, candidate #>> '{row,starter_key}');
            if current_header is null and not pg_catalog.isempty(overlap) then
                -- A finished personal deed cannot block later days. An
                -- ongoing overlap means the student already tracks this pick.
                if pg_catalog.isempty(werdy_private.starter_active_days(candidate->'row') - overlap)
                    or exists (select 1 from pg_catalog.unnest(overlap) as span where pg_catalog.upper_inf(span))
                then
                    insert into werdy_private.cohort_starter_skips values (student, target_deed_id, null)
                        on conflict (owner, deed_id) do update set base_header = null;
                    return;
                end if;
            end if;
        end if;
        if not exists (
            select 1 from public.werdy_sync_changes c where c.owner = student
                and c.install = template.install and c.operation = template.operation
        ) then
            perform werdy_private.keep_support_starter_intent(student, op #> '{change,Deed}', null);
        elsif current_header = 'null'::jsonb then
            -- The publisher will restore the current template after replay.
            perform werdy_private.keep_support_starter_intent(student, candidate, null);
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
    if candidate #>> '{row,starter_key}' is not null then
        perform werdy_private.reconcile_starter_key(student, candidate #>> '{row,starter_key}');
    end if;
end $$;

-- An owner can add, archive or delete a personal starter while Support has
-- the stream, or after leaving. Recheck the affected Support copies.
create or replace function werdy_private.reconcile_changed_starters(student uuid, previous_sequence bigint)
returns void language plpgsql volatile set search_path = '' as $$
declare
    starter text;
begin
    for starter in
        select distinct s.base_header->>'starter_key'
        from werdy_private.cohort_starter_skips s
        where s.owner = student and s.base_header is not null and exists (
            select 1 from public.werdy_sync_changes c
            where c.owner = student and c.sequence > previous_sequence and c.pending->'change' ? 'Deed'
                and (c.pending #>> '{change,Deed,row,starter_key}' = s.base_header->>'starter_key'
                    or c.pending #> '{change,Deed,id}' = s.deed_id
                    or (c.pending #> '{change,Deed,row}' = 'null'::jsonb and exists (
                        select 1 from public.werdy_sync_changes old
                        where old.owner = student and old.pending->'change' ? 'Deed'
                            and old.pending #> '{change,Deed,id}' = c.pending #> '{change,Deed,id}'
                            and old.pending #>> '{change,Deed,row,starter_key}' = s.base_header->>'starter_key')))
        )
        order by 1
    loop
        perform werdy_private.reconcile_starter_key(student, starter);
    end loop;
end $$;

revoke all on function werdy_private.starter_active_days(jsonb),
    werdy_private.starter_overlap_days(uuid,jsonb),
    werdy_private.starter_header_with_days(jsonb,int8multirange),
    werdy_private.latest_starter_deed(uuid,jsonb),
    werdy_private.keep_support_starter_intent(uuid,jsonb,jsonb),
    werdy_private.apply_cohort_template(uuid,werdy_private.cohort_ops,jsonb),
    werdy_private.publish_starter_header(uuid,jsonb,jsonb),
    werdy_private.personal_starter_days(uuid,text),
    werdy_private.reconcile_starter_key(uuid,text),
    werdy_private.reconcile_changed_starters(uuid,bigint)
    from public, anon, authenticated;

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
begin
    perform werdy_private.cohort_batch_check(batch);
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
    if cohort is null or caller = owner_id or not werdy_private.cohort_watches(cohort, caller) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    for op in select pg_catalog.jsonb_array_elements(batch) loop
        if op->'change' ? 'DeedNote' then
            raise exception 'a deed note needs a checked save' using errcode = '42501';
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

revoke all on function werdy_private.watcher_push_with_starter_cursor(uuid,jsonb,numeric)
    from public, anon, authenticated;

create or replace function public.werdy_watcher_push(owner_id uuid, batch jsonb)
returns jsonb language sql volatile security definer set search_path = '' as $$
    select werdy_private.watcher_push_with_starter_cursor(owner_id, batch, null)
$$;

create or replace function public.werdy_watcher_edit_starter(owner_id uuid, operation jsonb, expected_cursor numeric)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
begin
    if operation #>> '{change,Deed,row,starter_key}' is null or expected_cursor is null
        or expected_cursor not between 0 and 9223372036854775807
        or expected_cursor <> pg_catalog.trunc(expected_cursor) then
        raise exception 'starter edit needs a deed and stream cursor' using errcode = '22023';
    end if;
    return werdy_private.watcher_push_with_starter_cursor(
        owner_id, pg_catalog.jsonb_build_array(operation), expected_cursor);
end $$;

revoke all on function public.werdy_watcher_edit_starter(uuid,jsonb,numeric) from public, anon, authenticated;
grant execute on function public.werdy_watcher_edit_starter(uuid,jsonb,numeric) to authenticated;
notify pgrst, 'reload schema';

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
    restored_starter text;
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
            for restored_starter in
                select distinct s.base_header->>'starter_key' from werdy_private.cohort_starter_skips s
                join werdy_private.cohort_locks l on l.owner = s.owner
                    and l.deed_install = s.deed_id->>'install'
                    and l.deed_sequence = (s.deed_id->>'sequence')::numeric
                where s.owner = owner_id and s.base_header is not null
            loop
                perform werdy_private.reconcile_starter_key(owner_id, restored_starter);
            end loop;
        end if;
    end if;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

-- Only the owner push accepts explicit edit fields. All public stream readers
-- can still read the enclosed deed row, including older clients.
create or replace function werdy_private.owner_operation_valid(op jsonb)
returns boolean language plpgsql immutable set search_path = '' as $$
declare
    edit jsonb := op #> '{change,Deed,row,starter_edit}';
    archive_edit jsonb := edit->'archive';
    deed jsonb := op #> '{change,Deed}';
    clean_op jsonb := op;
begin
    if edit is not null then
        clean_op := op #- '{change,Deed,row,starter_edit}';
    end if;
    if pg_catalog.octet_length(clean_op::text) > 16384
        or not werdy_private.sync_valid(clean_op, 'pending') then
        return false;
    end if;
    if edit is null then return true; end if;
    if not werdy_private.sync_object(edit, array['rename','archive'])
        or pg_catalog.jsonb_typeof(edit->'rename') is distinct from 'boolean'
        or pg_catalog.left(deed #>> '{id,install}', 7) is distinct from 'cohort_'
        or deed #>> '{row,starter_key}' is null then
        return false;
    end if;
    if archive_edit = '"keep"'::jsonb then return true; end if;
    if werdy_private.sync_object(archive_edit, array['archive']) then
        return werdy_private.sync_valid(archive_edit->'archive', 'day')
            and archive_edit->'archive' = deed #> '{row,archived_from}';
    end if;
    if werdy_private.sync_object(archive_edit, array['restore']) then
        if not werdy_private.sync_valid(archive_edit->'restore', 'day') then return false; end if;
        return (archive_edit->>'restore')::bigint >= (deed #>> '{row,created_on}')::bigint
            and deed #> '{row,archived_from}' = 'null'::jsonb;
    end if;
    return false;
end $$;

revoke all on function werdy_private.owner_operation_valid(jsonb) from public, anon, authenticated;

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
        replies := replies || pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
            'pending', werdy_private.cohort_pending(receipt), 'stamp', pg_catalog.jsonb_build_object(
                'received_at', receipt.received_at, 'sequence', receipt.sequence)));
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

-- Follow the same origin proof as cohort_deed_creation. The latest header
-- may be an owner edit since leaving, or a deletion with no intent to keep.
create or replace function werdy_private.backfill_support_starter_intent()
returns void language plpgsql volatile set search_path = '' as $$
declare
    affected record;
begin
    for affected in
        with seeded as (
            insert into werdy_private.cohort_starter_skips(owner, deed_id, base_header)
                select origin.owner, origin.deed_id, live.header
                from (
                    select distinct c.owner, c.pending #> '{change,Deed,id}' as deed_id
                    from public.werdy_sync_changes c
                    where c.cohort_locked is true and pg_catalog.left(c.install, 7) = 'cohort_'
                        and c.install <> 'cohort_server' and c.pending #> '{change,Deed,id}' is not null
                ) origin
                cross join lateral (
                    select c.pending #> '{change,Deed,row}' as header
                    from public.werdy_sync_changes c
                    where c.owner = origin.owner and c.pending->'change' ? 'Deed'
                        and c.pending #> '{change,Deed,id}' = origin.deed_id
                    order by c.sequence desc limit 1
                ) live
                where live.header->>'starter_key' is not null
                on conflict (owner, deed_id) do nothing
                returning owner, base_header->>'starter_key' as starter
        )
        select distinct owner, starter from seeded order by owner, starter
    loop
        perform 1 from public.werdy_sync_heads h where h.owner = affected.owner for update;
        perform werdy_private.reconcile_starter_key(affected.owner, affected.starter);
    end loop;
end $$;
revoke all on function werdy_private.backfill_support_starter_intent()
    from public, anon, authenticated;

do $$
begin
    if pg_catalog.current_setting('werdy.seed_support_starter_intent')::boolean then
        perform werdy_private.backfill_support_starter_intent();
    end if;
end $$;

commit;

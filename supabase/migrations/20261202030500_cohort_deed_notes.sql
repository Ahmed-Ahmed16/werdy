-- Support can save a deed note for one student and archive the exact version.
begin;

create index if not exists werdy_sync_deed_note_history on public.werdy_sync_changes
    (owner, (pending #> '{change,DeedNote,id}'), sequence desc)
    where pending->'change' ? 'DeedNote';

create index if not exists werdy_sync_deed_note_references on public.werdy_sync_changes
    (owner, (pending #> '{change,Deed,id}'))
    where pending #> '{change,Deed,row}' <> 'null'::jsonb;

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
    elsif kind <> 'Rule' then
        raise exception 'a watcher can not write this' using errcode = '42501';
    end if;
    if pg_catalog.left(op #>> array['change', kind, 'id', 'install'], 7) <> 'cohort_' then
        raise exception 'watcher deeds use a cohort install' using errcode = '22023';
    end if;
    return kind;
end $$;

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
        perform werdy_private.append_change(owner_id, op, caller, cohort);
    end loop;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

create or replace function public.werdy_watcher_save_deed_note(
    owner_id uuid, op jsonb, expected_cursor numeric, edit boolean)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    body jsonb := op #> '{change,DeedNote}';
    caller uuid := werdy_private.share_caller();
    current_cursor bigint;
    current_note jsonb;
    receipt jsonb;
begin
    -- The same stream lock covers the sheet read by the picker and this save.
    perform public.werdy_watcher_push(owner_id, '[]'::jsonb);
    perform werdy_private.cohort_batch_check(pg_catalog.jsonb_build_array(op));
    if body is null or edit is null or expected_cursor is null
        or expected_cursor not between 0 and 9223372036854775807
        or expected_cursor <> pg_catalog.trunc(expected_cursor) then
        raise exception 'invalid deed note save' using errcode = '22023';
    end if;
    select c.pending into receipt from public.werdy_sync_changes c where c.owner = owner_id
        and c.install = op->>'install' and c.operation = (op->>'operation')::numeric;
    if found then
        if receipt <> op then
            raise exception 'operation id reused for different change' using errcode = '22023';
        end if;
        return pg_catalog.jsonb_build_object('ok', true);
    end if;
    select h.last_sequence into current_cursor from public.werdy_sync_heads h where h.owner = owner_id;
    if coalesce(current_cursor, 0) <> expected_cursor then
        raise exception 'student records changed before save' using errcode = 'PT409';
    end if;
    select c.pending #> '{change,DeedNote,note}' into current_note
        from public.werdy_sync_changes c where c.owner = owner_id
            and c.pending->'change' ? 'DeedNote'
            and c.pending #> '{change,DeedNote,id}' = body->'id'
        order by c.sequence desc limit 1;
    if (edit and (current_note is null or current_note = 'null'::jsonb))
        or (not edit and current_note is not null) then
        raise exception 'note changed before save' using errcode = 'PT409';
    end if;
    if edit and current_note->'day' <> body #> '{note,day}' then
        raise exception 'note day can not change' using errcode = '22023';
    end if;
    -- A saved note can still name a deed that was archived or deleted later.
    if exists (
        select 1 from pg_catalog.jsonb_array_elements(body #> '{note,deeds}') as covered(deed)
        where not exists (
            select 1 from public.werdy_sync_changes c where c.owner = owner_id
                and c.pending #> '{change,Deed,id}' = covered.deed
                and c.pending #> '{change,Deed,row}' <> 'null'::jsonb
        )
    ) then
        raise exception 'note deed must belong to this student' using errcode = '42501';
    end if;
    perform werdy_private.append_change(owner_id, op, caller, null);
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

create or replace function public.werdy_watcher_archive_deed_note(owner_id uuid, expected jsonb)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    original jsonb := expected #> '{change,DeedNote}';
    prior werdy_private.archived_cohort_notes%rowtype;
    current_note jsonb;
    caller uuid := werdy_private.share_caller();
begin
    -- Reuse the watcher access check and hold the student's stream lock.
    perform public.werdy_watcher_push(owner_id, '[]'::jsonb);
    perform werdy_private.cohort_batch_check(pg_catalog.jsonb_build_array(expected));
    if original is null then
        raise exception 'deed note required' using errcode = '22023';
    end if;
    select a.* into prior from werdy_private.archived_cohort_notes a where a.owner = owner_id
        and a.install = expected->>'install' and a.operation = (expected->>'operation')::numeric;
    if found then
        if prior.original_note <> original or prior.archived_by is distinct from caller then
            raise exception 'operation id reused for different change' using errcode = '22023';
        end if;
        return pg_catalog.jsonb_build_object('ok', true);
    end if;
    select c.pending #> '{change,DeedNote}' into current_note
        from public.werdy_sync_changes c where c.owner = owner_id
            and c.pending->'change' ? 'DeedNote'
            and c.pending #> '{change,DeedNote,id}' = original->'id'
        order by c.sequence desc limit 1;
    if current_note is distinct from original then
        raise exception 'note changed before archive' using errcode = 'PT409';
    end if;
    insert into werdy_private.archived_cohort_notes(owner, install, operation, day, original_note, archived_by)
        values (owner_id, expected->>'install', (expected->>'operation')::numeric,
            (original #>> '{note,day}')::integer, original, caller);
    perform werdy_private.append_change(owner_id,
        pg_catalog.jsonb_set(expected, '{change,DeedNote,note}', 'null'::jsonb), caller, null);
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

revoke all on function public.werdy_watcher_save_deed_note(uuid,jsonb,numeric,boolean),
    public.werdy_watcher_archive_deed_note(uuid,jsonb) from public, anon, authenticated;
grant execute on function public.werdy_watcher_save_deed_note(uuid,jsonb,numeric,boolean),
    public.werdy_watcher_archive_deed_note(uuid,jsonb) to authenticated;
notify pgrst, 'reload schema';
commit;

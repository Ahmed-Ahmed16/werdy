-- A cohort write walks the students once (issue #449).
-- Before this migration werdy_cohort_push walked every student once for each
-- operation of the batch. Each walk locked the student's stream head again and
-- read the student list again, so the work to find and lock heads grew as
-- operations times students. The first walk locked every head, so every
-- student waited for the whole batch, even the last student in the list.
-- Now the push checks and logs every operation first, then walks the students
-- once. Each head is locked once, when that student's turn comes, and that
-- student gets every new operation in batch order.
-- What stays the same: every student ends with the same changes in the same
-- order, the cohort log is the same, a retried operation is still skipped,
-- and a refused batch still writes nothing. The lock order is the same as
-- before: the cohort row first, then the heads in owner order.
-- One difference: a batch with two faults, one found in the cohort log check
-- and an earlier one found while writing a student copy, now names the cohort
-- log fault. Both versions refuse the whole batch.
-- Safe to rerun: the function is replaced in place with the same signature,
-- so its grants stay.
begin;

create or replace function public.werdy_cohort_push(cohort uuid, batch jsonb)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    op jsonb;
    kind text;
    logged werdy_private.cohort_ops%rowtype;
    fresh werdy_private.cohort_ops[] := '{}';
    student uuid;
begin
    perform werdy_private.cohort_batch_check(batch);
    -- Lock order everywhere: cohort row first, then a student's head.
    perform 1 from public.werdy_cohorts c where c.id = cohort for update;
    if not found or not werdy_private.cohort_watches(cohort, caller) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    -- First check and log every operation, in batch order. These checks read
    -- only the cohort log, so they give the same answers as when each
    -- operation was copied to the students before the next was checked.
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
        fresh := fresh || logged;
    end loop;
    if pg_catalog.cardinality(fresh) = 0 then
        return pg_catalog.jsonb_build_object('ok', true);
    end if;
    -- Then copy the new operations to each student, one student at a time.
    -- A student's copies only read that student's stream, so the order across
    -- students does not change any result.
    for student in select s.owner from public.werdy_cohort_students s
        where s.cohort_id = cohort order by s.owner loop
        perform 1 from public.werdy_sync_heads h where h.owner = student for update;
        foreach logged in array fresh loop
            perform werdy_private.apply_cohort_template(student, logged, batch);
        end loop;
    end loop;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

commit;

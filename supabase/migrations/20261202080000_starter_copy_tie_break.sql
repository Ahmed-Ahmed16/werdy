-- Two Support copies of one starter can share a creation day. The copy the
-- student received first keeps the shared days, so its marks still score.
-- Before this, the tie fell to the deed id, and a watcher install id ends in
-- a random suffix, so a later copy could take the days of a marked one.
begin;

-- Personal days come first. Older Support copies get the remaining days
-- first so changes to one copy can free days on another. Copies created on
-- the same day go in the order they first reached the student's stream.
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
        order by (s.base_header->>'created_on')::bigint,
            (select pg_catalog.min(c.sequence) from public.werdy_sync_changes c
                where c.owner = student and c.pending->'change' ? 'Deed'
                    and c.pending #> '{change,Deed,id}' = s.deed_id) nulls last,
            s.deed_id
    loop
        if pg_catalog.jsonb_typeof(copy.current_deed->'row') is distinct from 'object' then continue; end if;
        available := werdy_private.starter_active_days(copy.base_header) - occupied;
        perform werdy_private.publish_starter_header(student, copy.current_deed,
            werdy_private.starter_header_with_days(copy.base_header, available));
        occupied := occupied + available;
    end loop;
end $$;
revoke all on function werdy_private.reconcile_starter_key(uuid,text) from public, anon, authenticated;

-- Repair students who already hold two copies of one starter from the same
-- day. Reconciling is a no op when the projection is already right, so a
-- rerun writes nothing.
do $$
declare
    affected record;
begin
    for affected in
        select s.owner, s.base_header->>'starter_key' as starter
        from werdy_private.cohort_starter_skips s
        where s.base_header is not null
        group by s.owner, s.base_header->>'starter_key', s.base_header->>'created_on'
        having pg_catalog.count(*) > 1
        order by s.owner
    loop
        perform 1 from public.werdy_sync_heads h where h.owner = affected.owner for update;
        perform werdy_private.reconcile_starter_key(affected.owner, affected.starter);
    end loop;
end $$;

commit;

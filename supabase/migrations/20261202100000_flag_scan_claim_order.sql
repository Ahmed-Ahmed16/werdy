-- Follow up to 20261202090000 (PR #269 review). The claim returns students
-- in the order it picked them. Before this the final aggregate had no order,
-- and a join could put a released student behind a heavy restore again.
--
-- A released student also keeps the priority it had before the claim,
-- instead of dropping to 0 where the tie went by owner. With owners a < b < c
-- and costly restores for a and b, that tie made a and b take turns forever
-- and c was never reached. Now a student that ran moves behind the ones that
-- waited, so every student is reached in turn.
begin;

-- The pick time a student had before its current claim.
alter table werdy_private.flag_scan_progress
    add column if not exists prior_picked_at bigint;

create or replace function public.werdy_flag_scan_claim(max_rows integer)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    settings jsonb := werdy_private.cohort_flag_settings();
    now_ms bigint := (settings->>'now_ms')::bigint;
    scans jsonb;
begin
    if max_rows is null or max_rows not between 1 and 20 then
        raise exception 'invalid flag scan limit' using errcode = '22023';
    end if;
    with picked as materialized (
        select s.owner, s.cohort_id, p.first_day, p.boundaries,
            coalesce(f.picked_at, 0) as prev_picked
        from public.werdy_cohort_students s
        join werdy_private.day_boundary_plans p on p.owner = s.owner
        left join werdy_private.flag_scan_progress f on f.owner = s.owner
        where coalesce(f.picked_at, 0) < now_ms - 45000 and p.boundaries <> '[]'::jsonb
        order by coalesce(f.picked_at, 0), s.owner
        limit max_rows for update of s skip locked
    ), claimed as (
        insert into werdy_private.flag_scan_progress as f(owner, picked_at, lease)
            select owner, now_ms, pg_catalog.gen_random_uuid() from picked
            on conflict (owner) do update set prior_picked_at = f.picked_at,
                picked_at = excluded.picked_at, lease = excluded.lease
            returning owner, lease
    )
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'owner', p.owner, 'cohort', p.cohort_id, 'lease', c.lease,
        'head', coalesce(h.last_sequence, 0)::text,
        'plan_hash', pg_catalog.md5(pg_catalog.jsonb_build_array(
            p.first_day, p.boundaries, settings - 'now_ms')::text),
        'input', settings || pg_catalog.jsonb_build_object(
            'plan', pg_catalog.jsonb_build_object('first_day', p.first_day, 'boundaries', p.boundaries))
        ) order by p.prev_picked, p.owner), '[]'::jsonb) into scans
    from picked p join claimed c on p.owner = c.owner
    left join public.werdy_sync_heads h on h.owner = p.owner;
    return scans;
end $$;

-- A student the worker skipped before reading anything goes back to the
-- priority it had before this claim. The new lease shuts out the skipped one.
create or replace function public.werdy_flag_scan_release(student uuid, scan_lease uuid)
returns boolean language plpgsql volatile security definer set search_path = '' as $$
begin
    update werdy_private.flag_scan_progress f
        set picked_at = coalesce(f.prior_picked_at, 0), lease = pg_catalog.gen_random_uuid()
        where f.owner = student and f.lease = scan_lease;
    return found;
end $$;

-- Same grants as before; create or replace keeps them, and these lines make
-- a rerun on a fresh function safe too.
revoke all on function public.werdy_flag_scan_claim(integer),
    public.werdy_flag_scan_release(uuid,uuid)
    from public, anon, authenticated;
grant execute on function public.werdy_flag_scan_claim(integer),
    public.werdy_flag_scan_release(uuid,uuid)
    to service_role;

notify pgrst, 'reload schema';
commit;

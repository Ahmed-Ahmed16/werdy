-- A student leaves their cohort (#300).
-- Apply as database owner after 20261203010000_request_send_role.sql. Safe to rerun.
--
-- The owner decided on 2026-12-01 that leaving also ends the access of every
-- mentor of that cohort: their shares with the student and any waiting
-- requests that would let them read the student again go. A follower outside
-- the cohort keeps theirs, and so does an invitation to another cohort.
-- Removing the student from the cohort works as in
-- werdy_private.cohort_set_student_as with no new cohort: current deed copies
-- are published and the cohort locks go.
begin;

create or replace function public.werdy_cohort_leave(cohort uuid)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    current_cohort uuid;
    observed uuid;
    caller_email text;
    mentor record;
begin
    select s.cohort_id into current_cohort from public.werdy_cohort_students s where s.owner = caller;
    if current_cohort is null then
        return pg_catalog.jsonb_build_object('ok', true);
    end if;
    if current_cohort is distinct from cohort then
        raise exception 'cohort membership changed' using errcode = '40001';
    end if;
    -- The cohort, then the caller's head, then each pair: the order used by
    -- cohort_set_student_as and werdy_share_revoke.
    perform 1 from public.werdy_cohorts c where c.id = current_cohort for update;
    insert into public.werdy_sync_heads(owner) values (caller) on conflict do nothing;
    perform 1 from public.werdy_sync_heads h where h.owner = caller for update;
    -- A mentor may have removed the student meanwhile: the mentors' access
    -- still ends below. A move to another cohort is a retry.
    select s.cohort_id into observed from public.werdy_cohort_students s where s.owner = caller;
    if observed is not null and observed <> current_cohort then
        raise exception 'cohort membership changed' using errcode = '40001';
    end if;
    if observed is not null then
        perform werdy_private.publish_cohort_deed_state(caller, false);
        delete from werdy_private.cohort_locks l where l.owner = caller;
        delete from public.werdy_cohort_students s where s.owner = caller;
    end if;
    select u.email into caller_email from auth.users u where u.id = caller;
    -- Pair locks in key order, so two leaves never wait on each other.
    for mentor in
        select w.watcher, u.email from public.werdy_cohort_watchers w
        join auth.users u on u.id = w.watcher
        where w.cohort_id = current_cohort and w.watcher <> caller
        order by werdy_private.watch_pair_key(caller_email, u.email)
    loop
        perform werdy_private.watch_pair_lock(caller_email, mentor.email);
        delete from public.werdy_shares s where s.owner = caller and s.watcher = mentor.watcher;
        -- Only requests that would let this mentor read the student again,
        -- as in werdy_share_revoke. An invitation to another cohort, a co
        -- mentor request and the student's own follow of the mentor stay.
        delete from werdy_private.watch_requests r
            where (r.sender = caller and r.direction = 'watch_me'
                and r.receiver_email = pg_catalog.lower(mentor.email))
            or (r.sender = mentor.watcher and r.direction = 'watch_them'
                and r.receiver_email = pg_catalog.lower(caller_email)
                and (r.role is null or r.role = 'view'
                    or (r.role = 'student' and r.cohort_id = current_cohort)));
    end loop;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

revoke all on function public.werdy_cohort_leave(uuid) from public, anon, authenticated;
grant execute on function public.werdy_cohort_leave(uuid) to authenticated;

commit;
notify pgrst, 'reload schema';

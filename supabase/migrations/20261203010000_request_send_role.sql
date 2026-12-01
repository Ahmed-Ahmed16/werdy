-- A crossing email request must not answer a request that carries a role.
-- Apply as database owner after 20261203000000_personal_codes.sql. Safe to rerun.
--
-- werdy_request_send turns two crossing email requests into one share. A
-- request made with a personal code carries the sender's role (student or
-- co mentor of a cohort); only its receiver may answer it, through
-- werdy_request_answer. The body below is the one from
-- 20261201000000_cohorts.sql, unchanged except that the crossing request
-- must have no role.
begin;

create or replace function public.werdy_request_send(
    email text, direction text, cohort_consent boolean)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    now_ms bigint := public.werdy_sync_server_time();
    normalized text := pg_catalog.lower(pg_catalog.btrim(email));
    own_email text;
    crossing werdy_private.watch_requests%rowtype;
    consented boolean := coalesce($3, false);
begin
    if direction is null or direction not in ('watch_me', 'watch_them') or normalized is null
        or pg_catalog.length(normalized) not between 3 and 254
        or normalized !~ '^[^@[:space:]]+@[^@[:space:]]+$' then
        raise exception 'invalid watch request' using errcode = '22023';
    end if;
    -- Reuse the owner head lock, as share codes do, to serialize sends for this sender.
    insert into public.werdy_sync_heads(owner) values(caller) on conflict do nothing;
    perform 1 from public.werdy_sync_heads h where h.owner = caller for update;
    select pg_catalog.lower(u.email) into own_email from auth.users u where u.id = caller;
    if normalized = own_email then
        raise exception 'cannot request own email' using errcode = '22023';
    end if;
    -- Sends, revoke and leave for the same two people take this lock, so a
    -- crossing send and a revoke cannot interleave.
    perform werdy_private.watch_pair_lock(own_email, normalized);
    if exists(select 1 from public.werdy_shares s join auth.users u
        on u.id = case when direction = 'watch_me' then s.watcher else s.owner end
        where (s.cohort_consent or not consented) and pg_catalog.lower(u.email) = normalized
        and case when direction = 'watch_me' then s.owner = caller else s.watcher = caller end) then
        raise exception 'share already exists' using errcode = '22023';
    end if;
    delete from werdy_private.watch_requests r where r.expires_at <= now_ms;
    select r.* into crossing from werdy_private.watch_requests r join auth.users u on u.id = r.sender
        where pg_catalog.lower(u.email) = normalized and r.receiver_email = own_email
        and r.direction <> $2 and r.expires_at > now_ms and r.role is null
        order by r.created_at, r.id limit 1 for update of r;
    if crossing.id is not null then
        insert into public.werdy_shares(owner, watcher, created_at, cohort_consent)
            values(case when direction = 'watch_me' then caller else crossing.sender end,
                case when direction = 'watch_me' then crossing.sender else caller end, now_ms,
                consented and crossing.cohort_consent)
            on conflict (owner, watcher) do update set cohort_consent = true
                where excluded.cohort_consent;
        delete from werdy_private.watch_requests r where r.id = crossing.id;
    else
        if exists(select 1 from werdy_private.watch_requests r
            where r.sender = caller and r.receiver_email = normalized and r.direction = $2) then
            raise exception 'watch request already waiting' using errcode = '22023';
        end if;
        if (select pg_catalog.count(*) from werdy_private.watch_requests r
            where r.sender = caller and r.expires_at > now_ms) >= 5 then
            raise exception 'watch request limit reached' using errcode = 'P0001';
        end if;
        insert into werdy_private.watch_requests(sender, receiver_email, direction, created_at, expires_at,
            cohort_consent)
            values(caller, normalized, direction, now_ms, now_ms + 2592000000, consented)
            on conflict do nothing;
        if not found then raise exception 'watch request already waiting' using errcode = '22023'; end if;
    end if;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

commit;
notify pgrst, 'reload schema';

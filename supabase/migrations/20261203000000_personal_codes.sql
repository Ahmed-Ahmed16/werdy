-- One personal code per person, and requests that carry the follower's
-- choice (settings redesign, 2026-12-01). Apply as database owner after every
-- earlier migration. Safe to rerun.
--
-- * Each person has one code: ten base32 characters that stay the same until
--   werdy_code_renew. A code only sends a request; nothing is shared before
--   the code owner accepts. Codes are stored as plain text, unlike the old
--   share codes, because a code no longer grants access by itself and the
--   owner must be able to see it again.
-- * The person who will follow chooses: view only, student of a cohort they
--   run, or co mentor of a cohort they run. The code owner only accepts or
--   declines (werdy_request_answer); a mentor stays in control of the cohort.
-- * An email invite to follow me (direction watch_me) leaves the choice to
--   the follower, who makes it on accept.
-- * Every unused old share code and cohort invite code is dropped. Links that
--   already exist stay. The old functions stay for older clients.
begin;

create table if not exists werdy_private.personal_codes (
    owner uuid primary key references auth.users(id) on delete cascade,
    code text not null unique check (code ~ '^[A-HJ-NP-Z2-9]{10}$'),
    created_at bigint not null
);
alter table werdy_private.personal_codes enable row level security;
revoke all on werdy_private.personal_codes from public, anon, authenticated;

alter table werdy_private.watch_requests add column if not exists role text
    check (role in ('view', 'student', 'co_mentor'));
alter table werdy_private.watch_requests add column if not exists cohort_id uuid
    references public.werdy_cohorts(id) on delete cascade;

-- Old codes go, so old and new codes never meet. Existing links stay.
delete from werdy_private.share_codes;
delete from werdy_private.cohort_invites;

-- Ten unbiased base32 characters from built in randomness, as share codes.
create or replace function werdy_private.personal_code_new()
returns text language plpgsql volatile set search_path = '' as $$
declare
    alphabet constant text := 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';
    entropy bytea := pg_catalog.sha256(pg_catalog.convert_to(pg_catalog.gen_random_uuid()::text, 'UTF8'));
    code text := '';
    i integer;
begin
    for i in 0..9 loop
        code := code || pg_catalog.substr(alphabet, (pg_catalog.get_byte(entropy, i) & 31) + 1, 1);
    end loop;
    return code;
end $$;

-- Gives a person a new code. The caller holds that person's head lock and
-- has removed any old code. Only a clash on the code itself retries; a person
-- who still has a code is an error, not an endless loop.
create or replace function werdy_private.personal_code_issue(who uuid)
returns text language plpgsql volatile security definer set search_path = '' as $$
declare fresh text;
begin
    loop
        fresh := werdy_private.personal_code_new();
        insert into werdy_private.personal_codes as p(owner, code, created_at)
            values (who, fresh, public.werdy_sync_server_time())
            on conflict (code) do nothing;
        exit when found;
    end loop;
    return fresh;
end $$;

create or replace function public.werdy_code_mine()
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    mine text;
begin
    insert into public.werdy_sync_heads(owner) values (caller) on conflict do nothing;
    perform 1 from public.werdy_sync_heads h where h.owner = caller for update;
    select p.code into mine from werdy_private.personal_codes p where p.owner = caller;
    if mine is null then
        mine := werdy_private.personal_code_issue(caller);
    end if;
    return pg_catalog.jsonb_build_object('code', mine);
end $$;

-- A new code retires the old one at once. Links that exist stay.
create or replace function public.werdy_code_renew()
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare caller uuid := werdy_private.share_caller();
begin
    insert into public.werdy_sync_heads(owner) values (caller) on conflict do nothing;
    perform 1 from public.werdy_sync_heads h where h.owner = caller for update;
    delete from werdy_private.personal_codes p where p.owner = caller;
    return pg_catalog.jsonb_build_object('code', werdy_private.personal_code_issue(caller));
end $$;

-- Sends a request to the owner of a code. The caller is the one who will
-- follow, and chooses the role. A wrong code returns ok false and counts
-- toward the same hourly limit as old share codes (10 wrong tries).
create or replace function public.werdy_code_request(code text, role text, cohort uuid)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    now_ms bigint := public.werdy_sync_server_time();
    attempts werdy_private.share_attempts%rowtype;
    normalized text;
    target uuid;
    target_email text;
    own_email text;
begin
    if role is null or role not in ('view', 'student', 'co_mentor')
        or (role = 'view') <> (cohort is null) then
        raise exception 'invalid code request' using errcode = '22023';
    end if;
    if role <> 'view' and (not exists (select 1 from public.werdy_cohorts c where c.id = cohort)
        or not werdy_private.cohort_watches(cohort, caller)) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    insert into werdy_private.share_attempts values (caller, now_ms, 0) on conflict do nothing;
    select a.* into strict attempts from werdy_private.share_attempts a where a.watcher = caller for update;
    if now_ms >= attempts.window_start + 3600000 then
        update werdy_private.share_attempts a set window_start = now_ms, failures = 0 where a.watcher = caller;
        attempts.failures := 0;
    end if;
    if attempts.failures >= 10 then return pg_catalog.jsonb_build_object('ok', false); end if;
    if code is not null and pg_catalog.octet_length(code) <= 32 then
        normalized := pg_catalog.upper(pg_catalog.replace(pg_catalog.replace(code, ' ', ''), '-', ''));
        select p.owner into target from werdy_private.personal_codes p where p.code = normalized;
    end if;
    if target is null or target = caller then
        -- Return normally so failed attempts persist. SQL exceptions undo counters.
        update werdy_private.share_attempts a set failures = a.failures + 1 where a.watcher = caller;
        return pg_catalog.jsonb_build_object('ok', false);
    end if;
    -- The same lock order as werdy_request_send: the caller's head, then the pair.
    insert into public.werdy_sync_heads(owner) values (caller) on conflict do nothing;
    perform 1 from public.werdy_sync_heads h where h.owner = caller for update;
    select pg_catalog.lower(u.email) into own_email from auth.users u where u.id = caller;
    select pg_catalog.lower(u.email) into target_email from auth.users u where u.id = target;
    perform werdy_private.watch_pair_lock(own_email, target_email);
    if role = 'view' and exists (select 1 from public.werdy_shares s
        where s.owner = target and s.watcher = caller) then
        raise exception 'share already exists' using errcode = '22023';
    end if;
    if role = 'student' and exists (select 1 from public.werdy_cohort_students s
        where s.owner = target and s.cohort_id = cohort) then
        raise exception 'already a student of this cohort' using errcode = '22023';
    end if;
    if role = 'co_mentor' and werdy_private.cohort_watches(cohort, target) then
        raise exception 'already a mentor of this cohort' using errcode = '22023';
    end if;
    delete from werdy_private.watch_requests r where r.expires_at <= now_ms;
    if exists (select 1 from werdy_private.watch_requests r
        where r.sender = caller and r.receiver_email = target_email and r.direction = 'watch_them') then
        raise exception 'watch request already waiting' using errcode = '22023';
    end if;
    if (select pg_catalog.count(*) from werdy_private.watch_requests r
        where r.sender = caller and r.expires_at > now_ms) >= 5 then
        raise exception 'watch request limit reached' using errcode = 'P0001';
    end if;
    insert into werdy_private.watch_requests(sender, receiver_email, direction, created_at, expires_at,
        cohort_consent, role, cohort_id)
        values (caller, target_email, 'watch_them', now_ms, now_ms + 2592000000,
            role = 'student', role, cohort);
    return pg_catalog.jsonb_build_object('ok', true);
end $$;


-- The placement logic of werdy_cohort_set_student, with the acting mentor
-- passed in, so an accepted student request can place the student. The body
-- is the one from 20261202060000_cohort_starter_skips.sql, unchanged except
-- for where the caller comes from.
create or replace function werdy_private.cohort_set_student_as(
    acting_mentor uuid, owner_id uuid, cohort uuid, only_if_unassigned boolean)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := acting_mentor;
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

create or replace function public.werdy_cohort_set_student(owner_id uuid, cohort uuid, only_if_unassigned boolean default false)
returns jsonb language sql volatile security definer set search_path = '' as $$
    select werdy_private.cohort_set_student_as(werdy_private.share_caller(), owner_id, cohort, only_if_unassigned)
$$;

-- Unchanged from 20261201000000_cohorts.sql, except that a request which
-- carries a role is answered by werdy_request_answer.
create or replace function public.werdy_request_accept(
    request_id uuid, cohort_consent boolean)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    now_ms bigint := public.werdy_sync_server_time();
    request werdy_private.watch_requests%rowtype;
    owner_id uuid;
    sender_id uuid;
begin
    select case when r.direction = 'watch_me' then r.sender else caller end, r.sender into owner_id, sender_id
        from werdy_private.watch_requests r join auth.users u on u.id = caller
        where r.id = request_id and r.receiver_email = pg_catalog.lower(u.email);
    if owner_id is null then return pg_catalog.jsonb_build_object('ok', false); end if;
    -- A request that carries the follower's choice is answered by its own
    -- rules, so an older client can not turn a co mentor request into a share.
    if exists (select 1 from werdy_private.watch_requests r where r.id = request_id and r.role is not null) then
        return public.werdy_request_answer(request_id, null, null);
    end if;
    -- Lock order, the same everywhere: one head lock, then the pair lock, then
    -- request rows. So accept cannot interleave or deadlock with revoke,
    -- leave or a crossing send for the same two people.
    insert into public.werdy_sync_heads(owner) values(owner_id) on conflict do nothing;
    perform 1 from public.werdy_sync_heads h where h.owner = owner_id for update;
    perform werdy_private.watch_pair_lock(
        (select u.email from auth.users u where u.id = caller),
        (select u.email from auth.users u where u.id = sender_id));
    delete from werdy_private.watch_requests r where r.expires_at <= now_ms;
    select r.* into request from werdy_private.watch_requests r join auth.users u on u.id = caller
        where r.id = request_id and r.receiver_email = pg_catalog.lower(u.email)
        and r.expires_at > now_ms for update of r;
    if request.id is null then
        return pg_catalog.jsonb_build_object('ok', false);
    end if;
    insert into public.werdy_shares(owner, watcher, created_at, cohort_consent)
        values(case when request.direction = 'watch_me' then request.sender else caller end,
            case when request.direction = 'watch_me' then caller else request.sender end, now_ms,
            coalesce($2, false) and request.cohort_consent)
        on conflict (owner, watcher) do update set cohort_consent = true
            where excluded.cohort_consent;
    delete from werdy_private.watch_requests r where r.id = request.id;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

-- Answers a request the caller received. When the request carries a role, the
-- sender chose it and the arguments are ignored. An email invite to follow me
-- (watch_me) without a role lets the caller, who will follow, choose view or
-- student of a cohort the caller runs. An older request without a role keeps
-- its old meaning.
create or replace function public.werdy_request_answer(request_id uuid, role text, cohort uuid)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    now_ms bigint := public.werdy_sync_server_time();
    request werdy_private.watch_requests%rowtype;
    chosen text := role;
    chosen_cohort uuid := cohort;
    owner_id uuid;
    watcher_id uuid;
    current_cohort uuid;
begin
    select r.* into request from werdy_private.watch_requests r join auth.users u on u.id = caller
        where r.id = request_id and r.receiver_email = pg_catalog.lower(u.email) and r.expires_at > now_ms;
    if request.id is null then return pg_catalog.jsonb_build_object('ok', false); end if;
    if request.role is null and request.direction = 'watch_them' then
        return public.werdy_request_accept(request_id, request.cohort_consent);
    end if;
    if request.role is not null then
        chosen := request.role;
        chosen_cohort := request.cohort_id;
    elsif chosen is null then
        chosen := 'view';
    end if;
    if chosen not in ('view', 'student', 'co_mentor') or (chosen = 'view') <> (chosen_cohort is null)
        or (request.role is null and chosen = 'co_mentor') then
        raise exception 'invalid answer' using errcode = '22023';
    end if;
    owner_id := case when request.direction = 'watch_me' then request.sender else caller end;
    watcher_id := case when request.direction = 'watch_me' then caller else request.sender end;
    -- The mentor must still run the cohort. For an email invite that is the caller.
    if chosen <> 'view' and not werdy_private.cohort_watches(chosen_cohort,
        case when chosen = 'co_mentor' then request.sender else watcher_id end) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    -- Lock order as werdy_cohort_set_student: cohorts by id, then the owner's
    -- head, then the pair, then the request row.
    if chosen = 'student' then
        select s.cohort_id into current_cohort from public.werdy_cohort_students s where s.owner = owner_id;
        perform 1 from public.werdy_cohorts c
            where c.id in (chosen_cohort, current_cohort) order by c.id for update;
    elsif chosen = 'co_mentor' then
        perform 1 from public.werdy_cohorts c where c.id = chosen_cohort for update;
    end if;
    insert into public.werdy_sync_heads(owner) values (owner_id) on conflict do nothing;
    perform 1 from public.werdy_sync_heads h where h.owner = owner_id for update;
    perform werdy_private.watch_pair_lock(
        (select u.email from auth.users u where u.id = caller),
        (select u.email from auth.users u where u.id = request.sender));
    perform 1 from werdy_private.watch_requests r where r.id = request.id for update;
    if not found then return pg_catalog.jsonb_build_object('ok', false); end if;
    if chosen = 'co_mentor' then
        insert into public.werdy_cohort_watchers(cohort_id, watcher) values (chosen_cohort, caller)
            on conflict do nothing;
    else
        insert into public.werdy_shares(owner, watcher, created_at, cohort_consent)
            values (owner_id, watcher_id, now_ms, chosen = 'student')
            on conflict (owner, watcher) do update set cohort_consent = true
                where excluded.cohort_consent;
        if chosen = 'student' then
            perform werdy_private.cohort_set_student_as(watcher_id, owner_id, chosen_cohort, true);
        end if;
    end if;
    delete from werdy_private.watch_requests r where r.id = request.id;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

create or replace function public.werdy_request_incoming_with_consent()
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    now_ms bigint := public.werdy_sync_server_time();
    result jsonb;
begin
    delete from werdy_private.watch_requests r where r.expires_at <= now_ms;
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'id', r.id, 'email', sender.email, 'direction', r.direction, 'created_at', r.created_at,
        'cohort_consent', r.cohort_consent, 'role', r.role, 'cohort_id', r.cohort_id, 'cohort_name', c.name)
        order by r.created_at, r.id), '[]'::jsonb) into result
        from werdy_private.watch_requests r join auth.users sender on sender.id = r.sender
        join auth.users receiver on receiver.id = caller
        left join public.werdy_cohorts c on c.id = r.cohort_id
        where r.receiver_email = pg_catalog.lower(receiver.email);
    return result;
end $$;

create or replace function public.werdy_request_outgoing()
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    now_ms bigint := public.werdy_sync_server_time();
    result jsonb;
begin
    delete from werdy_private.watch_requests r where r.expires_at <= now_ms;
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'id', r.id, 'email', r.receiver_email, 'direction', r.direction,
        'created_at', r.created_at, 'expires_at', r.expires_at,
        'role', r.role, 'cohort_id', r.cohort_id, 'cohort_name', c.name)
        order by r.created_at, r.id), '[]'::jsonb) into result
        from werdy_private.watch_requests r left join public.werdy_cohorts c on c.id = r.cohort_id
        where r.sender = caller;
    return result;
end $$;

revoke all on function werdy_private.personal_code_new(), werdy_private.personal_code_issue(uuid),
    werdy_private.cohort_set_student_as(uuid,uuid,uuid,boolean) from public, anon, authenticated;
revoke all on function public.werdy_code_mine(), public.werdy_code_renew(),
    public.werdy_code_request(text,text,uuid), public.werdy_request_answer(uuid,text,uuid)
    from public, anon, authenticated;
grant execute on function public.werdy_code_mine(), public.werdy_code_renew(),
    public.werdy_code_request(text,text,uuid), public.werdy_request_answer(uuid,text,uuid)
    to authenticated;

commit;
notify pgrst, 'reload schema';

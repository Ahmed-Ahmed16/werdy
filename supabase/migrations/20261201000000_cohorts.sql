-- Cohorts (decision 0053, spec #222, tickets #232, #233, #234, #242).
-- Apply after every earlier migration, as the database owner. Safe to rerun:
-- tables use "if not exists", functions use "create or replace", settings
-- use "on conflict do nothing", triggers and grants are repeated.
--
-- Plain words. Deeds, rules, marks and notes live in each person's change
-- stream (werdy_sync_changes), not in tables, so "row level security" here is
-- the same as for sharing: no client table access, only the functions below,
-- each of which checks auth.uid() itself.
--   * A cohort watcher (Support) reads every student's stream, writes deeds,
--     rules and notes into it, never marks, never a delete.
--   * A deed or rule a watcher wrote is "locked": the student's push refuses it.
--   * A cohort deed is written once to the cohort log and copied into every
--     student's stream, and into the stream of any student who joins later.
begin;

create schema if not exists werdy_private;
revoke all on schema werdy_private from public, anon, authenticated;

-- Settings as data (0024). The code falls back to the value in the second
-- argument of cohort_setting when a row is missing, so a deleted row never
-- breaks a write.
create table if not exists werdy_private.cohort_settings (
    key text primary key check (pg_catalog.octet_length(key) between 1 and 64),
    value integer not null check (value >= 0)
);
insert into werdy_private.cohort_settings(key, value) values
    ('cohort_watcher_limit', 3),
    ('under_logged_percent', 50),
    ('flag_run_days', 2),
    ('boundary_days_ahead', 7)
    on conflict (key) do nothing;

create table if not exists public.werdy_cohorts (
    id uuid primary key default pg_catalog.gen_random_uuid(),
    name text not null check (name = pg_catalog.btrim(name) and pg_catalog.char_length(name) between 1 and 80),
    created_at bigint not null default pg_catalog.floor(extract(epoch from pg_catalog.now()) * 1000)::bigint
);
create unique index if not exists werdy_cohorts_name on public.werdy_cohorts (pg_catalog.lower(name));

create table if not exists public.werdy_cohort_watchers (
    cohort_id uuid not null references public.werdy_cohorts(id) on delete cascade,
    watcher uuid not null references auth.users(id) on delete cascade,
    created_at bigint not null default pg_catalog.floor(extract(epoch from pg_catalog.now()) * 1000)::bigint,
    primary key (cohort_id, watcher)
);
create index if not exists werdy_cohort_watchers_watcher on public.werdy_cohort_watchers(watcher);

-- One row per student, so a student is in at most one cohort.
create table if not exists public.werdy_cohort_students (
    owner uuid primary key references auth.users(id) on delete cascade,
    cohort_id uuid not null references public.werdy_cohorts(id) on delete cascade,
    set_by uuid references auth.users(id) on delete set null,
    created_at bigint not null default pg_catalog.floor(extract(epoch from pg_catalog.now()) * 1000)::bigint
);
create index if not exists werdy_cohort_students_cohort on public.werdy_cohort_students(cohort_id);

-- Deeds and rules a watcher wrote, locked for the student. added_by records who.
create table if not exists werdy_private.cohort_locks (
    owner uuid not null references auth.users(id) on delete cascade,
    deed_install text not null,
    deed_sequence numeric(20,0) not null,
    added_by uuid references auth.users(id) on delete set null,
    cohort_id uuid references public.werdy_cohorts(id) on delete set null,
    primary key (owner, deed_install, deed_sequence)
);

-- Everything written for a whole cohort, in order. A student who joins later
-- gets this log replayed into their stream.
create table if not exists werdy_private.cohort_ops (
    cohort_id uuid not null references public.werdy_cohorts(id) on delete cascade,
    seq bigint generated always as identity,
    install text not null check (install ~ '^[A-Za-z0-9_]{1,128}$'),
    operation numeric(20,0) not null check (operation between 1 and 18446744073709551615),
    pending jsonb not null,
    primary key (cohort_id, seq),
    unique (cohort_id, install, operation)
);

alter table werdy_private.cohort_ops add column if not exists added_by uuid
    references auth.users(id) on delete set null;
alter table public.werdy_sync_changes add column if not exists cohort_added_by uuid;
alter table public.werdy_sync_changes add column if not exists cohort_locked boolean;

alter table werdy_private.cohort_settings enable row level security;
alter table public.werdy_cohorts enable row level security;
alter table public.werdy_cohort_watchers enable row level security;
alter table public.werdy_cohort_students enable row level security;
alter table werdy_private.cohort_locks enable row level security;
alter table werdy_private.cohort_ops enable row level security;
revoke all on werdy_private.cohort_settings, public.werdy_cohorts, public.werdy_cohort_watchers,
    public.werdy_cohort_students, werdy_private.cohort_locks, werdy_private.cohort_ops
    from public, anon, authenticated;

create or replace function werdy_private.cohort_setting(setting_key text, fallback integer)
returns integer language sql stable security definer set search_path = '' as $$
    select coalesce((select s.value from werdy_private.cohort_settings s where s.key = setting_key), fallback)
$$;

-- A fourth watcher is refused, whoever inserts the row. The cohort row lock
-- makes two appointments at once count one after the other.
create or replace function werdy_private.cohort_watcher_limit_check()
returns trigger language plpgsql security definer set search_path = '' as $$
begin
    perform 1 from public.werdy_cohorts c where c.id = new.cohort_id for update;
    if (select pg_catalog.count(*) from public.werdy_cohort_watchers w where w.cohort_id = new.cohort_id)
        >= werdy_private.cohort_setting('cohort_watcher_limit', 3) then
        raise exception 'cohort watcher limit reached' using errcode = 'P0001';
    end if;
    return new;
end $$;
drop trigger if exists werdy_cohort_watcher_limit on public.werdy_cohort_watchers;
create trigger werdy_cohort_watcher_limit before insert on public.werdy_cohort_watchers
    for each row execute function werdy_private.cohort_watcher_limit_check();

-- Does the caller watch this cohort?
create or replace function werdy_private.cohort_watches(cohort uuid, who uuid)
returns boolean language sql stable security definer set search_path = '' as $$
    select exists (select 1 from public.werdy_cohort_watchers w where w.cohort_id = cohort and w.watcher = who)
$$;

-- Puts one change at the end of an owner's stream. The same (install,
-- operation) with the same body is a retry and does nothing. A different body
-- is refused, as in werdy_sync_push.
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
            (op->>'operation')::numeric, op, case when locked is not null then creator end, locked);
    update public.werdy_sync_heads h set last_sequence = head.last_sequence,
        last_received_at = head.last_received_at where h.owner = owner_id;
end $$;

-- Checks one watcher operation and returns its kind. A watcher writes Deed
-- (never a null row, which is a hard delete), Rule and Note (never a null
-- note). Marks, settings and chosen sets are refused. Cohort installs only, and
-- deed ids under a cohort install only, so a watcher can not touch a deed the
-- student added.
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
    elsif kind = 'Note' then
        if op #> '{change,Note,note}' = 'null'::jsonb then
            raise exception 'a watcher can not delete a note' using errcode = '42501';
        end if;
    elsif kind <> 'Rule' then
        raise exception 'a watcher can not write this' using errcode = '42501';
    end if;
    if kind in ('Deed', 'Rule')
        and pg_catalog.left(op #>> array['change', kind, 'id', 'install'], 7) <> 'cohort_' then
        raise exception 'watcher deeds use a cohort install' using errcode = '22023';
    end if;
    return kind;
end $$;

create or replace function werdy_private.lock_deed(owner_id uuid, op jsonb, kind text, who uuid, cohort uuid)
returns void language sql volatile security definer set search_path = '' as $$
    insert into werdy_private.cohort_locks(owner, deed_install, deed_sequence, added_by, cohort_id)
    select owner_id, op #>> array['change', kind, 'id', 'install'],
        (op #>> array['change', kind, 'id', 'sequence'])::numeric, who, cohort
    where kind in ('Deed', 'Rule')
    on conflict (owner, deed_install, deed_sequence) do nothing
$$;

create or replace function werdy_private.cohort_batch_check(batch jsonb)
returns void language plpgsql immutable set search_path = '' as $$
declare op jsonb;
begin
    if batch is null or pg_catalog.jsonb_typeof(batch) <> 'array' then
        raise exception 'batch must be an array' using errcode = '22023';
    end if;
    if pg_catalog.jsonb_array_length(batch) > 256 or pg_catalog.octet_length(batch::text) > 524288 then
        raise exception 'batch exceeds watcher limits' using errcode = '22023';
    end if;
    for op in select pg_catalog.jsonb_array_elements(batch) loop
        if pg_catalog.octet_length(op::text) > 16384 then
            raise exception 'invalid sync operation' using errcode = '22023';
        end if;
        perform werdy_private.watcher_op_kind(op);
    end loop;
end $$;

alter table public.werdy_shares add column if not exists cohort_consent boolean not null default false;
alter table werdy_private.watch_requests add column if not exists cohort_consent boolean not null default false;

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
        and r.direction <> $2 and r.expires_at > now_ms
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

-- Calls from older clients keep the original read only contract.
-- The overloads use distinct argument sets for PostgREST.
create or replace function public.werdy_request_send(email text, direction text)
returns jsonb language sql volatile security definer set search_path = '' as $$
    select public.werdy_request_send(email, direction, false)
$$;

create or replace function public.werdy_request_accept(request_id uuid)
returns jsonb language sql volatile security definer set search_path = '' as $$
    select public.werdy_request_accept(request_id, false)
$$;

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
        'cohort_consent', r.cohort_consent)
        order by r.created_at, r.id), '[]'::jsonb) into result
        from werdy_private.watch_requests r join auth.users sender on sender.id = r.sender
        join auth.users receiver on receiver.id = caller
        where r.receiver_email = pg_catalog.lower(receiver.email);
    return result;
end $$;

revoke all on function public.werdy_request_send(text,text,boolean),
    public.werdy_request_accept(uuid,boolean), public.werdy_request_incoming_with_consent()
    from public, anon, authenticated;
grant execute on function public.werdy_request_send(text,text,boolean),
    public.werdy_request_accept(uuid,boolean), public.werdy_request_incoming_with_consent()
    to authenticated;

-- A deed header and its first rule must land together. Keep the first rule
-- on the creation day, including when changes are read one page at a time.
-- The caller holds the cohort log or student stream lock.
create or replace function werdy_private.check_watcher_deed(
    scope_id uuid, is_cohort boolean, op jsonb, batch jsonb)
returns void language plpgsql volatile security definer set search_path = '' as $$
declare
    kind text;
    deed_id jsonb;
    current_header jsonb;
    first_rule_day integer;
    creation_day integer;
begin
    if op->'change' ? 'Deed' then
        kind := 'Deed';
    elsif op->'change' ? 'Rule' then
        kind := 'Rule';
    else
        return;
    end if;
    deed_id := op #> array['change', kind, 'id'];

    -- A successful retry leaves the current history alone.
    if not is_cohort and exists (
        select 1 from public.werdy_sync_changes c
            where c.owner = scope_id and c.install = op->>'install'
                and c.operation = (op->>'operation')::numeric and c.pending = op
    ) then
        return;
    end if;

    with history as (
        select c.pending, c.sequence as position
            from public.werdy_sync_changes c
            where not is_cohort and c.owner = scope_id
                and pg_catalog.left(c.install, 7) = 'cohort_'
                and (c.pending #> '{change,Deed,id}' = deed_id
                    or c.pending #> '{change,Rule,id}' = deed_id)
        union all
        select o.pending, o.seq as position
            from werdy_private.cohort_ops o
            where is_cohort and o.cohort_id = scope_id
                and (o.pending #> '{change,Deed,id}' = deed_id
                    or o.pending #> '{change,Rule,id}' = deed_id)
    )
    select
        (select h.pending #> '{change,Deed,row}' from history h
            where h.pending->'change' ? 'Deed' order by h.position desc limit 1),
        (select pg_catalog.min((h.pending #>> '{change,Rule,from_day}')::integer)
            from history h where h.pending->'change' ? 'Rule')
    into current_header, first_rule_day;

    if kind = 'Deed' then
        creation_day := (op #>> '{change,Deed,row,created_on}')::integer;
        if current_header is null and deed_id->>'install' is distinct from op->>'install' then
            raise exception 'new cohort deed must use the writing install' using errcode = '22023';
        end if;
        if current_header is not null and current_header <> 'null'::jsonb
            and (current_header->>'created_on')::integer <> creation_day then
            raise exception 'deed creation day can not change' using errcode = '22023';
        end if;
        if first_rule_day is not null then
            if first_rule_day <> creation_day then
                raise exception 'initial rule differs from creation day' using errcode = '22023';
            end if;
        elsif not exists (
            select 1 from pg_catalog.jsonb_array_elements(batch) as candidate
                where candidate #> '{change,Rule,id}' = deed_id
                    and (candidate #>> '{change,Rule,from_day}')::integer = creation_day
        ) then
            raise exception 'new deed needs its initial rule in the same batch' using errcode = '22023';
        end if;
    else
        if current_header is null or current_header = 'null'::jsonb then
            raise exception 'rule needs a live deed' using errcode = '22023';
        end if;
        creation_day := (current_header->>'created_on')::integer;
        if first_rule_day is distinct from creation_day then
            if first_rule_day is not null
                or (op #>> '{change,Rule,from_day}')::integer <> creation_day then
                raise exception 'initial rule differs from creation day' using errcode = '22023';
            end if;
        elsif (op #>> '{change,Rule,from_day}')::integer < creation_day then
            raise exception 'rule precedes creation day' using errcode = '22023';
        end if;
    end if;
end $$;

-- Writes deeds, rules and notes for ONE student. Marks and deletes refused.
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
        perform werdy_private.check_watcher_deed(owner_id, false, op, batch);
        perform werdy_private.append_change(owner_id, op, caller, cohort);
    end loop;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

-- Keep the full note when Support takes it off the active sheet.
create table if not exists werdy_private.archived_cohort_notes (
    owner uuid not null references auth.users(id) on delete cascade,
    install text not null,
    operation numeric not null,
    day integer not null,
    original_note jsonb not null,
    archived_by uuid references auth.users(id) on delete set null,
    primary key (owner, install, operation)
);
alter table werdy_private.archived_cohort_notes enable row level security;
revoke all on werdy_private.archived_cohort_notes from public, anon, authenticated;

create or replace function public.werdy_watcher_archive_note(owner_id uuid, expected jsonb)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    original jsonb := expected #> '{change,Note,note}';
    note_day integer;
    prior werdy_private.archived_cohort_notes%rowtype;
    current_note jsonb;
    caller uuid := werdy_private.share_caller();
begin
    -- This also holds the student's stream head until the archive commits.
    perform public.werdy_watcher_push(owner_id, '[]'::jsonb);
    perform werdy_private.cohort_batch_check(pg_catalog.jsonb_build_array(expected));
    if not (expected->'change' ? 'Note') or original is null or original = 'null'::jsonb then
        raise exception 'note required' using errcode = '22023';
    end if;
    note_day := (expected #>> '{change,Note,day}')::integer;
    select a.* into prior from werdy_private.archived_cohort_notes a where a.owner = owner_id
        and a.install = expected->>'install' and a.operation = (expected->>'operation')::numeric;
    if found then
        if prior.original_note <> original or prior.day <> note_day or prior.archived_by is distinct from caller then
            raise exception 'operation id reused for different change' using errcode = '22023';
        end if;
        return pg_catalog.jsonb_build_object('ok', true);
    end if;
    select c.pending #> '{change,Note,note}' into current_note from public.werdy_sync_changes c
        where c.owner = owner_id and c.pending #> '{change,Note,day}' = expected #> '{change,Note,day}'
        order by c.sequence desc limit 1;
    if current_note is distinct from original then
        raise exception 'note changed before archive' using errcode = 'PT409';
    end if;
    insert into werdy_private.archived_cohort_notes(owner, install, operation, day, original_note, archived_by)
        values (owner_id, expected->>'install', (expected->>'operation')::numeric, note_day, original, caller);
    perform werdy_private.append_change(owner_id, pg_catalog.jsonb_set(expected, '{change,Note,note}', 'null'::jsonb), caller, null);
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

-- Writes deeds and rules ONCE for a whole cohort: into the cohort log, and into
-- every student's stream now. A student who joins later gets the log replayed.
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
            values (cohort, op->>'install', (op->>'operation')::numeric, op, caller);
        for student in select s.owner from public.werdy_cohort_students s
            where s.cohort_id = cohort order by s.owner loop
            perform 1 from public.werdy_sync_heads h where h.owner = student for update;
            perform werdy_private.check_watcher_deed(student, false, op, batch);
            perform werdy_private.append_change(student, op, caller, cohort);
        end loop;
    end loop;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

-- Update devices that already saw a deed. A rejoining student may have deleted
-- an unlocked cohort deed. Use the cohort header to restore that copy.
create or replace function werdy_private.publish_cohort_deed_state(owner_id uuid, locked boolean)
returns void language plpgsql volatile security definer set search_path = '' as $$
declare
    deed record;
    header jsonb;
    next_event numeric;
begin
    for deed in
        select l.*, latest.pending from werdy_private.cohort_locks l
            join lateral (
                select c.pending from public.werdy_sync_changes c
                    where c.owner = l.owner and c.pending #>> '{change,Deed,id,install}' = l.deed_install
                        and (c.pending #>> '{change,Deed,id,sequence}')::numeric = l.deed_sequence
                    order by c.sequence desc limit 1
            ) latest on true
            where l.owner = owner_id order by l.deed_install, l.deed_sequence
    loop
        header := deed.pending #> '{change,Deed}';
        if header->'row' = 'null'::jsonb and locked then
            select o.pending #> '{change,Deed}' into header from werdy_private.cohort_ops o
                where o.cohort_id = deed.cohort_id
                    and o.pending #>> '{change,Deed,id,install}' = deed.deed_install
                    and (o.pending #>> '{change,Deed,id,sequence}')::numeric = deed.deed_sequence
                order by o.seq desc limit 1;
        end if;
        if header is null or header->'row' = 'null'::jsonb then
            continue;
        end if;
        select h.last_sequence::numeric + 1 into next_event
            from public.werdy_sync_heads h where h.owner = owner_id;
        perform werdy_private.append_change(owner_id, pg_catalog.jsonb_build_object(
            'install', 'cohort_server', 'operation', next_event,
            'change', pg_catalog.jsonb_build_object('Deed', header)), deed.added_by, null, locked);
    end loop;
end $$;

-- Puts a connected student in a cohort, moves them, or takes them out (cohort
-- null). Only a watcher calls it. For an assignment or move, the student
-- must have accepted this watcher first. A late joiner gets the cohort deeds. Leaving keeps
-- the copies and unlocks them.
create or replace function public.werdy_cohort_set_student(owner_id uuid, cohort uuid, only_if_unassigned boolean default false)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    current_cohort uuid;
    observed_cohort uuid;
    logged werdy_private.cohort_ops%rowtype;
    rejoining boolean;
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
            -- A replay can restore a lock even when the old stream receipt still exists.
            if rejoining then
                perform werdy_private.lock_deed(owner_id, logged.pending,
                    (select k from pg_catalog.jsonb_object_keys(logged.pending->'change') as k),
                    logged.added_by, cohort);
            end if;
            perform werdy_private.append_change(owner_id, logged.pending, logged.added_by, cohort);
        end loop;
        if rejoining then
            perform werdy_private.publish_cohort_deed_state(owner_id, true);
        end if;
    end if;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

-- Students who accepted a watch request and can join this cohort.
create or replace function public.werdy_cohort_candidates(cohort uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare caller uuid := werdy_private.share_caller();
begin
    if not werdy_private.cohort_watches(cohort, caller) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    return (select coalesce(jsonb_agg(jsonb_build_object('id', s.owner, 'email', u.email)
        order by u.email, s.owner), '[]'::jsonb)
        from public.werdy_shares s join auth.users u on u.id = s.owner
        where s.watcher = caller and s.cohort_consent and not exists
            (select 1 from public.werdy_cohort_students cs where cs.owner = s.owner));
end $$;

-- The cohorts the caller watches, with their watchers and students.
create or replace function public.werdy_cohort_mine()
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare caller uuid := werdy_private.share_caller(); result jsonb;
begin
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'id', c.id, 'name', c.name,
        'watchers', (select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
            'id', w.watcher, 'email', u.email) order by w.created_at, w.watcher), '[]'::jsonb)
            from public.werdy_cohort_watchers w join auth.users u on u.id = w.watcher where w.cohort_id = c.id),
        'students', (select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
            'id', s.owner, 'email', u.email, 'created_at', s.created_at) order by s.created_at, s.owner), '[]'::jsonb)
            from public.werdy_cohort_students s join auth.users u on u.id = s.owner where s.cohort_id = c.id)
        ) order by c.name), '[]'::jsonb) into result
        from public.werdy_cohorts c where werdy_private.cohort_watches(c.id, caller);
    return result;
end $$;

-- The caller's own cohort, read only: name and watchers. Null when none.
-- Whether a student sees the watchers is still ___ for the owner to confirm.
create or replace function public.werdy_my_cohort()
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare caller uuid := werdy_private.share_caller(); result jsonb;
begin
    select pg_catalog.jsonb_build_object('id', c.id, 'name', c.name,
        'watchers', (select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
            'id', w.watcher, 'email', u.email) order by w.created_at, w.watcher), '[]'::jsonb)
            from public.werdy_cohort_watchers w join auth.users u on u.id = w.watcher where w.cohort_id = c.id))
        into result from public.werdy_cohort_students s join public.werdy_cohorts c on c.id = s.cohort_id
        where s.owner = caller;
    return result;
end $$;

-- A watcher of the student's cohort reads the whole stream, as a share does.
create or replace function werdy_private.cohort_pending(c public.werdy_sync_changes)
returns jsonb language sql immutable set search_path = '' as $$
    select case when pg_catalog.left(c.pending #>> '{change,Deed,id,install}', 7) = 'cohort_'
        and pg_catalog.jsonb_typeof(c.pending #> '{change,Deed,row}') = 'object' then
        pg_catalog.jsonb_set(c.pending, '{change,Deed,row}', pg_catalog.jsonb_build_object('cohort_deed',
            (c.pending #> '{change,Deed,row}') || case when c.cohort_locked is null then '{}'::jsonb
                else pg_catalog.jsonb_build_object('added_by', c.cohort_added_by, 'cohort_locked', c.cohort_locked)
            end)) else c.pending end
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
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('pending', werdy_private.cohort_pending(c.item),
        'stamp', pg_catalog.jsonb_build_object('received_at', c.received_at, 'sequence', c.sequence)) order by c.sequence), '[]'::jsonb),
        coalesce(pg_catalog.max(c.sequence), after_cursor::bigint)
        into changes, next_cursor from (select stream as item, stream.received_at, stream.sequence
            from public.werdy_sync_changes stream
            where stream.owner = owner_id and stream.sequence > after_cursor and stream.sequence <= head
            order by stream.sequence limit page_limit) c;
    return pg_catalog.jsonb_build_object('changes', changes, 'cursor', next_cursor, 'has_more', next_cursor < head);
end $$;

-- Revoke as in the watch request migration, plus: a student can not end a
-- cohort watcher's access (0053). Family shares stay revocable.
create or replace function public.werdy_share_revoke(watcher_id uuid)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare caller uuid := werdy_private.share_caller();
begin
    insert into public.werdy_sync_heads(owner) values(caller) on conflict do nothing;
    perform 1 from public.werdy_sync_heads h where h.owner = caller for update;
    if exists (select 1 from public.werdy_cohort_students s
        join public.werdy_cohort_watchers w on w.cohort_id = s.cohort_id
        where s.owner = caller and w.watcher = watcher_id) then
        raise exception 'a cohort watcher can not be removed by the student' using errcode = '42501';
    end if;
    perform werdy_private.watch_pair_lock(
        (select u.email from auth.users u where u.id = caller),
        (select u.email from auth.users u where u.id = watcher_id));
    delete from public.werdy_shares s where s.owner = caller and s.watcher = watcher_id;
    delete from werdy_private.watch_requests r
        where (r.sender = caller and r.direction = 'watch_me'
            and r.receiver_email = (select pg_catalog.lower(u.email) from auth.users u where u.id = watcher_id))
        or (r.sender = watcher_id and r.direction = 'watch_them'
            and r.receiver_email = (select pg_catalog.lower(u.email) from auth.users u where u.id = caller));
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

-- Only a header written by Support can establish the origin of a reserved
-- deed id. Owner edits and server lock state events do not establish origin.
-- This lookup does not depend on current membership or the creator account.
create index if not exists werdy_sync_cohort_deed_origin
    on public.werdy_sync_changes (owner, (pending #> '{change,Deed,id}'), sequence)
    where cohort_locked is true and pg_catalog.left(install, 7) = 'cohort_'
        and install <> 'cohort_server';

create or replace function werdy_private.cohort_deed_creation(owner_id uuid, deed_id jsonb)
returns integer language sql stable set search_path = '' as $$
    select (c.pending #>> '{change,Deed,row,created_on}')::integer
    from public.werdy_sync_changes c
    where c.owner = owner_id and c.pending #> '{change,Deed,id}' = deed_id
        and c.cohort_locked is true and pg_catalog.left(c.install, 7) = 'cohort_'
        and c.install <> 'cohort_server'
    order by c.sequence
    limit 1
$$;

-- The student's push, with the cohort rules of 0053. A locked deed cannot be
-- edited. A known unlocked copy remains editable by its owner.
create or replace function public.werdy_sync_push(batch jsonb)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    owner_id uuid := auth.uid();
    head public.werdy_sync_heads%rowtype;
    receipt public.werdy_sync_changes%rowtype;
    operation_json jsonb;
    deed_id jsonb;
    creation_day integer;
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
    return pg_catalog.jsonb_build_object('changes', replies, 'cursor', head.last_sequence);
end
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
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'pending', werdy_private.cohort_pending(c), 'stamp', pg_catalog.jsonb_build_object(
            'received_at', c.received_at, 'sequence', c.sequence)) order by c.sequence), '[]'::jsonb)
        into changes from public.werdy_sync_changes as c
        where c.owner = owner_id and c.sequence > after_cursor and c.sequence <= cursor;
    return pg_catalog.jsonb_build_object('changes', changes, 'cursor', cursor);
end
$$;

-- Owner tools (ticket #242). Run as the database owner through `cargo xtask
-- cohort`. No client role can call them.
create or replace function werdy_private.cohort_create(cohort_name text)
returns uuid language plpgsql volatile security definer set search_path = '' as $$
declare created uuid;
begin
    insert into public.werdy_cohorts(name) values (pg_catalog.btrim(cohort_name)) returning id into created;
    return created;
end $$;

create or replace function werdy_private.cohort_appoint(cohort_name text, mentor_email text)
returns void language plpgsql volatile security definer set search_path = '' as $$
declare target uuid; mentor uuid;
begin
    select c.id into target from public.werdy_cohorts c
        where pg_catalog.lower(c.name) = pg_catalog.lower(pg_catalog.btrim(cohort_name))
        for update;
    if target is null then raise exception 'no such cohort' using errcode = '22023'; end if;
    select u.id into mentor from auth.users u
        where pg_catalog.lower(u.email) = pg_catalog.lower(pg_catalog.btrim(mentor_email));
    if mentor is null then raise exception 'no account for that email' using errcode = '22023'; end if;
    -- Already a mentor of this cohort: nothing to do, and not a second seat.
    if exists (select 1 from public.werdy_cohort_watchers w where w.cohort_id = target and w.watcher = mentor) then
        return;
    end if;
    insert into public.werdy_cohort_watchers(cohort_id, watcher) values (target, mentor);
end $$;

create or replace function werdy_private.cohort_dismiss(cohort_name text, mentor_email text)
returns void language plpgsql volatile security definer set search_path = '' as $$
declare target uuid;
begin
    -- Match the lock order of invite creation and redemption.
    select c.id into target from public.werdy_cohorts c
        where pg_catalog.lower(c.name) = pg_catalog.lower(pg_catalog.btrim(cohort_name))
        for update;
    if not found then return; end if;
    delete from public.werdy_cohort_watchers w using auth.users u
        where w.cohort_id = target and w.watcher = u.id
            and pg_catalog.lower(u.email) = pg_catalog.lower(pg_catalog.btrim(mentor_email));
end $$;

create or replace function werdy_private.cohort_list()
returns jsonb language sql stable security definer set search_path = '' as $$
    select pg_catalog.jsonb_build_object(
        'limit', werdy_private.cohort_setting('cohort_watcher_limit', 3),
        'cohorts', coalesce((select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
            'name', c.name,
            'mentors', (select coalesce(pg_catalog.jsonb_agg(pg_catalog.lower(u.email) order by w.created_at, w.watcher), '[]'::jsonb)
                from public.werdy_cohort_watchers w join auth.users u on u.id = w.watcher where w.cohort_id = c.id),
            'students', (select pg_catalog.count(*) from public.werdy_cohort_students s where s.cohort_id = c.id)
        ) order by c.name) from public.werdy_cohorts c), '[]'::jsonb))
$$;

revoke all on all functions in schema werdy_private from public, anon, authenticated;
revoke all on function public.werdy_watcher_archive_note(uuid,jsonb), public.werdy_watcher_push(uuid,jsonb), public.werdy_cohort_push(uuid,jsonb),
    public.werdy_cohort_candidates(uuid), public.werdy_cohort_set_student(uuid,uuid,boolean), public.werdy_cohort_mine(), public.werdy_my_cohort()
    from public, anon, authenticated;
grant execute on function public.werdy_watcher_archive_note(uuid,jsonb), public.werdy_watcher_push(uuid,jsonb), public.werdy_cohort_push(uuid,jsonb),
    public.werdy_cohort_candidates(uuid), public.werdy_cohort_set_student(uuid,uuid,boolean), public.werdy_cohort_mine(), public.werdy_my_cohort()
    to authenticated;
-- Replaced functions keep the grants of the originals, repeated here.
revoke all on function public.werdy_sync_push(jsonb), public.werdy_watch_pull(uuid,numeric,integer),
    public.werdy_share_revoke(uuid) from public, anon, authenticated;
grant execute on function public.werdy_sync_push(jsonb), public.werdy_watch_pull(uuid,numeric,integer),
    public.werdy_share_revoke(uuid) to authenticated;
notify pgrst, 'reload schema';
commit;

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
create or replace function werdy_private.append_change(owner_id uuid, op jsonb)
returns void language plpgsql volatile security definer set search_path = '' as $$
declare
    head public.werdy_sync_heads%rowtype;
    receipt public.werdy_sync_changes%rowtype;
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
    if head.last_sequence = 9223372036854775807 then
        raise exception 'sync sequence exhausted' using errcode = '22003';
    end if;
    head.last_sequence := head.last_sequence + 1;
    head.last_received_at := greatest(head.last_received_at,
        pg_catalog.floor(extract(epoch from pg_catalog.clock_timestamp()) * 1000)::bigint);
    insert into public.werdy_sync_changes(owner, sequence, received_at, install, operation, pending)
        values (owner_id, head.last_sequence, head.last_received_at, op->>'install',
            (op->>'operation')::numeric, op);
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
    if pg_catalog.left(op->>'install', 7) <> 'cohort_' then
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

-- Writes deeds, rules and notes for ONE student. Marks and deletes refused.
create or replace function public.werdy_watcher_push(owner_id uuid, batch jsonb)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    cohort uuid;
    op jsonb;
    kind text;
begin
    perform werdy_private.cohort_batch_check(batch);
    select s.cohort_id into cohort from public.werdy_cohort_students s where s.owner = owner_id for share;
    if cohort is null or caller = owner_id or not werdy_private.cohort_watches(cohort, caller) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    for op in select pg_catalog.jsonb_array_elements(batch) loop
        kind := werdy_private.watcher_op_kind(op);
        perform werdy_private.append_change(owner_id, op);
        perform werdy_private.lock_deed(owner_id, op, kind, caller, cohort);
    end loop;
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
        select o.* into logged from werdy_private.cohort_ops o
            where o.cohort_id = cohort and o.install = op->>'install'
                and o.operation = (op->>'operation')::numeric;
        if found then
            if logged.pending <> op then
                raise exception 'operation id reused for different change' using errcode = '22023';
            end if;
            continue;
        end if;
        insert into werdy_private.cohort_ops(cohort_id, install, operation, pending)
            values (cohort, op->>'install', (op->>'operation')::numeric, op);
        for student in select s.owner from public.werdy_cohort_students s
            where s.cohort_id = cohort order by s.owner loop
            perform werdy_private.append_change(student, op);
            perform werdy_private.lock_deed(student, op, kind, caller, cohort);
        end loop;
    end loop;
    return pg_catalog.jsonb_build_object('ok', true);
end $$;

-- Puts a connected student in a cohort, moves them, or takes them out (cohort
-- null). Only a watcher calls it. A new student must have accepted this
-- watcher first (a share). A late joiner gets the cohort deeds. Leaving keeps
-- the copies and unlocks them.
create or replace function public.werdy_cohort_set_student(owner_id uuid, cohort uuid)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    current_cohort uuid;
    op jsonb;
    kind text;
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
    first_lock := least(coalesce(current_cohort, cohort), coalesce(cohort, current_cohort));
    second_lock := greatest(coalesce(current_cohort, cohort), coalesce(cohort, current_cohort));
    perform 1 from public.werdy_cohorts c where c.id = first_lock for update;
    if second_lock <> first_lock then
        perform 1 from public.werdy_cohorts c where c.id = second_lock for update;
    end if;
    insert into public.werdy_sync_heads(owner) values (owner_id) on conflict do nothing;
    perform 1 from public.werdy_sync_heads h where h.owner = owner_id for update;
    select s.cohort_id into current_cohort from public.werdy_cohort_students s where s.owner = owner_id;
    if current_cohort is not null and not werdy_private.cohort_watches(current_cohort, caller) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    if cohort is not null then
        if not exists (select 1 from public.werdy_cohorts c where c.id = cohort)
            or not werdy_private.cohort_watches(cohort, caller) then
            raise exception 'cohort access denied' using errcode = '42501';
        end if;
        if current_cohort is null and not exists (select 1 from public.werdy_shares s
            where s.owner = owner_id and s.watcher = caller) then
            raise exception 'student has not accepted this watcher' using errcode = '42501';
        end if;
    end if;
    if current_cohort is not distinct from cohort then
        return pg_catalog.jsonb_build_object('ok', true);
    end if;
    -- Out of the old cohort: copies stay, locks go.
    delete from werdy_private.cohort_locks l where l.owner = owner_id;
    delete from public.werdy_cohort_students s where s.owner = owner_id;
    if cohort is not null then
        insert into public.werdy_cohort_students(owner, cohort_id, set_by) values (owner_id, cohort, caller);
        for op in select o.pending from werdy_private.cohort_ops o where o.cohort_id = cohort order by o.seq loop
            select k into strict kind from pg_catalog.jsonb_object_keys(op->'change') as k;
            perform werdy_private.append_change(owner_id, op);
            perform werdy_private.lock_deed(owner_id, op, kind, caller, cohort);
        end loop;
    end if;
    return pg_catalog.jsonb_build_object('ok', true);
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
            where s.owner = owner_id and w.watcher = caller for share of s;
        if not found then raise exception 'share access denied' using errcode = '42501'; end if;
    end if;
    if after_cursor is null or after_cursor < 0 or after_cursor > 9223372036854775807
        or after_cursor <> pg_catalog.trunc(after_cursor) or page_limit is null or page_limit not between 1 and 500 then
        raise exception 'invalid watch cursor or limit' using errcode = '22023';
    end if;
    select coalesce(h.last_sequence, 0) into head from public.werdy_sync_heads h where h.owner = owner_id;
    head := coalesce(head, 0);
    if after_cursor > head then raise exception 'cursor is ahead of server' using errcode = '22023'; end if;
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('pending', c.pending,
        'stamp', pg_catalog.jsonb_build_object('received_at', c.received_at, 'sequence', c.sequence)) order by c.sequence), '[]'::jsonb),
        coalesce(pg_catalog.max(c.sequence), after_cursor::bigint)
        into changes, next_cursor from (select stream.* from public.werdy_sync_changes stream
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
    if exists (select 1 from public.werdy_cohort_students s
        join public.werdy_cohort_watchers w on w.cohort_id = s.cohort_id
        where s.owner = caller and w.watcher = watcher_id) then
        raise exception 'a cohort watcher can not be removed by the student' using errcode = '42501';
    end if;
    insert into public.werdy_sync_heads(owner) values(caller) on conflict do nothing;
    perform 1 from public.werdy_sync_heads h where h.owner = caller for update;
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

-- The student's push, with the cohort rules of 0053: no cohort installs, no
-- edit of a locked deed or rule. Otherwise the function of 20261028000000_sync.sql.
create or replace function public.werdy_sync_push(batch jsonb)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    owner_id uuid := auth.uid();
    head public.werdy_sync_heads%rowtype;
    receipt public.werdy_sync_changes%rowtype;
    operation_json jsonb;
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
        if exists (select 1 from werdy_private.cohort_locks l
            where l.owner = owner_id
                and l.deed_install = coalesce(operation_json #>> '{change,Deed,id,install}',
                    operation_json #>> '{change,Rule,id,install}')
                and l.deed_sequence = coalesce(operation_json #>> '{change,Deed,id,sequence}',
                    operation_json #>> '{change,Rule,id,sequence}')::numeric) then
            raise exception 'deed is locked by a cohort watcher' using errcode = '42501';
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
            'pending', receipt.pending, 'stamp', pg_catalog.jsonb_build_object(
                'received_at', receipt.received_at, 'sequence', receipt.sequence)));
    end loop;
    update public.werdy_sync_heads as h set last_sequence = head.last_sequence,
        last_received_at = head.last_received_at where h.owner = owner_id;
    return pg_catalog.jsonb_build_object('changes', replies, 'cursor', head.last_sequence);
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
        where pg_catalog.lower(c.name) = pg_catalog.lower(pg_catalog.btrim(cohort_name));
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
begin
    delete from public.werdy_cohort_watchers w using public.werdy_cohorts c, auth.users u
        where w.cohort_id = c.id and w.watcher = u.id
            and pg_catalog.lower(c.name) = pg_catalog.lower(pg_catalog.btrim(cohort_name))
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
revoke all on function public.werdy_watcher_push(uuid,jsonb), public.werdy_cohort_push(uuid,jsonb),
    public.werdy_cohort_set_student(uuid,uuid), public.werdy_cohort_mine(), public.werdy_my_cohort()
    from public, anon, authenticated;
grant execute on function public.werdy_watcher_push(uuid,jsonb), public.werdy_cohort_push(uuid,jsonb),
    public.werdy_cohort_set_student(uuid,uuid), public.werdy_cohort_mine(), public.werdy_my_cohort()
    to authenticated;
-- Replaced functions keep the grants of the originals, repeated here.
revoke all on function public.werdy_sync_push(jsonb), public.werdy_watch_pull(uuid,numeric,integer),
    public.werdy_share_revoke(uuid) from public, anon, authenticated;
grant execute on function public.werdy_sync_push(jsonb), public.werdy_watch_pull(uuid,numeric,integer),
    public.werdy_share_revoke(uuid) to authenticated;
notify pgrst, 'reload schema';
commit;

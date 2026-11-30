-- Mentor invite codes (decision 0053). A cohort watcher makes a one time code;
-- any signed in person who redeems it becomes a watcher of that cohort. Modeled
-- on the share codes in 20261029000000_sharing.sql: only a hash is stored, a
-- code lasts 24 hours, wrong tries are rate limited. Apply after
-- 20261201000000_cohorts.sql. Safe to rerun.
begin;

create table if not exists werdy_private.cohort_invites (
    hash bytea primary key check (pg_catalog.octet_length(hash) = 32),
    cohort_id uuid not null references public.werdy_cohorts(id) on delete cascade,
    created_by uuid not null,
    expires_at bigint not null,
    used boolean not null default false
);
-- An invite belongs to the issuer's current mentor seat. A new seat
-- after dismissal cannot revive codes that belonged to the old seat.
alter table werdy_private.cohort_invites
    drop constraint if exists cohort_invites_created_by_fkey;
delete from werdy_private.cohort_invites v
    where not exists (
        select 1 from public.werdy_cohort_watchers w
            where w.cohort_id = v.cohort_id and w.watcher = v.created_by
    );
alter table werdy_private.cohort_invites alter column created_by set not null;
do $$
begin
    if not exists (
        select 1 from pg_catalog.pg_constraint c
            where c.conrelid = 'werdy_private.cohort_invites'::pg_catalog.regclass
                and c.conname = 'cohort_invites_issuer_fkey'
    ) then
        alter table werdy_private.cohort_invites
            add constraint cohort_invites_issuer_fkey
            foreign key (cohort_id, created_by)
            references public.werdy_cohort_watchers(cohort_id, watcher)
            on delete cascade;
    end if;
end $$;
create index if not exists cohort_invites_cohort on werdy_private.cohort_invites(cohort_id);
create table if not exists werdy_private.cohort_invite_attempts (
    person uuid primary key references auth.users(id) on delete cascade,
    window_start bigint not null,
    failures integer not null check (failures between 0 and 10)
);
alter table werdy_private.cohort_invites enable row level security;
alter table werdy_private.cohort_invite_attempts enable row level security;
revoke all on werdy_private.cohort_invites, werdy_private.cohort_invite_attempts
    from public, anon, authenticated;

-- A watcher makes a code. At most 5 unused ones per cohort. The code is shown
-- once and never stored.
create or replace function public.werdy_cohort_invite_create(cohort uuid)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    now_ms bigint;
    code text := '';
    alphabet constant text := 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';
    entropy bytea;
    i integer;
begin
    -- The cohort row lock keeps two creates from passing the limit together.
    perform 1 from public.werdy_cohorts c where c.id = cohort for update;
    if not found or not werdy_private.cohort_watches(cohort, caller) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    now_ms := public.werdy_sync_server_time();
    delete from werdy_private.cohort_invites v
        where v.cohort_id = cohort and (v.used or v.expires_at <= now_ms);
    if (select pg_catalog.count(*) from werdy_private.cohort_invites v where v.cohort_id = cohort) >= 5 then
        raise exception 'active invite code limit reached' using errcode = '22023';
    end if;
    loop
        entropy := pg_catalog.sha256(pg_catalog.convert_to(pg_catalog.gen_random_uuid()::text, 'UTF8'));
        code := '';
        for i in 0..9 loop
            code := code || pg_catalog.substr(alphabet, (pg_catalog.get_byte(entropy, i) & 31) + 1, 1);
        end loop;
        insert into werdy_private.cohort_invites(hash, cohort_id, created_by, expires_at)
            values (pg_catalog.sha256(pg_catalog.convert_to(code, 'UTF8')), cohort, caller, now_ms + 86400000)
            on conflict do nothing;
        exit when found;
    end loop;
    return pg_catalog.jsonb_build_object('code', code, 'expires_at', now_ms + 86400000);
end $$;

-- The unused, unexpired codes of a cohort, newest first, without the codes.
create or replace function public.werdy_cohort_invite_list(cohort uuid)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    now_ms bigint := public.werdy_sync_server_time();
    result jsonb;
begin
    if not werdy_private.cohort_watches(cohort, caller) then
        raise exception 'cohort access denied' using errcode = '42501';
    end if;
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'expires_at', v.expires_at, 'created_by', u.email) order by v.expires_at desc), '[]'::jsonb)
        into result from werdy_private.cohort_invites v
        left join auth.users u on u.id = v.created_by
        where v.cohort_id = cohort and not v.used and v.expires_at > now_ms;
    return result;
end $$;

-- Any signed in person redeems. A wrong, used or expired code returns ok false
-- and counts as a failed try (10 an hour). A full cohort raises P0001 and the
-- code stays unused. A person who already watches the cohort gets ok true and
-- the code is not used.
create or replace function public.werdy_cohort_invite_redeem(code text)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    now_ms bigint := public.werdy_sync_server_time();
    attempts werdy_private.cohort_invite_attempts%rowtype;
    invite werdy_private.cohort_invites%rowtype;
    normalized text;
    code_hash bytea;
    target_cohort uuid;
    cohort_name text;
begin
    insert into werdy_private.cohort_invite_attempts values (caller, now_ms, 0) on conflict do nothing;
    select a.* into strict attempts from werdy_private.cohort_invite_attempts a where a.person = caller for update;
    if now_ms >= attempts.window_start + 3600000 then
        update werdy_private.cohort_invite_attempts a set window_start = now_ms, failures = 0 where a.person = caller;
        attempts.failures := 0;
    end if;
    if attempts.failures >= 10 then return pg_catalog.jsonb_build_object('ok', false); end if;
    if code is not null and pg_catalog.octet_length(code) <= 32 then
        normalized := pg_catalog.upper(pg_catalog.replace(pg_catalog.replace(code, ' ', ''), '-', ''));
        if normalized ~ '^[A-HJ-NP-Z2-9]{10}$' then
            code_hash := pg_catalog.sha256(pg_catalog.convert_to(normalized, 'UTF8'));
            select v.cohort_id into target_cohort from werdy_private.cohort_invites v
                where v.hash = code_hash;
        end if;
    end if;
    if target_cohort is not null then
        -- Create and dismiss take this lock first. Look up the invite again
        -- because its issuer may have been dismissed while we waited.
        select c.name into cohort_name from public.werdy_cohorts c
            where c.id = target_cohort for update;
        if found then
            now_ms := public.werdy_sync_server_time();
            select v.* into invite from werdy_private.cohort_invites v
                where v.hash = code_hash and v.cohort_id = target_cohort
                    and not v.used and v.expires_at > now_ms
                    and werdy_private.cohort_watches(v.cohort_id, v.created_by)
                for update;
        end if;
    end if;
    if invite.cohort_id is null then
        -- Return normally so failed attempts persist. SQL exceptions undo counters.
        update werdy_private.cohort_invite_attempts a set failures = a.failures + 1 where a.person = caller;
        return pg_catalog.jsonb_build_object('ok', false);
    end if;
    if not werdy_private.cohort_watches(invite.cohort_id, caller) then
        -- The limit trigger raises P0001 when the cohort is full, undoing this call.
        insert into public.werdy_cohort_watchers(cohort_id, watcher) values (invite.cohort_id, caller);
        update werdy_private.cohort_invites v set used = true where v.hash = invite.hash;
    end if;
    return pg_catalog.jsonb_build_object('ok', true, 'id', invite.cohort_id, 'name', cohort_name);
end $$;

revoke all on function public.werdy_cohort_invite_create(uuid), public.werdy_cohort_invite_list(uuid),
    public.werdy_cohort_invite_redeem(text) from public, anon, authenticated;
grant execute on function public.werdy_cohort_invite_create(uuid), public.werdy_cohort_invite_list(uuid),
    public.werdy_cohort_invite_redeem(text) to authenticated;
notify pgrst, 'reload schema';
commit;

-- Android phones ask for flag warnings on a timer, with no push service (#238).
-- Huawei and Honor phones without Google services can use it too (#85).
-- A phone registers once while signed in and gets a random device token. The
-- background job sends only that token, so it never shares or refreshes the
-- account session. The server keeps only the token's hash.
begin;

create table if not exists werdy_private.flag_poll_devices (
    token_hash bytea primary key,
    owner uuid not null references auth.users(id) on delete cascade,
    created_at bigint not null,
    seen_at bigint not null
);
create index if not exists flag_poll_devices_owner
    on werdy_private.flag_poll_devices(owner, seen_at desc);

-- A warning the phone has shown. The phone reports it on its next poll, so a
-- reply lost on the way is shown again instead of missed.
create table if not exists werdy_private.flag_poll_shown (
    device bytea not null references werdy_private.flag_poll_devices(token_hash) on delete cascade,
    notice uuid not null references werdy_private.flag_warning_notices(id) on delete cascade,
    primary key (device, notice)
);

alter table werdy_private.flag_poll_devices enable row level security;
alter table werdy_private.flag_poll_shown enable row level security;
revoke all on werdy_private.flag_poll_devices, werdy_private.flag_poll_shown
    from public, anon, authenticated;

-- A person keeps at most five phones. Registering a sixth drops the one seen
-- longest ago.
create or replace function public.werdy_flag_device_register()
returns text language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    now_ms bigint := werdy_private.cohort_server_time();
    device_token text := pg_catalog.replace(
        pg_catalog.gen_random_uuid()::text || pg_catalog.gen_random_uuid()::text, '-', '');
begin
    insert into werdy_private.flag_poll_devices(token_hash, owner, created_at, seen_at)
        values (pg_catalog.sha256(pg_catalog.convert_to(device_token, 'UTF8')), caller, now_ms, now_ms);
    delete from werdy_private.flag_poll_devices d
        where d.owner = caller and d.token_hash not in (
            select k.token_hash from werdy_private.flag_poll_devices k
            where k.owner = caller order by k.seen_at desc, k.created_at desc limit 5);
    return device_token;
end $$;

-- Returns warnings created after the phone registered that it has not shown
-- yet. Dismissed warnings and a switched off preference return nothing.
create or replace function public.werdy_flag_device_poll(token text, shown uuid[])
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    device_hash bytea;
    person uuid;
    registered_at bigint;
begin
    if token is null or pg_catalog.length(token) <> 64 or shown is null
        or coalesce(pg_catalog.cardinality(shown), 0) > 50 then
        raise exception 'invalid warning poll' using errcode = '22023';
    end if;
    update werdy_private.flag_poll_devices d set seen_at = werdy_private.cohort_server_time()
        where d.token_hash = pg_catalog.sha256(pg_catalog.convert_to(token, 'UTF8'))
        returning d.token_hash, d.owner, d.created_at into device_hash, person, registered_at;
    if device_hash is null then
        raise exception 'unknown warning device' using errcode = '42501';
    end if;
    insert into werdy_private.flag_poll_shown(device, notice)
        select device_hash, n.id from werdy_private.flag_warning_notices n
        where n.id = any(shown) and n.recipient = person
        on conflict do nothing;
    return pg_catalog.jsonb_build_object('warnings', coalesce((
        select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('id', n.id, 'mine', n.student = person)
            order by n.created_at, n.id)
        from (select r.id, r.student, r.created_at from werdy_private.flag_warning_notices r
            where r.recipient = person and not r.dismissed and r.created_at >= registered_at
                and werdy_private.flag_may_receive(person, r.student, r.cohort)
                and not exists (select 1 from werdy_private.flag_poll_shown s
                    where s.device = device_hash and s.notice = r.id)
            order by r.created_at, r.id limit 20) n
    ), '[]'::jsonb));
end $$;

-- Turning phone warnings off or signing out forgets the token. Knowing the
-- token is the only proof needed, so the phone can do this without a session.
create or replace function public.werdy_flag_device_forget(token text)
returns void language sql volatile security definer set search_path = '' as $$
    delete from werdy_private.flag_poll_devices d
    where d.token_hash = pg_catalog.sha256(pg_catalog.convert_to(token, 'UTF8'))
$$;

revoke all on function public.werdy_flag_device_register(), public.werdy_flag_device_poll(text, uuid[]),
    public.werdy_flag_device_forget(text) from public, anon, authenticated;
grant execute on function public.werdy_flag_device_register() to authenticated;
grant execute on function public.werdy_flag_device_poll(text, uuid[]),
    public.werdy_flag_device_forget(text) to anon, authenticated;

notify pgrst, 'reload schema';
commit;

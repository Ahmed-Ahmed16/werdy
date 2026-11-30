-- A flag warning belongs to one recipient and one run (#238).
begin;

-- Drain writes before repeating repair. An upload already in flight could
-- have committed after the earlier migration's repair snapshot.
lock table werdy_private.day_boundary_plans in access exclusive mode;
select werdy_private.repair_day_boundary_plans();
alter table werdy_private.day_boundary_plans add column if not exists window_ordered boolean;
update werdy_private.day_boundary_plans
    set window_ordered = upload_order > 0 and boundaries <> '[]'::jsonb
    where window_ordered is null;
alter table werdy_private.day_boundary_plans
    alter column window_ordered set default false,
    alter column window_ordered set not null;

create or replace function werdy_private.day_boundary_keep_latest()
returns trigger language plpgsql set search_path = '' as $$
declare
    now_ms bigint := werdy_private.cohort_server_time();
    utc_day bigint := now_ms / 86400000;
    new_day integer := (new.boundaries->0->>'day')::integer;
begin
    if new.boundaries = '[]'::jsonb then
        new.window_ordered := false;
        return new;
    end if;
    if new_day not between utc_day - 2 and utc_day + 2 then
        raise exception 'day boundary window is too far from today' using errcode = '22023';
    end if;
    new.window_ordered := new.upload_order > 0;
    if tg_op = 'INSERT' then return new; end if;
    if new.window_ordered then
        if new.upload_order <= old.upload_order then return null; end if;
    else
        if new_day < (old.boundaries->0->>'day')::integer then return null; end if;
        if old.upload_order > 0 then
            if (old.window_ordered and now_ms < (old.boundaries->-1->>'end_ms')::bigint)
                or now_ms < (new.boundaries->0->>'start_ms')::bigint
                or now_ms >= (new.boundaries->-1->>'end_ms')::bigint then
                return null;
            end if;
            new.upload_order := old.upload_order;
        end if;
    end if;
    return new;
end $$;

create table if not exists werdy_private.flag_warning_preferences (
    owner uuid primary key references auth.users(id) on delete cascade,
    enabled boolean not null
);
create table if not exists werdy_private.flag_scan_progress (
    owner uuid primary key references auth.users(id) on delete cascade,
    picked_at bigint not null,
    lease uuid not null,
    warned_run_start integer,
    last_flagged_day integer
);
create table if not exists werdy_private.flag_warning_notices (
    id uuid primary key default pg_catalog.gen_random_uuid(),
    student uuid not null references auth.users(id) on delete cascade,
    cohort uuid not null references public.werdy_cohorts(id) on delete cascade,
    recipient uuid not null references auth.users(id) on delete cascade,
    run_start integer not null,
    created_at bigint not null,
    dismissed boolean not null default false,
    unique (student, recipient, run_start)
);
create index if not exists flag_warning_inbox
    on werdy_private.flag_warning_notices(recipient, created_at desc) where not dismissed;
create table if not exists werdy_private.flag_push_subscribers (
    subscription uuid primary key references public.werdy_push_subscriptions(id) on delete cascade,
    owner uuid not null references auth.users(id) on delete cascade
);
create table if not exists werdy_private.flag_push_outbox (
    notice uuid not null references werdy_private.flag_warning_notices(id) on delete cascade,
    subscription uuid not null references werdy_private.flag_push_subscribers(subscription) on delete cascade,
    available_at bigint not null default 0,
    attempts integer not null default 0 check (attempts between 0 and 4),
    lease uuid,
    primary key (notice, subscription)
);
create index if not exists flag_push_available on werdy_private.flag_push_outbox(available_at);

alter table werdy_private.flag_warning_preferences enable row level security;
alter table werdy_private.flag_scan_progress enable row level security;
alter table werdy_private.flag_warning_notices enable row level security;
alter table werdy_private.flag_push_subscribers enable row level security;
alter table werdy_private.flag_push_outbox enable row level security;
revoke all on werdy_private.flag_warning_preferences, werdy_private.flag_scan_progress,
    werdy_private.flag_warning_notices, werdy_private.flag_push_subscribers, werdy_private.flag_push_outbox
    from public, anon, authenticated;

create or replace function werdy_private.flag_warnings_enabled(person uuid)
returns boolean language sql stable set search_path = '' as $$
    select coalesce((select p.enabled from werdy_private.flag_warning_preferences p where p.owner = person), true)
$$;

create or replace function werdy_private.flag_may_receive(recipient uuid, student uuid, cohort uuid)
returns boolean language sql stable set search_path = '' as $$
    select werdy_private.flag_warnings_enabled(recipient) and (recipient = student or exists (
        select 1 from public.werdy_cohort_students s
        join public.werdy_cohort_watchers w on w.cohort_id = s.cohort_id
        where s.owner = student and s.cohort_id = cohort and w.watcher = recipient))
$$;

create or replace function public.werdy_flag_warnings()
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare caller uuid := werdy_private.share_caller();
begin
    return pg_catalog.jsonb_build_object(
        'available', exists(select 1 from public.werdy_cohort_students s where s.owner = caller)
            or exists(select 1 from public.werdy_cohort_watchers w where w.watcher = caller),
        'enabled', werdy_private.flag_warnings_enabled(caller),
        'warnings', coalesce((
            select pg_catalog.jsonb_agg(
                pg_catalog.jsonb_build_object('id', n.id, 'mine', n.student = caller, 'email',
                    case when n.student <> caller then n.email end) order by n.created_at desc, n.id)
            from (select r.id, r.student, r.created_at, u.email
                from werdy_private.flag_warning_notices r join auth.users u on u.id = r.student
                where r.recipient = caller and not r.dismissed
                    and werdy_private.flag_may_receive(caller, r.student, r.cohort)
                order by r.created_at desc, r.id limit 20) n
        ), '[]'::jsonb));
end $$;

create or replace function public.werdy_flag_warning_preference(enabled boolean)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare caller uuid := werdy_private.share_caller();
begin
    if enabled is null then raise exception 'missing warning preference' using errcode = '22023'; end if;
    insert into werdy_private.flag_warning_preferences(owner, enabled) values (caller, enabled)
        on conflict (owner) do update set enabled = excluded.enabled;
    return public.werdy_flag_warnings();
end $$;

create or replace function public.werdy_flag_warning_dismiss(warning_id uuid)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare caller uuid := werdy_private.share_caller();
begin
    update werdy_private.flag_warning_notices set dismissed = true where id = warning_id and recipient = caller;
    return public.werdy_flag_warnings();
end $$;

-- The browser may use one push subscription for warnings and prayer reminders.
-- A warning subscription does not transfer an endpoint to a different account.
create or replace function public.werdy_flag_push_subscribe(subscription jsonb)
returns void language plpgsql volatile security definer set search_path = '' as $$
declare
    caller uuid := werdy_private.share_caller();
    subscription_id uuid;
begin
    if not coalesce(werdy_private.push_valid_subscription(subscription), false) then
        raise exception 'invalid warning push subscription' using errcode = '22023';
    end if;
    insert into public.werdy_push_subscriptions as browser(owner, endpoint, p256dh, auth)
        values (caller, subscription->>'endpoint', subscription->>'p256dh', subscription->>'auth')
        on conflict (endpoint) do update set p256dh = excluded.p256dh, auth = excluded.auth
            where browser.owner = caller
        returning id into subscription_id;
    if subscription_id is null then
        raise exception 'warning push subscription belongs to another account' using errcode = '42501';
    end if;
    insert into werdy_private.flag_push_subscribers(subscription, owner)
        values(subscription_id, caller) on conflict on constraint flag_push_subscribers_pkey do update set owner = excluded.owner;
end $$;

create or replace function public.werdy_flag_push_registered(endpoint text)
returns boolean language plpgsql stable security definer set search_path = '' as $$
declare caller uuid := werdy_private.share_caller();
begin
    return exists (
        select 1 from public.werdy_push_subscriptions s
        join werdy_private.flag_push_subscribers f on f.subscription = s.id and f.owner = s.owner
        where s.endpoint = $1 and s.owner = caller);
end $$;

create or replace function public.werdy_push_stop_reminders(endpoint text)
returns void language plpgsql volatile security definer set search_path = '' as $$
declare caller uuid := werdy_private.share_caller();
begin
    delete from public.werdy_push_reminders r using public.werdy_push_subscriptions s
        where r.subscription = s.id and s.owner = caller and s.endpoint = $1;
end $$;

-- Lease the least recently visited students. A student with no upload has
-- no day to judge. The lease also prevents a delayed worker using old input.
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
        select s.owner, s.cohort_id, p.first_day, p.boundaries
        from public.werdy_cohort_students s
        join werdy_private.day_boundary_plans p on p.owner = s.owner
        left join werdy_private.flag_scan_progress f on f.owner = s.owner
        where coalesce(f.picked_at, 0) < now_ms - 45000 and p.boundaries <> '[]'::jsonb
        order by coalesce(f.picked_at, 0), s.owner
        limit max_rows for update of s skip locked
    ), claimed as (
        insert into werdy_private.flag_scan_progress(owner, picked_at, lease)
            select owner, now_ms, pg_catalog.gen_random_uuid() from picked
            on conflict (owner) do update set picked_at = excluded.picked_at, lease = excluded.lease
            returning owner, lease
    )
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'owner', p.owner, 'cohort', p.cohort_id, 'lease', c.lease,
        'head', coalesce(h.last_sequence, 0)::text,
        'plan_hash', pg_catalog.md5(pg_catalog.jsonb_build_array(
            p.first_day, p.boundaries, settings - 'now_ms')::text),
        'input', settings || pg_catalog.jsonb_build_object(
            'plan', pg_catalog.jsonb_build_object('first_day', p.first_day, 'boundaries', p.boundaries))
        )), '[]'::jsonb) into scans
    from picked p join claimed c on p.owner = c.owner
    left join public.werdy_sync_heads h on h.owner = p.owner;
    return scans;
end $$;

-- This uses the same stream format as WatchView. The head is fixed per scan.
create or replace function public.werdy_flag_scan_page(student uuid, after_cursor bigint, scan_head bigint)
returns jsonb language sql stable security definer set search_path = '' as $$
    select pg_catalog.jsonb_build_object(
        'changes', coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
            'pending', werdy_private.cohort_pending(c.item),
            'stamp', pg_catalog.jsonb_build_object('received_at', c.received_at, 'sequence', c.sequence)
            ) order by c.sequence), '[]'::jsonb),
        'cursor', coalesce(pg_catalog.max(c.sequence), after_cursor))
    from (select stream as item, stream.received_at, stream.sequence from public.werdy_sync_changes stream
        where stream.owner = student and stream.sequence > after_cursor and stream.sequence <= scan_head
        order by stream.sequence limit 500) c
$$;

create or replace function public.werdy_flag_scan_finish(
    student uuid, cohort uuid, scan_lease uuid, scan_head bigint, plan_hash text,
    finished_day integer, run_start integer, qualified_day integer)
returns boolean language plpgsql volatile security definer set search_path = '' as $$
declare
    earlier_start integer;
    earlier_end integer;
    current_head bigint;
    current_plan_hash text;
    observed_at bigint := werdy_private.cohort_server_time();
begin
    -- A cohort move locks the cohort, then head, then membership.
    perform 1 from public.werdy_cohorts c where c.id = cohort for share;
    if not found then return false; end if;
    select h.last_sequence into current_head from public.werdy_sync_heads h where h.owner = student for share;
    perform 1 from public.werdy_cohort_students s
        where s.owner = student and s.cohort_id = cohort for share;
    if not found then return false; end if;
    select f.warned_run_start, f.last_flagged_day into earlier_start, earlier_end
        from werdy_private.flag_scan_progress f
        where f.owner = student and f.lease = scan_lease for update;
    if not found then return false; end if;
    select pg_catalog.md5(pg_catalog.jsonb_build_array(
        p.first_day, p.boundaries, werdy_private.cohort_flag_settings() - 'now_ms')::text) into current_plan_hash
        from werdy_private.day_boundary_plans p where p.owner = student for share;
    if coalesce(current_head, 0) is distinct from scan_head or current_plan_hash is distinct from plan_hash then
        return false;
    end if;
    if run_start is null then return true; end if;
    if finished_day is null or run_start > finished_day
        or (qualified_day is not null and qualified_day not between run_start and finished_day) then
        raise exception 'invalid flag run' using errcode = '22023';
    end if;

    update werdy_private.flag_scan_progress f set last_flagged_day = greatest(f.last_flagged_day, finished_day)
        where f.owner = student;
    -- A shortened run may have already qualified on the previous scan. A run
    -- clipped by the scan limit has no known qualifying day.
    if earlier_start is not null and
        (run_start <= earlier_start or qualified_day is null or qualified_day <= earlier_end) then
        return true;
    end if;
    update werdy_private.flag_scan_progress f set warned_run_start = run_start
        where f.owner = student;

    with recipients(person) as (
        select student union select w.watcher from public.werdy_cohort_watchers w where w.cohort_id = cohort
    ), notices as (
        insert into werdy_private.flag_warning_notices(student, cohort, recipient, run_start, created_at)
            select student, cohort, person, run_start, observed_at from recipients
            where werdy_private.flag_warnings_enabled(person)
            on conflict do nothing returning id, recipient
    )
    insert into werdy_private.flag_push_outbox(notice, subscription)
        select n.id, s.id from notices n join public.werdy_push_subscriptions s on s.owner = n.recipient
        join werdy_private.flag_push_subscribers p on p.subscription = s.id and p.owner = n.recipient
        on conflict do nothing;
    return true;
end $$;

-- Push carries a generic warning. Names, deeds and notes stay in the app.
create or replace function public.werdy_flag_push_claim(max_rows integer)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    now_ms bigint := werdy_private.cohort_server_time();
    deliveries jsonb;
begin
    if max_rows is null or max_rows not between 1 and 500 then
        raise exception 'invalid warning push limit' using errcode = '22023';
    end if;
    delete from werdy_private.flag_push_outbox o using werdy_private.flag_warning_notices n
        where n.id = o.notice and (n.dismissed
            or (o.attempts >= 4 and o.available_at <= now_ms)
            or not werdy_private.flag_may_receive(n.recipient, n.student, n.cohort)
            or not exists (select 1 from public.werdy_push_subscriptions s
                where s.id = o.subscription and s.owner = n.recipient));
    with picked as (
        select o.notice, o.subscription, n.recipient, n.student from werdy_private.flag_push_outbox o
        join werdy_private.flag_warning_notices n on n.id = o.notice
        where o.available_at <= now_ms and o.attempts < 4
            and not n.dismissed and werdy_private.flag_may_receive(n.recipient, n.student, n.cohort)
        order by n.created_at, o.notice, o.subscription limit max_rows for update of o skip locked
    ), claimed as (
        update werdy_private.flag_push_outbox o
            set lease = pg_catalog.gen_random_uuid(),
                available_at = now_ms + (60000 * (1 << o.attempts)),
                attempts = o.attempts + 1
            from picked p
            where p.notice = o.notice and p.subscription = o.subscription
            returning o.notice, o.subscription, o.lease
    )
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'notice', c.notice, 'lease', c.lease, 'subscription', s.id,
        'endpoint', s.endpoint, 'p256dh', s.p256dh, 'auth', s.auth,
        'title', case when recipient_language.code = 'en' then 'werdy' else 'وِردي' end,
        'body', case when recipient_language.code = 'en' and p.student = p.recipient then 'Open werdy to check your recent days.'
            when recipient_language.code = 'en' then 'A student needs your attention. Open Support to see who.'
            when p.student = p.recipient then 'افتح وِردي لمراجعة تسجيل الأيام الأخيرة.'
            else 'طالب يحتاج متابعتك. افتح صفحة الدعم لمعرفة من هو.' end,
        'topic', pg_catalog.replace(p.notice::text, '-', '')
        )), '[]'::jsonb) into deliveries
    from picked p join claimed c on c.notice = p.notice and c.subscription = p.subscription
    join public.werdy_push_subscriptions s on s.id = c.subscription and s.owner = p.recipient
    join werdy_private.flag_push_subscribers subscriber on subscriber.subscription = s.id and subscriber.owner = p.recipient
    left join lateral (
        select stream.pending #>> '{change,Setting,Language}' as code
            from public.werdy_sync_changes stream
            where stream.owner = p.recipient and stream.pending #> '{change,Setting}' ? 'Language'
            order by stream.sequence desc limit 1
    ) recipient_language on true;
    return deliveries;
end $$;

-- A failed attempt keeps its row. The next lease retries with the same
-- browser topic so a repeated delivery can replace a pending notification.
create or replace function public.werdy_flag_push_ack(notice_id uuid, subscription_id uuid, lease_id uuid)
returns void language sql volatile security definer set search_path = '' as $$
    delete from werdy_private.flag_push_outbox o
    where o.notice = notice_id and o.subscription = subscription_id and o.lease = lease_id
$$;

create or replace function werdy_private.request_flag_scan()
returns void language plpgsql volatile set search_path = '' as $$
declare
    project_url text;
    cron_secret text;
begin
    select decrypted_secret into project_url from vault.decrypted_secrets where name = 'werdy_push_project_url';
    select decrypted_secret into cron_secret from vault.decrypted_secrets where name = 'werdy_push_cron_secret';
    if project_url is null or cron_secret is null then return; end if;
    perform net.http_post(url := project_url || '/functions/v1/flag-scan',
        headers := pg_catalog.jsonb_build_object('Content-Type', 'application/json', 'Authorization', 'Bearer ' || cron_secret),
        body := '{}'::jsonb, timeout_milliseconds := 55000);
end $$;

select cron.schedule('werdy-flag-scan', '* * * * *', 'select werdy_private.request_flag_scan()');

revoke all on function werdy_private.flag_warnings_enabled(uuid), werdy_private.flag_may_receive(uuid,uuid,uuid),
    werdy_private.request_flag_scan() from public, anon, authenticated;
revoke all on function public.werdy_flag_warnings(), public.werdy_flag_warning_preference(boolean),
    public.werdy_flag_warning_dismiss(uuid), public.werdy_flag_push_subscribe(jsonb),
    public.werdy_flag_push_registered(text), public.werdy_push_stop_reminders(text),
    public.werdy_flag_scan_claim(integer), public.werdy_flag_scan_page(uuid,bigint,bigint),
    public.werdy_flag_scan_finish(uuid,uuid,uuid,bigint,text,integer,integer,integer),
    public.werdy_flag_push_claim(integer), public.werdy_flag_push_ack(uuid,uuid,uuid)
    from public, anon, authenticated;
grant execute on function public.werdy_flag_warnings(), public.werdy_flag_warning_preference(boolean),
    public.werdy_flag_warning_dismiss(uuid), public.werdy_flag_push_subscribe(jsonb),
    public.werdy_flag_push_registered(text), public.werdy_push_stop_reminders(text) to authenticated;
grant execute on function public.werdy_flag_scan_claim(integer), public.werdy_flag_scan_page(uuid,bigint,bigint),
    public.werdy_flag_scan_finish(uuid,uuid,uuid,bigint,text,integer,integer,integer),
    public.werdy_flag_push_claim(integer), public.werdy_flag_push_ack(uuid,uuid,uuid)
    to service_role;

notify pgrst, 'reload schema';
commit;

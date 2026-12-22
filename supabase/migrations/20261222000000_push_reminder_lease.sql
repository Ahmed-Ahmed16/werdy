-- Prayer reminders were deleted the moment push-send claimed them, before it
-- tried to deliver them. So any failure after the claim lost the reminder for
-- good: a busy push service (429 or 5xx), a network error, a timeout, or a run
-- that stopped early. push-send already marked those replies "retry", but
-- nothing ever retried them.
--
-- Now a claim leases the row instead. push-send deletes it (ack) after a
-- delivery or a final refusal, and frees it (release) after a reply worth
-- retrying, so the run at the start of the next minute tries again. A lease
-- that nobody acks or frees ends after two minutes, so a run that died is
-- retried too. Retries stop after five attempts, and the old rule still drops
-- a reminder 15 minutes after its time.
--
-- The old werdy_push_claim_due still deletes at claim, so the push-send that
-- runs until the new one deploys keeps working. It now skips rows under a
-- lease, so an old and a new sender never send the same reminder. Safe to
-- rerun.
begin;

alter table public.werdy_push_reminders add column if not exists lease uuid;
alter table public.werdy_push_reminders add column if not exists leased_until timestamptz;
alter table public.werdy_push_reminders
    add column if not exists attempts smallint not null default 0;

create or replace function public.werdy_push_lease_due(max_rows integer)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    cutoff timestamptz := pg_catalog.clock_timestamp();
    leased jsonb;
begin
    if max_rows is null or max_rows not between 1 and 500 then
        raise exception 'invalid claim limit' using errcode = '22023';
    end if;
    delete from public.werdy_push_reminders r
        where r.send_at < cutoff - interval '15 minutes'
            or (r.attempts >= 5 and (r.leased_until is null or r.leased_until <= cutoff));
    with picked as (
        select r.subscription, r.reminder
        from public.werdy_push_reminders r
        where r.send_at <= cutoff and r.attempts < 5
            and (r.leased_until is null or r.leased_until <= cutoff)
        order by r.send_at, r.subscription, r.reminder
        limit max_rows for update of r skip locked
    ), updated as (
        update public.werdy_push_reminders r
            set lease = pg_catalog.gen_random_uuid(),
                leased_until = cutoff + interval '2 minutes',
                attempts = r.attempts + 1
            from picked p, public.werdy_push_subscriptions s
            where r.subscription = p.subscription and r.reminder = p.reminder
                and s.id = r.subscription
            returning r.subscription, r.reminder, r.send_at, r.title, r.body, r.topic,
                r.lease, r.attempts, s.endpoint, s.p256dh, s.auth
    )
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'subscription', u.subscription, 'reminder', u.reminder, 'send_at', u.send_at,
        'title', u.title, 'body', u.body, 'topic', u.topic, 'endpoint', u.endpoint,
        'p256dh', u.p256dh, 'auth', u.auth, 'lease', u.lease, 'attempt', u.attempts)
        order by u.send_at, u.subscription, u.reminder), '[]'::jsonb)
        into leased from updated u;
    return leased;
end $$;

create or replace function public.werdy_push_claim_due(max_rows integer default 100)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    cutoff timestamptz := pg_catalog.clock_timestamp();
    claimed jsonb;
begin
    if max_rows is null or max_rows not between 1 and 500 then
        raise exception 'invalid claim limit' using errcode = '22023';
    end if;
    delete from public.werdy_push_reminders r where r.send_at < cutoff - interval '15 minutes';
    with picked as (
        select r.subscription, r.reminder
        from public.werdy_push_reminders r
        where r.send_at <= cutoff
            and (r.leased_until is null or r.leased_until <= cutoff)
        order by r.send_at, r.subscription, r.reminder
        limit max_rows for update of r skip locked
    ), deleted as (
        delete from public.werdy_push_reminders r
        using picked p, public.werdy_push_subscriptions s
        where r.subscription = p.subscription and r.reminder = p.reminder
            and r.subscription = s.id
        returning r.subscription, r.reminder, r.send_at, r.title, r.body, r.topic,
            s.endpoint, s.p256dh, s.auth
    )
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'subscription', d.subscription, 'reminder', d.reminder, 'send_at', d.send_at,
        'title', d.title, 'body', d.body, 'topic', d.topic, 'endpoint', d.endpoint,
        'p256dh', d.p256dh, 'auth', d.auth)
        order by d.send_at, d.subscription, d.reminder), '[]'::jsonb)
        into claimed from deleted d;
    return claimed;
end $$;

-- Delivered, or refused for good: the reminder is done. A row the app
-- replaced since the claim has no lease, so it is kept.
create or replace function public.werdy_push_ack(subscription_id uuid, reminder_id text, lease_id uuid)
returns void language sql volatile security definer set search_path = '' as $$
    delete from public.werdy_push_reminders r
    where r.subscription = subscription_id and r.reminder = reminder_id and r.lease = lease_id
$$;

-- Worth another try. The row comes free at the start of the next minute, so
-- the next run claims it again but this run, which claims in a loop, does not.
create or replace function public.werdy_push_release(subscription_id uuid, reminder_id text, lease_id uuid)
returns void language sql volatile security definer set search_path = '' as $$
    update public.werdy_push_reminders r
    set leased_until = pg_catalog.date_trunc('minute', pg_catalog.clock_timestamp()) + interval '1 minute'
    where r.subscription = subscription_id and r.reminder = reminder_id and r.lease = lease_id
$$;

revoke all on function public.werdy_push_lease_due(integer),
    public.werdy_push_ack(uuid, text, uuid), public.werdy_push_release(uuid, text, uuid)
    from public, anon, authenticated;
grant execute on function public.werdy_push_lease_due(integer),
    public.werdy_push_ack(uuid, text, uuid), public.werdy_push_release(uuid, text, uuid)
    to service_role;
notify pgrst, 'reload schema';
commit;

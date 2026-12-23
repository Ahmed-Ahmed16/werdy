-- Run as database owner after all migrations. Everything rolls back.
-- A leased prayer reminder stays until push-send acks it, comes back after a
-- release or a lapsed lease, and stops after five attempts.
begin;
create temporary table lease_test(owner_id uuid, sub_id uuid);
insert into lease_test values(pg_catalog.gen_random_uuid(), null);
grant select on lease_test to service_role;
insert into auth.users(id, email) select owner_id, 'lease@push.test' from lease_test;
with s as (
    insert into public.werdy_push_subscriptions(owner, endpoint, p256dh, auth)
        select owner_id, 'https://fcm.googleapis.com/lease', 'key_1', 'auth_1' from lease_test
        returning id
)
update lease_test set sub_id = (select id from s);
insert into public.werdy_push_reminders(subscription, reminder, send_at, title, body, topic)
    select sub_id, due.reminder, pg_catalog.clock_timestamp() - due.age, 'Due', 'Send', due.topic
    from lease_test cross join (values
        ('first', interval '2 minutes', 'first_1'),
        ('second', interval '1 minute', 'second_1'),
        ('later', interval '-10 minutes', 'later_1'),
        ('expired', interval '16 minutes', 'expired_1')
    ) as due(reminder, age, topic);

set local role service_role;
do $$
declare
    leased jsonb;
    invalid_limit integer;
    rejected boolean;
begin
    foreach invalid_limit in array array[0, 501, null::integer] loop
        rejected := false;
        begin perform public.werdy_push_lease_due(invalid_limit);
            exception when invalid_parameter_value then rejected := true; end;
        if not rejected then raise exception 'invalid lease limit accepted'; end if;
    end loop;
    leased := public.werdy_push_lease_due(20);
    if pg_catalog.jsonb_array_length(leased) is distinct from 2
        or leased->0->>'reminder' is distinct from 'first'
        or leased->1->>'reminder' is distinct from 'second'
        or leased->0->>'endpoint' is distinct from 'https://fcm.googleapis.com/lease'
        or leased->0->>'p256dh' is distinct from 'key_1'
        or leased->0->>'auth' is distinct from 'auth_1'
        or leased->0->>'topic' is distinct from 'first_1'
        or leased->0->>'attempt' is distinct from '1'
        or pg_catalog.jsonb_typeof(leased->0->'lease') is distinct from 'string' then
        raise exception 'first lease returned wrong rows: %', leased;
    end if;
    -- Leased rows are not offered again while the lease holds.
    if public.werdy_push_lease_due(20) is distinct from '[]'::jsonb then
        raise exception 'a held lease was offered again';
    end if;
    -- The old claim, kept for the sender that runs until the new one
    -- deploys, must not take a leased row either.
    if public.werdy_push_claim_due(20) is distinct from '[]'::jsonb then
        raise exception 'the old claim took a leased row';
    end if;
    -- A wrong lease id changes nothing.
    perform public.werdy_push_ack((leased->0->>'subscription')::uuid, 'first', pg_catalog.gen_random_uuid());
    perform public.werdy_push_release((leased->1->>'subscription')::uuid, 'second', pg_catalog.gen_random_uuid());
    if public.werdy_push_lease_due(20) is distinct from '[]'::jsonb then
        raise exception 'a wrong lease id freed or removed a row';
    end if;
    -- Delivered: gone. Retry: freed from the next minute.
    perform public.werdy_push_ack((leased->0->>'subscription')::uuid, 'first', (leased->0->>'lease')::uuid);
    perform public.werdy_push_release((leased->1->>'subscription')::uuid, 'second', (leased->1->>'lease')::uuid);
end $$;
reset role;

do $$
begin
    if exists(select 1 from public.werdy_push_reminders where reminder = 'first') then
        raise exception 'ack kept the delivered reminder';
    end if;
    if not exists(select 1 from public.werdy_push_reminders where reminder = 'second'
        and leased_until = pg_catalog.date_trunc('minute', pg_catalog.clock_timestamp()) + interval '1 minute') then
        raise exception 'release did not free the reminder at the next minute';
    end if;
    if exists(select 1 from public.werdy_push_reminders where reminder = 'expired') then
        raise exception 'lease kept an expired reminder';
    end if;
    if not exists(select 1 from public.werdy_push_reminders where reminder = 'later' and lease is null) then
        raise exception 'lease touched a future reminder';
    end if;
end $$;

-- The released row is not offered in the same minute.
set local role service_role;
do $$
begin
    if public.werdy_push_lease_due(20) is distinct from '[]'::jsonb then
        raise exception 'a released reminder came back in the same run';
    end if;
end $$;
reset role;

-- The next minute: the released row comes back with its second attempt.
update public.werdy_push_reminders set leased_until = pg_catalog.clock_timestamp() - interval '1 second'
    where reminder = 'second';
set local role service_role;
do $$
declare leased jsonb := public.werdy_push_lease_due(20);
begin
    if pg_catalog.jsonb_array_length(leased) is distinct from 1
        or leased->0->>'reminder' is distinct from 'second'
        or leased->0->>'attempt' is distinct from '2' then
        raise exception 'a released reminder was not offered again: %', leased;
    end if;
end $$;
reset role;

-- A lease nobody acked or released lapses and the reminder comes back, up to
-- five attempts in all. Then it is dropped.
update public.werdy_push_reminders set leased_until = pg_catalog.clock_timestamp() - interval '1 second',
    attempts = 4 where reminder = 'second';
set local role service_role;
do $$
declare leased jsonb := public.werdy_push_lease_due(20);
begin
    if pg_catalog.jsonb_array_length(leased) is distinct from 1
        or leased->0->>'attempt' is distinct from '5' then
        raise exception 'a lapsed lease was not offered again: %', leased;
    end if;
end $$;
reset role;
update public.werdy_push_reminders set leased_until = pg_catalog.clock_timestamp() - interval '1 second'
    where reminder = 'second';
set local role service_role;
do $$
begin
    if public.werdy_push_lease_due(20) is distinct from '[]'::jsonb then
        raise exception 'a reminder was offered after five attempts';
    end if;
end $$;
reset role;
do $$
begin
    if exists(select 1 from public.werdy_push_reminders where reminder = 'second') then
        raise exception 'an exhausted reminder was kept';
    end if;
end $$;

-- A replace by the app drops the lease, so an old ack keeps the new row.
create temporary table old_lease(subscription uuid, lease uuid);
grant select, insert on old_lease to service_role;
update public.werdy_push_reminders set send_at = pg_catalog.clock_timestamp() - interval '1 minute'
    where reminder = 'later';
set local role service_role;
insert into old_lease
    select (item->>'subscription')::uuid, (item->>'lease')::uuid
    from pg_catalog.jsonb_array_elements(public.werdy_push_lease_due(20)) item;
reset role;
do $$
begin
    if (select pg_catalog.count(*) from old_lease) <> 1 then
        raise exception 'later reminder was not leased';
    end if;
end $$;
-- The app replaces the row: same id, no lease.
delete from public.werdy_push_reminders where reminder = 'later';
insert into public.werdy_push_reminders(subscription, reminder, send_at, title, body, topic)
    select subscription, 'later', pg_catalog.clock_timestamp(), 'New', 'Copy', 'later_1' from old_lease;
set local role service_role;
select public.werdy_push_ack(subscription, 'later', lease) from old_lease;
reset role;
do $$
begin
    if not exists(select 1 from public.werdy_push_reminders where reminder = 'later' and title = 'New') then
        raise exception 'an old ack removed a replaced reminder';
    end if;
end $$;

do $$
begin
    if pg_catalog.has_function_privilege('authenticated','public.werdy_push_lease_due(integer)','execute')
        or pg_catalog.has_function_privilege('anon','public.werdy_push_lease_due(integer)','execute')
        or pg_catalog.has_function_privilege('authenticated','public.werdy_push_ack(uuid,text,uuid)','execute')
        or pg_catalog.has_function_privilege('anon','public.werdy_push_ack(uuid,text,uuid)','execute')
        or pg_catalog.has_function_privilege('authenticated','public.werdy_push_release(uuid,text,uuid)','execute')
        or pg_catalog.has_function_privilege('anon','public.werdy_push_release(uuid,text,uuid)','execute')
        or not pg_catalog.has_function_privilege('service_role','public.werdy_push_lease_due(integer)','execute') then
        raise exception 'push lease grants are wrong';
    end if;
end $$;
rollback;

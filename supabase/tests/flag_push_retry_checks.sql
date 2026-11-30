begin;

create temporary table final_push_attempt(notice uuid, subscription uuid);
grant select on final_push_attempt to service_role;
insert into auth.users(id, email)
    values ('c7a74b30-cb56-4ae4-944b-000000000001', 'flag-push-retry@boundary.test');
insert into public.werdy_cohorts(name) values ('Flag push retry cohort');
with browser as (
    insert into public.werdy_push_subscriptions(owner, endpoint, p256dh, auth)
        values ('c7a74b30-cb56-4ae4-944b-000000000001',
            'https://fcm.googleapis.com/send/flag-push-retry', 'test_key', 'test_secret')
        returning id, owner
), subscriber as (
    insert into werdy_private.flag_push_subscribers(subscription, owner)
        select id, owner from browser returning subscription, owner
), warning as (
    insert into werdy_private.flag_warning_notices(student, cohort, recipient, run_start, created_at)
        select subscriber.owner, cohort.id, subscriber.owner, 20000, werdy_private.cohort_server_time()
        from subscriber cross join public.werdy_cohorts cohort where cohort.name = 'Flag push retry cohort'
        returning id
)
insert into final_push_attempt select warning.id, subscriber.subscription from warning cross join subscriber;
insert into werdy_private.flag_push_outbox(notice, subscription, attempts)
    select notice, subscription, 3 from final_push_attempt;

set local role service_role;
do $$
declare claims jsonb := public.werdy_flag_push_claim(20);
begin
    if jsonb_array_length(claims) <> 1 or claims->0->>'notice' is distinct from
        (select notice::text from final_push_attempt) then
        raise exception 'fourth delivery attempt was not offered';
    end if;
end $$;
reset role;
-- Simulate the final lease expiring without an acknowledgement.
update werdy_private.flag_push_outbox set available_at = 0
    where notice = (select notice from final_push_attempt);
set local role service_role;
do $$
begin
    if public.werdy_flag_push_claim(20) is distinct from '[]'::jsonb then
        raise exception 'an exhausted warning delivery was claimed again';
    end if;
end $$;
reset role;
do $$
begin
    if exists (select 1 from werdy_private.flag_push_outbox
        where notice = (select notice from final_push_attempt)) then
        raise exception 'exhausted warning delivery still queued';
    end if;
    if not exists (select 1 from werdy_private.flag_push_subscribers s
        join final_push_attempt t on t.subscription = s.subscription)
        or not exists (select 1 from werdy_private.flag_warning_notices n
            join final_push_attempt t on t.notice = n.id) then
        raise exception 'exhausting push attempts removed the registration or in app warning';
    end if;
end $$;

rollback;

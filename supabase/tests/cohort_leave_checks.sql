-- A student leaves their cohort (#300). Leaving also ends the access of
-- every mentor of that cohort; a follower outside the cohort keeps theirs.
-- Run as the database owner after every migration. Everything rolls back.
begin;
set local request.jwt.claim.sub = '';
create temporary table lu(name text primary key, id uuid not null);
grant select on lu to authenticated;
insert into lu select n, pg_catalog.gen_random_uuid() from unnest(array['s','m','m2','m3','f','o']) as n;
insert into auth.users(id, email) select id, name || '@leave.test' from lu;
insert into lu values ('k', werdy_private.cohort_create('Leaving cohort'));
insert into lu values ('k2', werdy_private.cohort_create('Next cohort'));
select werdy_private.cohort_appoint('Leaving cohort', 'm@leave.test');
select werdy_private.cohort_appoint('Next cohort', 'm@leave.test');
select werdy_private.cohort_appoint('Leaving cohort', 'm2@leave.test');
select werdy_private.cohort_appoint('Leaving cohort', 'm3@leave.test');

create function public.test_as_leave(who text) returns void language sql as $$
    select pg_catalog.set_config('request.jwt.claims',
        pg_catalog.jsonb_build_object('sub', id, 'role', 'authenticated')::text, true)
    from lu where name = who
$$;
grant execute on function public.test_as_leave(text) to authenticated;
create function public.test_refused(stmt text, expected text) returns void
language plpgsql as $$
begin
    begin
        execute stmt;
    exception when others then
        if sqlstate = expected then return; end if;
        raise exception 'wrong error % (wanted %) for: %', sqlstate, expected, stmt;
    end;
    raise exception 'was not refused: %', stmt;
end $$;
grant execute on function public.test_refused(text, text) to authenticated, anon;
set local role authenticated;

-- s asks m (with cohort consent), m2 (with cohort consent) and f (a plain
-- follow) to watch s. Each accepts; m puts s in the cohort.
select public.test_as_leave('s');
select public.werdy_request_send('m@leave.test', 'watch_me', true);
select public.werdy_request_send('m2@leave.test', 'watch_me', true);
select public.werdy_request_send('f@leave.test', 'watch_me');
select public.test_as_leave('m');
select public.werdy_request_accept((public.werdy_request_incoming_with_consent()->0->>'id')::uuid, true);
select public.werdy_cohort_set_student((select id from lu where name = 's'), (select id from lu where name = 'k'));
select public.werdy_cohort_push((select id from lu where name = 'k'), '[
    {"install":"cohort_leave","operation":1,"change":{"Deed":{"id":{"install":"cohort_leave","sequence":1},
        "row":{"created_on":20754,"archived_from":null,"past_archives":[],"name":{"text":"Read a page"},"starter_key":null}}}},
    {"install":"cohort_leave","operation":2,"change":{"Rule":{"id":{"install":"cohort_leave","sequence":1},
        "from_day":20754,"rule":{"schedule":"every_day","target":null,"category":"quran","slot":"morning"}}}}
]');
select public.test_as_leave('m2');
select public.werdy_request_accept((public.werdy_request_incoming_with_consent()->0->>'id')::uuid, true);
select public.test_as_leave('f');
select public.werdy_request_accept((public.werdy_request_incoming_with_consent()->0->>'id')::uuid, false);

-- m, who also runs k2, invites s by code to join k2 as a student. Leaving k
-- must keep this invitation: it is the reason s leaves.
create temporary table lv(name text primary key, value text);
grant select, insert on lv to authenticated;
select public.test_as_leave('s');
do $$ begin insert into lv values ('s_code', public.werdy_code_mine()->>'code'); end $$;
select public.test_as_leave('m');
select public.werdy_code_request((select value from lv where name = 's_code'), 'student',
    (select id from lu where name = 'k2'));
-- A third mentor, who has no share, asks for a view. Leaving cancels it.
select public.test_as_leave('m3');
select public.werdy_code_request((select value from lv where name = 's_code'), 'view', null);

-- Someone in no cohort may call it: nothing changes.
select public.test_as_leave('o');
do $$
begin
    if public.werdy_cohort_leave((select id from lu where name = 'k'))->>'ok' is distinct from 'true' then
        raise exception 'leaving with no cohort should be a no op';
    end if;
end $$;

select public.test_as_leave('s');
do $$
begin
    -- A stale confirmation for a different cohort must leave membership intact.
    perform public.test_refused(format('select public.werdy_cohort_leave(%L)',
        (select id from lu where name = 'k2')), '40001');
    if public.werdy_cohort_leave((select id from lu where name = 'k'))->>'ok' is distinct from 'true' then
        raise exception 'leaving the cohort failed';
    end if;
    if not exists (
        select 1 from jsonb_array_elements(public.werdy_sync_pull(0)->'changes') e
        where e #>> '{pending,change,Deed,id,install}' = 'cohort_leave'
            and e #>> '{pending,change,Deed,row,cohort_deed,name,text}' = 'Read a page'
            and e #>> '{pending,change,Deed,row,cohort_deed,cohort_locked}' = 'false'
    ) then
        raise exception 'the student did not receive the unlocked deed';
    end if;
    -- Twice is fine.
    if public.werdy_cohort_leave((select id from lu where name = 'k'))->>'ok' is distinct from 'true' then
        raise exception 'leaving twice failed';
    end if;
    -- Only f still watches s.
    if (select pg_catalog.array_agg(e->>'email' order by e->>'email')
        from pg_catalog.jsonb_array_elements(public.werdy_share_watchers()) e) is distinct from array['f@leave.test'] then
        raise exception 'after leaving, watchers are %', public.werdy_share_watchers();
    end if;
    if not exists (select 1 from pg_catalog.jsonb_array_elements(public.werdy_request_incoming_with_consent()) e
        where e->>'role' = 'student' and e->>'cohort_id' = (select id::text from lu where name = 'k2')) then
        raise exception 'leaving dropped the invitation to the next cohort: %', public.werdy_request_incoming_with_consent();
    end if;
    if exists (select 1 from pg_catalog.jsonb_array_elements(public.werdy_request_incoming_with_consent()) e
        where e->>'role' = 'view') then
        raise exception 'a mentor''s view request survived the leave';
    end if;
end $$;
reset role;

do $$
declare s uuid := (select id from lu where name = 's');
begin
    if exists (select 1 from public.werdy_cohort_students c where c.owner = s) then
        raise exception 's is still in the cohort';
    end if;
    if exists (select 1 from werdy_private.cohort_locks l where l.owner = s) then
        raise exception 's still has cohort locks';
    end if;
end $$;

-- m no longer reads s.
set local role authenticated;
select public.test_as_leave('m');
do $$
begin
    perform public.test_refused(format('select public.werdy_watch_pull(%L, 0, 5)',
        (select id from lu where name = 's')), '42501');
end $$;

-- Only a signed in user may call it.
reset role;
set local role anon;
do $$
begin
    perform public.test_refused('select public.werdy_cohort_leave(null)', '42501');
end $$;
rollback;

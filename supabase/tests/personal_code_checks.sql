-- One personal code per person (settings redesign, 2026-12-01). Run as the
-- database owner after every migration. Everything rolls back.
--
-- What these checks prove:
-- * each person has one code that stays the same until they renew it;
-- * entering a code only sends a request, nothing is shared before the accept;
-- * the person who follows chooses view only, student of a cohort, or co
--   mentor, and only a mentor of that cohort can choose the last two;
-- * the code owner only accepts or declines, and cannot change the choice;
-- * an email invite to follow me lets the follower choose on accept;
-- * wrong codes are rate limited, and a renewed code retires the old one.
begin;
set local request.jwt.claim.sub = '';

create temporary table pu(name text primary key, id uuid not null);
grant select on pu to authenticated;
create temporary table pv(name text primary key, value text);
grant select, insert, update on pv to authenticated;
insert into pu select n, pg_catalog.gen_random_uuid()
    from unnest(array['s','m','f','c','t','x']) as n;
insert into auth.users(id, email) select id, name || '@code.test' from pu;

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
grant execute on function public.test_refused(text, text) to authenticated;

-- Switches the caller. Only the test owner can create it; authenticated runs it.
create function public.test_as(who text) returns void
language sql as $$
    select pg_catalog.set_config('request.jwt.claims',
        pg_catalog.jsonb_build_object('sub', id, 'role', 'authenticated')::text, true)
    from pu where name = who
$$;
grant execute on function public.test_as(text) to authenticated;

-- m runs two cohorts. x runs none.
insert into pv values ('k1', werdy_private.cohort_create('Code cohort one')::text);
insert into pv values ('k2', werdy_private.cohort_create('Code cohort two')::text);
select werdy_private.cohort_appoint('Code cohort one', 'm@code.test');
select werdy_private.cohort_appoint('Code cohort two', 'm@code.test');

set local role authenticated;

-- Signed out callers are refused.
do $$
begin
    perform public.test_refused('select public.werdy_code_mine()', '42501');
end $$;

-- 1. One code per person, stable until renewed.
select public.test_as('s');
do $$
declare first text; again text;
begin
    first := public.werdy_code_mine()->>'code';
    if first !~ '^[A-HJ-NP-Z2-9]{10}$' then raise exception 'code shape wrong: %', first; end if;
    again := public.werdy_code_mine()->>'code';
    if again <> first then raise exception 'code changed without renew'; end if;
    insert into pv values ('s_code', first);
end $$;

-- 2. A code only sends a request. Nothing is shared before the accept.
select public.test_as('f');
do $$
declare s_code text := (select value from pv where name = 's_code'); reply jsonb;
begin
    reply := public.werdy_code_request(s_code, 'view', null);
    if not (reply->>'ok')::boolean then raise exception 'view request by code failed'; end if;
    if public.werdy_share_watched() <> '[]'::jsonb then raise exception 'a code granted access'; end if;
    -- The code typed in lower case with a dash finds the same person: the
    -- second request is refused as a duplicate of the first.
    perform public.test_refused(format('select public.werdy_code_request(%L, %L, null)',
        lower(substr(s_code, 1, 5)) || '-' || substr(s_code, 6), 'view'), '22023');
end $$;

-- 3. The owner sees the request with the follower's choice, and accepts it.
select public.test_as('s');
do $$
declare incoming jsonb := public.werdy_request_incoming_with_consent(); request jsonb;
begin
    if pg_catalog.jsonb_array_length(incoming) <> 1 then raise exception 'request not listed'; end if;
    request := incoming->0;
    if request->>'email' <> 'f@code.test' or request->>'role' <> 'view'
        or request->>'direction' <> 'watch_them' or request->>'cohort_name' is not null then
        raise exception 'request listed wrong: %', request;
    end if;
    if not (public.werdy_request_answer((request->>'id')::uuid, null, null)->>'ok')::boolean then
        raise exception 'accept failed';
    end if;
    if pg_catalog.jsonb_array_length(public.werdy_share_watchers()) <> 1 then
        raise exception 'accept did not share';
    end if;
end $$;
select public.test_as('f');
do $$
begin
    if pg_catalog.jsonb_array_length(public.werdy_share_watched()) <> 1 then
        raise exception 'f does not watch s after the accept';
    end if;
end $$;

-- 4. Bad choices are refused before any request is stored.
select public.test_as('x');
do $$
declare s_code text := (select value from pv where name = 's_code');
        k1 uuid := (select value::uuid from pv where name = 'k1');
begin
    perform public.test_refused(format('select public.werdy_code_request(%L, %L, null)', s_code, 'boss'), '22023');
    perform public.test_refused(format('select public.werdy_code_request(%L, %L, null)', s_code, 'student'), '22023');
    perform public.test_refused(format('select public.werdy_code_request(%L, %L, %L)', s_code, 'view', k1), '22023');
    -- x does not run k1, so x can not ask for a student or co mentor there.
    perform public.test_refused(format('select public.werdy_code_request(%L, %L, %L)', s_code, 'student', k1), '42501');
    perform public.test_refused(format('select public.werdy_code_request(%L, %L, %L)', s_code, 'co_mentor', k1), '42501');
    if public.werdy_request_outgoing() <> '[]'::jsonb then raise exception 'a refused request was stored'; end if;
end $$;

-- 5. The mentor chooses the cohort. The student can not change it.
select public.test_as('m');
do $$
declare s_code text := (select value from pv where name = 's_code');
        k1 uuid := (select value::uuid from pv where name = 'k1');
begin
    if not (public.werdy_code_request(s_code, 'student', k1)->>'ok')::boolean then
        raise exception 'student request failed';
    end if;
end $$;
select public.test_as('s');
do $$
declare request jsonb := public.werdy_request_incoming_with_consent()->0;
        k1 uuid := (select value::uuid from pv where name = 'k1');
        k2 uuid := (select value::uuid from pv where name = 'k2');
begin
    if request->>'role' <> 'student' or (request->>'cohort_id')::uuid <> k1
        or request->>'cohort_name' <> 'Code cohort one' then
        raise exception 'student request listed wrong: %', request;
    end if;
    -- s asks for view only; the mentor's choice wins.
    perform public.werdy_request_answer((request->>'id')::uuid, 'view', null);
    if (public.werdy_my_cohort()->>'id')::uuid is distinct from k1 then
        raise exception 'student not placed in the mentor''s cohort: %', public.werdy_my_cohort();
    end if;
end $$;
reset role;
do $$
begin
    if not exists (select 1 from public.werdy_shares sh join pu o on o.id = sh.owner and o.name = 's'
        join pu w on w.id = sh.watcher and w.name = 'm' where sh.cohort_consent) then
        raise exception 'mentor share has no cohort consent';
    end if;
end $$;
set local role authenticated;

-- 6. A mentor adds a co mentor by their code.
select public.test_as('c');
do $$ begin insert into pv values ('c_code', public.werdy_code_mine()->>'code'); end $$;
select public.test_as('m');
do $$
declare c_code text := (select value from pv where name = 'c_code');
        k1 uuid := (select value::uuid from pv where name = 'k1');
begin
    if not (public.werdy_code_request(c_code, 'co_mentor', k1)->>'ok')::boolean then
        raise exception 'co mentor request failed';
    end if;
end $$;
select public.test_as('c');
do $$
declare request jsonb := public.werdy_request_incoming_with_consent()->0;
        k1 uuid := (select value::uuid from pv where name = 'k1');
begin
    if request->>'role' <> 'co_mentor' then raise exception 'co mentor request listed wrong: %', request; end if;
    perform public.werdy_request_answer((request->>'id')::uuid, null, null);
    if not exists (select 1 from pg_catalog.jsonb_array_elements(public.werdy_cohort_mine()) e
        where (e->>'id')::uuid = k1) then
        raise exception 'co mentor not added: %', public.werdy_cohort_mine();
    end if;
end $$;

-- 7. An email invite to follow me: the follower chooses on accept.
-- t invites m by email; m makes t a student of k2.
select public.test_as('t');
do $$ begin perform public.werdy_request_send('m@code.test', 'watch_me'); end $$;
select public.test_as('m');
do $$
declare request jsonb;
        k2 uuid := (select value::uuid from pv where name = 'k2');
begin
    select e into request from pg_catalog.jsonb_array_elements(public.werdy_request_incoming_with_consent()) e
        where e->>'email' = 't@code.test';
    if request->>'role' is not null then raise exception 'email invite should leave the choice open'; end if;
    perform public.werdy_request_answer((request->>'id')::uuid, 'student', k2);
end $$;
select public.test_as('t');
do $$
declare k2 uuid := (select value::uuid from pv where name = 'k2');
begin
    if (public.werdy_my_cohort()->>'id')::uuid is distinct from k2 then
        raise exception 'email invite did not place t in k2';
    end if;
    -- t invites x, who runs no cohort: x can only choose view only.
    perform public.werdy_request_send('x@code.test', 'watch_me');
end $$;
select public.test_as('x');
do $$
declare request jsonb := public.werdy_request_incoming_with_consent()->0;
        k1 uuid := (select value::uuid from pv where name = 'k1');
begin
    perform public.test_refused(format('select public.werdy_request_answer(%L, %L, %L)',
        request->>'id', 'student', k1), '42501');
    perform public.test_refused(format('select public.werdy_request_answer(%L, %L, null)',
        request->>'id', 'co_mentor'), '22023');
    if not (public.werdy_request_answer((request->>'id')::uuid, 'view', null)->>'ok')::boolean then
        raise exception 'view accept failed';
    end if;
end $$;

-- 8. A student in another cohort is not moved by a request. The request stays.
select public.test_as('t');
do $$ begin insert into pv values ('t_code', public.werdy_code_mine()->>'code'); end $$;
select public.test_as('m');
do $$
declare t_code text := (select value from pv where name = 't_code');
        k1 uuid := (select value::uuid from pv where name = 'k1');
begin
    perform public.werdy_code_request(t_code, 'student', k1);
end $$;
select public.test_as('t');
do $$
declare request jsonb;
        k2 uuid := (select value::uuid from pv where name = 'k2');
begin
    select e into request from pg_catalog.jsonb_array_elements(public.werdy_request_incoming_with_consent()) e
        where e->>'role' = 'student';
    perform public.test_refused(format('select public.werdy_request_answer(%L, null, null)', request->>'id'), '22023');
    if (public.werdy_my_cohort()->>'id')::uuid is distinct from k2 then raise exception 'student was moved'; end if;
    if pg_catalog.jsonb_array_length(public.werdy_request_incoming_with_consent()) <> 1 then
        raise exception 'the refused request was lost';
    end if;
end $$;

-- 9. Renew retires the old code at once. Linked people stay linked.
select public.test_as('s');
do $$
declare old_code text := (select value from pv where name = 's_code'); new_code text;
begin
    new_code := public.werdy_code_renew()->>'code';
    if new_code = old_code or new_code !~ '^[A-HJ-NP-Z2-9]{10}$' then raise exception 'renew failed'; end if;
    if public.werdy_code_mine()->>'code' <> new_code then raise exception 'mine does not show the new code'; end if;
    if pg_catalog.jsonb_array_length(public.werdy_share_watchers()) < 2 then
        raise exception 'renew dropped existing links';
    end if;
end $$;
select public.test_as('x');
do $$
declare old_code text := (select value from pv where name = 's_code');
begin
    if (public.werdy_code_request(old_code, 'view', null)->>'ok')::boolean then
        raise exception 'the old code still works';
    end if;
end $$;

-- 10. Own code and wrong codes fail softly; ten wrong tries in an hour lock the caller out.
select public.test_as('c');
do $$
declare own text := (select value from pv where name = 'c_code'); i integer;
begin
    if (public.werdy_code_request(own, 'view', null)->>'ok')::boolean then raise exception 'own code accepted'; end if;
    for i in 1..10 loop
        perform public.werdy_code_request('ZZZZZZZZZZ', 'view', null);
    end loop;
end $$;
select public.test_as('s');
do $$ begin update pv set value = public.werdy_code_mine()->>'code' where name = 's_code'; end $$;
select public.test_as('c');
do $$
declare s_code text := (select value from pv where name = 's_code');
begin
    if (public.werdy_code_request(s_code, 'view', null)->>'ok')::boolean then
        raise exception 'rate limit did not hold';
    end if;
end $$;

-- 11. Deleting a person deletes their code.
select public.test_as('x');
do $$ begin perform public.werdy_code_mine(); end $$;
reset role;
do $$
begin
    if not exists (select 1 from werdy_private.personal_codes p join pu on pu.id = p.owner where pu.name = 'x') then
        raise exception 'x has no code to delete';
    end if;
    delete from auth.users u using pu where u.id = pu.id and pu.name = 'x';
    if exists (select 1 from werdy_private.personal_codes p join pu on pu.id = p.owner where pu.name = 'x') then
        raise exception 'code outlived its owner';
    end if;
end $$;

rollback;

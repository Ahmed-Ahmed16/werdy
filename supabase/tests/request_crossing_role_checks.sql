-- A request that carries a role (made with a personal code) is answered only
-- by its receiver through werdy_request_answer. A crossing email request must
-- not turn it into a plain share. Run as the database owner after every
-- migration. Everything rolls back.
begin;
set local request.jwt.claim.sub = '';
create temporary table cu(name text primary key, id uuid not null);
grant select on cu to authenticated;
create temporary table cv(name text primary key, value text);
grant select, insert on cv to authenticated;
insert into cu select n, pg_catalog.gen_random_uuid() from unnest(array['s','m']) as n;
insert into auth.users(id, email) select id, name || '@cross.test' from cu;
insert into cv values ('k', werdy_private.cohort_create('Crossing cohort')::text);
select werdy_private.cohort_appoint('Crossing cohort', 'm@cross.test');

create function public.test_as_cross(who text) returns void language sql as $$
    select pg_catalog.set_config('request.jwt.claims',
        pg_catalog.jsonb_build_object('sub', id, 'role', 'authenticated')::text, true)
    from cu where name = who
$$;
grant execute on function public.test_as_cross(text) to authenticated;
set local role authenticated;

select public.test_as_cross('s');
do $$ begin insert into cv values ('s_code', public.werdy_code_mine()->>'code'); end $$;

-- m asks, by s's code, to support s in cohort k.
select public.test_as_cross('m');
do $$
begin
    perform public.werdy_code_request((select value from cv where name = 's_code'), 'student',
        (select value::uuid from cv where name = 'k'));
end $$;

-- s, by email, asks m to watch s: the opposite direction. This must not
-- answer m's student request as a plain share.
select public.test_as_cross('s');
do $$
begin
    perform public.werdy_request_send('m@cross.test', 'watch_me');
    if not exists (select 1 from pg_catalog.jsonb_array_elements(public.werdy_request_incoming_with_consent()) e
        where e->>'role' = 'student') then
        raise exception 'the crossing email request swallowed the student request';
    end if;
    if public.werdy_share_watchers() <> '[]'::jsonb then
        raise exception 'the crossing email request made a share';
    end if;
end $$;
rollback;

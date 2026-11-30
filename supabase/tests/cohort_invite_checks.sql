-- Mentor invite codes (decision 0053). Run as the database owner after every
-- migration. Everything rolls back.
begin;
set local request.jwt.claim.sub = '';

create temporary table iu(name text primary key, id uuid not null);
grant select on iu to authenticated;
-- Codes by letter, and the cohort id under the name 'cohort'.
create temporary table icode(name text primary key, code text);
grant select, insert, update on icode to authenticated;
insert into iu select n, pg_catalog.gen_random_uuid() from unnest(array['w1','w2','w3','w4','x','y']) as n;
insert into auth.users(id, email) select id, name || '@invite.test' from iu;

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

insert into icode values ('cohort', werdy_private.cohort_create('Invite cohort')::text);
select werdy_private.cohort_appoint('Invite cohort', 'w1@invite.test');

-- A watcher creates codes: at most 5 unused, listed without the code itself.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from iu where name = 'w1';
set local role authenticated;
do $$
declare cohort uuid := (select code::uuid from icode where name = 'cohort');
        reply jsonb; n text;
begin
    foreach n in array array['a','b','c','d','e'] loop
        reply := public.werdy_cohort_invite_create(cohort);
        if length(reply->>'code') <> 10 or (reply->>'expires_at')::bigint <= 0 then
            raise exception 'code shape wrong';
        end if;
        insert into icode values (n, reply->>'code');
    end loop;
    perform public.test_refused(format('select public.werdy_cohort_invite_create(%L)', cohort), '22023');
    reply := public.werdy_cohort_invite_list(cohort);
    if jsonb_array_length(reply) <> 5 or strpos(reply::text, (select code from icode where name = 'a')) > 0 then
        raise exception 'list wrong or leaks a code';
    end if;
    -- A cohort the caller does not watch.
    perform public.test_refused(format('select public.werdy_cohort_invite_create(%L)', pg_catalog.gen_random_uuid()), '42501');
end $$;
reset role;

-- A stranger can not create or list codes, nor read the tables.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from iu where name = 'x';
set local role authenticated;
do $$
declare cohort uuid := (select code::uuid from icode where name = 'cohort');
begin
    perform public.test_refused(format('select public.werdy_cohort_invite_create(%L)', cohort), '42501');
    perform public.test_refused(format('select public.werdy_cohort_invite_list(%L)', cohort), '42501');
    perform public.test_refused('select * from werdy_private.cohort_invites', '42501');
end $$;
reset role;
-- Expire code b, as the owner.
update werdy_private.cohort_invites i set expires_at = 0
    from icode c where c.name = 'b' and i.hash = pg_catalog.sha256(pg_catalog.convert_to(c.code, 'UTF8'));

-- w2 redeems a: works once. Typing is forgiving (dashes, lower case, spaces).
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from iu where name = 'w2';
set local role authenticated;
do $$
declare reply jsonb; a text := (select code from icode where name = 'a');
begin
    reply := public.werdy_cohort_invite_redeem('ZZZZZZZZZZ');
    if (reply->>'ok')::boolean then raise exception 'wrong code accepted'; end if;
    reply := public.werdy_cohort_invite_redeem(lower(substr(a, 1, 5) || '-' || substr(a, 6)));
    if not (reply->>'ok')::boolean or reply->>'name' <> 'Invite cohort' then
        raise exception 'redeem failed: %', reply;
    end if;
    if jsonb_array_length(public.werdy_cohort_mine()) <> 1 then raise exception 'w2 is not a watcher'; end if;
    -- The same person again is not an error and does not use another code.
    if not (public.werdy_cohort_invite_redeem((select code from icode where name = 'c'))->>'ok')::boolean then
        raise exception 'a watcher redeeming again should be ok';
    end if;
end $$;
reset role;
-- w2 redeeming c again did not use it, so c is still unused: one used code (a).
do $$
begin
    if (select count(*) from werdy_private.cohort_invites where used) <> 1 then
        raise exception 'a code was used by someone who was already a watcher';
    end if;
end $$;

-- Used and expired codes are refused. A fresh person takes c, filling a third seat.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from iu where name = 'w3';
set local role authenticated;
do $$
begin
    if (public.werdy_cohort_invite_redeem((select code from icode where name = 'a'))->>'ok')::boolean then
        raise exception 'used code accepted';
    end if;
    if (public.werdy_cohort_invite_redeem((select code from icode where name = 'b'))->>'ok')::boolean then
        raise exception 'expired code accepted';
    end if;
    if not (public.werdy_cohort_invite_redeem((select code from icode where name = 'c'))->>'ok')::boolean then
        raise exception 'valid code refused';
    end if;
end $$;
reset role;

-- The 4th watcher is refused, and the code stays unused.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from iu where name = 'w4';
set local role authenticated;
do $$
begin
    perform public.test_refused(format('select public.werdy_cohort_invite_redeem(%L)', (select code from icode where name = 'd')), 'P0001');
    if jsonb_array_length(public.werdy_cohort_mine()) <> 0 then raise exception 'w4 became a watcher'; end if;
end $$;
reset role;
do $$
begin
    if (select count(*) from public.werdy_cohort_watchers w join werdy_private.cohort_invites i on i.cohort_id = w.cohort_id
        where not i.used) < 1 or (select count(*) from public.werdy_cohort_watchers) <> 3 then
        raise exception 'seat count wrong';
    end if;
    if (select used from werdy_private.cohort_invites i
        where i.hash = pg_catalog.sha256(pg_catalog.convert_to((select code from icode where name = 'd'), 'UTF8'))) then
        raise exception 'a refused redeem used the code';
    end if;
end $$;
-- With a seat free, d works (dismiss w3 as the owner).
select werdy_private.cohort_dismiss('Invite cohort', 'w3@invite.test');

-- Wrong tries are rate limited like share codes: after 10, even a good code is refused.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from iu where name = 'y';
set local role authenticated;
do $$
declare i integer;
begin
    for i in 1..10 loop
        if (public.werdy_cohort_invite_redeem('ZZZZZZZZZ' || i)->>'ok')::boolean then raise exception 'bad code accepted'; end if;
    end loop;
    if (public.werdy_cohort_invite_redeem((select code from icode where name = 'd'))->>'ok')::boolean then
        raise exception 'rate limit did not hold';
    end if;
end $$;
reset role;
-- Nothing is written to a table a client can reach: no direct access.
select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from iu where name = 'w4';
set local role authenticated;
do $$
begin
    if not (public.werdy_cohort_invite_redeem((select code from icode where name = 'd'))->>'ok')::boolean then
        raise exception 'valid code refused once a seat is free';
    end if;
    perform public.test_refused('select * from werdy_private.cohort_invite_attempts', '42501');
end $$;
reset role;
-- Dismissal revokes the departing mentor's invite and keeps the other invite.
insert into icode values ('dismissal-cohort', werdy_private.cohort_create('Dismissal cohort')::text);
select werdy_private.cohort_appoint('Dismissal cohort', 'w1@invite.test');
select werdy_private.cohort_appoint('Dismissal cohort', 'w2@invite.test');

select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from iu where name = 'w1';
set local role authenticated;
insert into icode
    select 'dismissed-code', public.werdy_cohort_invite_create(code::uuid)->>'code'
        from icode where name = 'dismissal-cohort';
reset role;

select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from iu where name = 'w2';
set local role authenticated;
insert into icode
    select 'retained-code', public.werdy_cohort_invite_create(code::uuid)->>'code'
        from icode where name = 'dismissal-cohort';
reset role;

select werdy_private.cohort_dismiss('Dismissal cohort', 'w1@invite.test');
set local role authenticated;
do $$
declare cohort uuid := (select code::uuid from icode where name = 'dismissal-cohort');
begin
    if jsonb_array_length(public.werdy_cohort_invite_list(cohort)) <> 1 then
        raise exception 'dismissal left the wrong number of unused invites';
    end if;
end $$;
reset role;

select set_config('request.jwt.claims', jsonb_build_object('sub', id, 'role', 'authenticated')::text, true) from iu where name = 'x';
set local role authenticated;
do $$
begin
    if (public.werdy_cohort_invite_redeem((select code from icode where name = 'dismissed-code'))->>'ok')::boolean then
        raise exception 'invite from dismissed mentor worked';
    end if;
end $$;
reset role;

select werdy_private.cohort_appoint('Dismissal cohort', 'w1@invite.test');
set local role authenticated;
do $$
declare cohort uuid := (select code::uuid from icode where name = 'dismissal-cohort');
        reply jsonb;
begin
    if (public.werdy_cohort_invite_redeem((select code from icode where name = 'dismissed-code'))->>'ok')::boolean then
        raise exception 'reappointing a mentor revived the old invite';
    end if;
    if jsonb_array_length(public.werdy_cohort_mine()) <> 0 then
        raise exception 'dismissed invite added a watcher';
    end if;
    reply := public.werdy_cohort_invite_redeem((select code from icode where name = 'retained-code'));
    if (reply->>'ok')::boolean is distinct from true
        or reply->>'id' is distinct from cohort::text then
        raise exception 'dismissal revoked the other mentor invite';
    end if;
end $$;
reset role;
rollback;

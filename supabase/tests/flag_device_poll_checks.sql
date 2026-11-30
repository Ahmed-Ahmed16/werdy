begin;
set local request.jwt.claim.sub = '';

create temporary table poll_people(kind text primary key, id uuid not null);
create temporary table poll_tokens(kind text primary key, token text not null);
grant select on poll_people to anon, authenticated;
grant select, insert, delete on poll_tokens to anon, authenticated;
insert into poll_people select kind, gen_random_uuid()
    from unnest(array['student','mentor']) kind;
insert into auth.users(id, email) select id, kind || '@flag-poll.test' from poll_people;
insert into public.werdy_cohorts(name) values ('Poll cohort');
insert into public.werdy_cohort_students(owner, cohort_id)
    select p.id, c.id from poll_people p, public.werdy_cohorts c
    where p.kind = 'student' and c.name = 'Poll cohort';
insert into public.werdy_cohort_watchers(cohort_id, watcher)
    select c.id, p.id from poll_people p, public.werdy_cohorts c
    where p.kind = 'mentor' and c.name = 'Poll cohort';

-- A warning from before the phone registered stays in the app only.
insert into werdy_private.flag_warning_notices(student, cohort, recipient, run_start, created_at)
    select s.id, c.id, s.id, 1, werdy_private.cohort_server_time() - 60000
    from poll_people s, public.werdy_cohorts c where s.kind = 'student' and c.name = 'Poll cohort';

set local role anon;
do $$
begin
    begin
        perform public.werdy_flag_device_register();
        raise exception 'a signed out caller registered a warning device';
    exception when insufficient_privilege then null;
    end;
end $$;

set local role authenticated;
select set_config('request.jwt.claim.sub', id::text, true) from poll_people where kind = 'student';
insert into poll_tokens values ('student', public.werdy_flag_device_register());
insert into poll_tokens values ('student_tablet', public.werdy_flag_device_register());
select set_config('request.jwt.claim.sub', id::text, true) from poll_people where kind = 'mentor';
insert into poll_tokens values ('mentor', public.werdy_flag_device_register());

reset role;
do $$
begin
    if exists (select 1 from werdy_private.flag_poll_devices d join poll_tokens t
        on d.token_hash = convert_to(t.token, 'UTF8')) then
        raise exception 'a device token was stored without hashing';
    end if;
    if (select count(distinct token) from poll_tokens) <> 3
        or exists (select 1 from poll_tokens where token !~ '^[0-9a-f]{64}$') then
        raise exception 'device tokens are not distinct random hex';
    end if;
end $$;

-- One new flag run warns the student and the mentor.
insert into werdy_private.flag_warning_notices(student, cohort, recipient, run_start, created_at)
    select s.id, c.id, r.id, 5, werdy_private.cohort_server_time() + 1000
    from poll_people s, poll_people r, public.werdy_cohorts c
    where s.kind = 'student' and c.name = 'Poll cohort';

set local role anon;
do $$
declare
    student_token text := (select token from poll_tokens where kind = 'student');
    reply jsonb;
    first_id uuid;
begin
    reply := public.werdy_flag_device_poll(student_token, '{}');
    if jsonb_array_length(reply->'warnings') <> 1 or (reply->'warnings'->0->>'mine')::boolean is not true then
        raise exception 'the student phone did not get exactly its one new warning: %', reply;
    end if;
    first_id := (reply->'warnings'->0->>'id')::uuid;
    -- Not yet reported as shown, so a lost reply is offered again.
    reply := public.werdy_flag_device_poll(student_token, '{}');
    if jsonb_array_length(reply->'warnings') <> 1 then
        raise exception 'an unreported warning was dropped';
    end if;
    reply := public.werdy_flag_device_poll(student_token, array[first_id]);
    if jsonb_array_length(reply->'warnings') <> 0 then
        raise exception 'a shown warning was offered again';
    end if;
    -- Another phone of the same person still gets it.
    reply := public.werdy_flag_device_poll((select token from poll_tokens where kind = 'student_tablet'), '{}');
    if jsonb_array_length(reply->'warnings') <> 1 then
        raise exception 'one phone hid the warning from another';
    end if;
    -- The mentor's phone gets the watcher warning, and cannot mark the
    -- student's warning as shown.
    reply := public.werdy_flag_device_poll((select token from poll_tokens where kind = 'mentor'), array[first_id]);
    if jsonb_array_length(reply->'warnings') <> 1 or (reply->'warnings'->0->>'mine')::boolean is not false then
        raise exception 'the mentor phone got the wrong warnings: %', reply;
    end if;
end $$;

do $$
begin
    perform 1 from werdy_private.flag_poll_shown;
    raise exception 'anon read the private shown table';
exception when insufficient_privilege then null;
end $$;

reset role;
do $$
begin
    if (select count(*) from werdy_private.flag_poll_shown) <> 1 then
        raise exception 'the mentor marked a warning that is not theirs';
    end if;
end $$;

-- Dismissing in the app and switching warnings off both keep the phone quiet.
update werdy_private.flag_warning_notices n set dismissed = true
    from poll_people p where n.recipient = p.id and p.kind = 'student';
insert into werdy_private.flag_warning_preferences(owner, enabled)
    select id, false from poll_people where kind = 'mentor';
set local role anon;
do $$
begin
    if jsonb_array_length(public.werdy_flag_device_poll(
        (select token from poll_tokens where kind = 'student_tablet'), '{}')->'warnings') <> 0 then
        raise exception 'a dismissed warning reached the phone';
    end if;
    if jsonb_array_length(public.werdy_flag_device_poll(
        (select token from poll_tokens where kind = 'mentor'), '{}')->'warnings') <> 0 then
        raise exception 'warnings that were switched off reached the phone';
    end if;
end $$;

-- A forgotten or unknown token stops working.
do $$
declare student_token text := (select token from poll_tokens where kind = 'student');
begin
    perform public.werdy_flag_device_forget(student_token);
    begin
        perform public.werdy_flag_device_poll(student_token, '{}');
        raise exception 'a forgotten device token still polled';
    exception when insufficient_privilege then null;
    end;
    begin
        perform public.werdy_flag_device_poll(repeat('0', 64), '{}');
        raise exception 'an unknown device token polled';
    exception when insufficient_privilege then null;
    end;
    begin
        perform public.werdy_flag_device_poll('short', '{}');
        raise exception 'a malformed device token was accepted';
    exception when invalid_parameter_value then null;
    end;
end $$;

-- A person keeps at most five phones.
set local role authenticated;
select set_config('request.jwt.claim.sub', id::text, true) from poll_people where kind = 'mentor';
select public.werdy_flag_device_register() from generate_series(1, 6);
reset role;
do $$
begin
    if (select count(*) from werdy_private.flag_poll_devices d join poll_people p on p.id = d.owner
        where p.kind = 'mentor') <> 5 then
        raise exception 'a person kept more than five warning phones';
    end if;
end $$;

rollback;

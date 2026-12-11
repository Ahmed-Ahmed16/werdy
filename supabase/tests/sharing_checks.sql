-- Run as database owner after all migrations. Everything rolls back.
-- Codes no longer grant access (werdy_share_redeem is gone, issue #303), so
-- setup writes each share directly as the database owner.
begin;
set local request.jwt.claim.sub = '';
create temporary table sharing_test(owner uuid, watcher uuid, third uuid);
insert into sharing_test values(pg_catalog.gen_random_uuid(), pg_catalog.gen_random_uuid(), pg_catalog.gen_random_uuid());
grant select, update on sharing_test to authenticated;
insert into auth.users(id,email) select owner,'owner@sharing.test' from sharing_test
    union all select watcher,'watcher@sharing.test' from sharing_test
    union all select third,'third@sharing.test' from sharing_test;
select pg_catalog.set_config('request.jwt.claims', pg_catalog.jsonb_build_object('sub',owner,'role','authenticated')::text,true) from sharing_test;
set local role authenticated;
do $$
declare
    reply jsonb; i integer; rejected boolean := false;
    note jsonb := '{"install":"sharing_test","operation":2,"change":{"DeedNote":{"id":18446744073709551615,"note":{"day":20754,"text":"Travel","credit":"half","deeds":[{"install":"sharing_test","sequence":1}],"entered_on":20758}}}}';
begin
    reply := public.werdy_share_create();
    if pg_catalog.length(reply->>'code') <> 10 then raise exception 'code shape failed'; end if;
    perform public.werdy_share_create();
    if public.werdy_share_watchers() <> '[]'::jsonb then raise exception 'code granted access'; end if;
    perform public.werdy_sync_push('[{"install":"sharing_test","operation":1,"change":{"Note":{"day":20754,"note":{"text":"late and excused","credit":"half","entered_on":20758}}}}]');
    perform public.werdy_sync_push(pg_catalog.jsonb_build_array(note));
    if public.werdy_sync_push(pg_catalog.jsonb_build_array(note))->>'cursor' <> '2' then
        raise exception 'deed note retry changed the cursor';
    end if;
    begin
        perform public.werdy_sync_push(pg_catalog.jsonb_build_array(pg_catalog.jsonb_set(
            note, '{change,DeedNote,note,text}', pg_catalog.to_jsonb(pg_catalog.repeat('ن', 4097)))));
    exception when invalid_parameter_value then
        rejected := sqlerrm = 'invalid sync operation';
    end;
    if not rejected then raise exception 'oversize deed note passed validation'; end if;
    rejected := false;
    for i in 1..3 loop perform public.werdy_share_create(); end loop;
    begin perform public.werdy_share_create(); exception when invalid_parameter_value then rejected:=true; end;
    if not rejected then raise exception 'active code limit failed'; end if;
end $$;
reset role;
insert into public.werdy_shares select owner, watcher, 0 from sharing_test;
select pg_catalog.set_config('request.jwt.claims', pg_catalog.jsonb_build_object('sub',watcher,'role','authenticated')::text,true) from sharing_test;
set local role authenticated;
do $$
declare t record; reply jsonb; rejected boolean;
begin
    select * into strict t from sharing_test;
    reply := public.werdy_watch_pull(t.owner,0,1);
    if reply#>>'{changes,0,pending,change,Note,note,text}' <> 'late and excused'
        or reply#>>'{changes,0,pending,change,Note,note,credit}' <> 'half'
        or reply#>>'{changes,0,pending,change,Note,note,entered_on}' <> '20758' then
        raise exception 'watched note or signs missing';
    end if;
    reply := public.werdy_watch_pull(t.owner,1,1);
    if reply#>>'{changes,0,pending,change,DeedNote,note,text}' is distinct from 'Travel'
        or reply#>>'{changes,0,pending,change,DeedNote,note,deeds,0,sequence}' is distinct from '1'
        or reply#>>'{changes,0,pending,change,DeedNote,note,credit}' is distinct from 'half' then
        raise exception 'watched deed note or covered deeds missing';
    end if;
    if pg_catalog.jsonb_array_length(public.werdy_share_watched()) <> 1 then raise exception 'watched list failed'; end if;
    if exists(select 1 from public.werdy_sync_changes c where c.owner=t.owner) then raise exception 'table read leaked owner'; end if;
    rejected:=false;
    begin insert into public.werdy_sync_changes(owner,sequence,received_at,install,operation,pending)
        values(t.owner,2,0,'intruder',1,'{}'); exception when insufficient_privilege then rejected:=true; end;
    if not rejected then raise exception 'watcher table write allowed'; end if;
    rejected:=false;
    begin perform public.werdy_sync_push('[{"owner":"forged","install":"intruder","operation":1,"change":{"Note":{"day":20754,"note":null}}}]');
        exception when invalid_parameter_value then rejected:=true; end;
    if not rejected then raise exception 'forged owner push accepted'; end if;
    -- A legal push writes only the watcher's own account, never the owner.
    perform public.werdy_sync_push('[{"install":"intruder","operation":1,"change":{"Note":{"day":20754,"note":null}}}]');
    if exists(select 1 from public.werdy_sync_changes c where c.owner<>t.watcher) then raise exception 'sync policy widened'; end if;
    rejected:=false;
    begin perform 1 from public.werdy_shares; exception when insufficient_privilege then rejected:=true; end;
    if not rejected then raise exception 'direct sharing table access allowed'; end if;
end $$;
reset role;
do $$
begin
    if (select pg_catalog.count(*) from public.werdy_sync_changes c join sharing_test t on c.owner=t.owner) <> 2 then
        raise exception 'watcher changed owner stream';
    end if;
end $$;
select pg_catalog.set_config('request.jwt.claims', pg_catalog.jsonb_build_object('sub',third,'role','authenticated')::text,true) from sharing_test;
set local role authenticated;
do $$
declare t record; rejected boolean:=false;
begin
    select * into strict t from sharing_test;
    begin perform public.werdy_watch_pull(t.owner,0,500); exception when insufficient_privilege then rejected:=true; end;
    if not rejected then raise exception 'third user read allowed'; end if;
end $$;
reset role;
select pg_catalog.set_config('request.jwt.claims', pg_catalog.jsonb_build_object('sub',owner,'role','authenticated')::text,true) from sharing_test;
set local role authenticated;
do $$
declare t record; reply jsonb;
begin
    select * into strict t from sharing_test;
    reply:=public.werdy_share_watchers();
    if reply#>>'{0,email}' <> 'watcher@sharing.test' then raise exception 'watcher email list failed'; end if;
    perform public.werdy_share_revoke(t.watcher);
    if public.werdy_share_watchers() <> '[]'::jsonb then raise exception 'revoke list failed'; end if;
end $$;
reset role;
select pg_catalog.set_config('request.jwt.claims', pg_catalog.jsonb_build_object('sub',watcher,'role','authenticated')::text,true) from sharing_test;
set local role authenticated;
do $$
declare t record; rejected boolean:=false;
begin
    select * into strict t from sharing_test;
    begin perform public.werdy_watch_pull(t.owner,0,500); exception when insufficient_privilege then rejected:=true; end;
    if not rejected then raise exception 'revoked watcher read allowed'; end if;
end $$;
reset role;
insert into public.werdy_shares select owner, watcher, 0 from sharing_test;
select pg_catalog.set_config('request.jwt.claims', pg_catalog.jsonb_build_object('sub',watcher,'role','authenticated')::text,true) from sharing_test;
set local role authenticated;
do $$
declare t record; rejected boolean:=false;
begin
    select * into strict t from sharing_test;
    if pg_catalog.jsonb_array_length(public.werdy_share_watched()) <> 1 then raise exception 'share setup failed'; end if;
    perform public.werdy_share_leave(t.owner);
    rejected:=false;
    begin perform public.werdy_watch_pull(t.owner,0,500); exception when insufficient_privilege then rejected:=true; end;
    if not rejected then raise exception 'left share still readable'; end if;
end $$;
reset role;
set local role anon;
do $$
declare rejected boolean:=false;
begin
    begin perform public.werdy_share_create(); exception when insufficient_privilege then rejected:=true; end;
    if not rejected then raise exception 'anon create allowed'; end if;
end $$;
reset role;
do $$
declare f record;
begin
    for f in select p.oid from pg_catalog.pg_proc p join pg_catalog.pg_namespace n on n.oid=p.pronamespace
        where n.nspname='public' and (p.proname like 'werdy_share_%' or p.proname='werdy_watch_pull') loop
        if pg_catalog.has_function_privilege('anon',f.oid,'execute') then raise exception 'anon RPC grant'; end if;
    end loop;
end $$;
set local request.jwt.claims = '{}';
set local role authenticated;
do $$
declare rejected boolean:=false;
begin
    begin perform public.werdy_share_create(); exception when insufficient_privilege then rejected:=true; end;
    if not rejected then raise exception 'missing identity accepted'; end if;
end $$;
reset role;
rollback;

-- Run as database owner after all migrations. Everything rolls back.
-- werdy_sync_pull_page returns the owner's stream in pages that join up to
-- exactly what werdy_sync_pull returns (issue #449).
begin;
set local request.jwt.claim.sub = '';
create temporary table page_test(owner uuid);
insert into page_test values(pg_catalog.gen_random_uuid());
grant select on page_test to authenticated;
insert into auth.users(id, email) select owner, 'owner@page.test' from page_test;
select pg_catalog.set_config('request.jwt.claims',
    pg_catalog.jsonb_build_object('sub', owner, 'role', 'authenticated')::text, true) from page_test;
set local role authenticated;
do $$
declare
    page jsonb; joined jsonb := '[]'::jsonb; after bigint := 0; pages integer := 0;
    rejected boolean; bad record;
begin
    -- An empty stream is one empty page.
    page := public.werdy_sync_pull_page(0, 3);
    if page <> '{"changes": [], "cursor": 0, "has_more": false}'::jsonb then
        raise exception 'empty stream page: %', page;
    end if;
    for i in 1..7 loop
        perform public.werdy_sync_push(pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
            'install', 'page_test', 'operation', i, 'change', pg_catalog.jsonb_build_object('Note',
                pg_catalog.jsonb_build_object('day', 20750 + i, 'note', pg_catalog.jsonb_build_object(
                    'text', 'note ' || i, 'credit', 'none', 'entered_on', 20750 + i))))));
    end loop;
    loop
        page := public.werdy_sync_pull_page(after, 3);
        pages := pages + 1;
        joined := joined || (page->'changes');
        if (page->>'has_more')::boolean <> ((page->>'cursor')::bigint < 7) then
            raise exception 'has_more is wrong on page %', page;
        end if;
        if pg_catalog.jsonb_array_length(page->'changes') > 3 then raise exception 'page over its limit'; end if;
        after := (page->>'cursor')::bigint;
        exit when not (page->>'has_more')::boolean;
    end loop;
    if pages <> 3 or after <> 7 then raise exception 'expected 3 pages to cursor 7, got % to %', pages, after; end if;
    if joined is distinct from public.werdy_sync_pull(0)->'changes' then
        raise exception 'pages differ from the full pull';
    end if;
    -- Reading from the head gives one empty, final page.
    page := public.werdy_sync_pull_page(7, 3);
    if page <> '{"changes": [], "cursor": 7, "has_more": false}'::jsonb then raise exception 'head page: %', page; end if;
    -- Bad cursors and limits are refused.
    for bad in select * from (values (8::numeric, 3), (-1, 3), (1.5, 3), (null, 3), (0, 0), (0, 1001), (0, null))
        as v(cursor_value, limit_value) loop
        rejected := false;
        begin
            perform public.werdy_sync_pull_page(bad.cursor_value, bad.limit_value);
        exception when invalid_parameter_value then rejected := true;
        end;
        if not rejected then raise exception 'accepted cursor % limit %', bad.cursor_value, bad.limit_value; end if;
    end loop;
end $$;
reset role;
-- Without a signed in owner, or as anon, the call is refused.
set local request.jwt.claims = '{}';
set local role authenticated;
do $$
declare rejected boolean := false;
begin
    begin perform public.werdy_sync_pull_page(0, 3); exception when insufficient_privilege then rejected := true; end;
    if not rejected then raise exception 'missing identity accepted'; end if;
end $$;
reset role;
do $$
begin
    if pg_catalog.has_function_privilege('anon', 'public.werdy_sync_pull_page(numeric,integer)', 'execute') then
        raise exception 'anon may call werdy_sync_pull_page';
    end if;
end $$;
rollback;

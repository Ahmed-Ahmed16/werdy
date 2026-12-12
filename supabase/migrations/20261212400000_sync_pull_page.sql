-- The owner's own stream in pages (issue #449).
-- werdy_sync_pull returns every change after the cursor in one reply, so a
-- new device pulls its whole history at once. werdy_sync_pull_page returns
-- at most page_limit changes and says whether more follow, the same way
-- werdy_watch_pull already does for watchers. Each row is built exactly as
-- werdy_sync_pull builds it. werdy_sync_pull stays for builds that call it.
-- Safe to rerun: the function is replaced and the grants are set again.
begin;
create or replace function public.werdy_sync_pull_page(after_cursor numeric, page_limit integer)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
declare
    owner_id uuid := auth.uid();
    head bigint;
    changes jsonb;
    next_cursor bigint;
begin
    if owner_id is null then raise exception 'sign in required' using errcode = '42501'; end if;
    if after_cursor is null or after_cursor < 0 or after_cursor > 9223372036854775807
        or after_cursor <> pg_catalog.trunc(after_cursor)
        or page_limit is null or page_limit not between 1 and 1000 then
        raise exception 'invalid sync cursor or limit' using errcode = '22023';
    end if;
    select h.last_sequence into head from public.werdy_sync_heads as h where h.owner = owner_id;
    head := coalesce(head, 0);
    if after_cursor > head then raise exception 'cursor is ahead of server' using errcode = '22023'; end if;
    select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object(
        'pending', werdy_private.cohort_pending(c.item), 'stamp', pg_catalog.jsonb_build_object(
            'received_at', c.received_at, 'sequence', c.sequence)) order by c.sequence), '[]'::jsonb),
        coalesce(pg_catalog.max(c.sequence), after_cursor::bigint)
        into changes, next_cursor from (select stream as item, stream.received_at, stream.sequence
            from public.werdy_sync_changes as stream
            where stream.owner = owner_id and stream.sequence > after_cursor and stream.sequence <= head
            order by stream.sequence limit page_limit) c;
    return pg_catalog.jsonb_build_object('changes', changes, 'cursor', next_cursor,
        'has_more', next_cursor < head);
end $$;
revoke all on function public.werdy_sync_pull_page(numeric, integer) from public, anon, authenticated;
grant execute on function public.werdy_sync_pull_page(numeric, integer) to authenticated;
notify pgrst, 'reload schema';
commit;

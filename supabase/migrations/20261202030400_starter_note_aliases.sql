-- Starter merges publish their own row. They never resend a saved note.
-- Existing numeric note ids still identify the same rows.
begin;

do $$
begin
    if pg_catalog.to_regprocedure('werdy_private.sync_valid_before_starter_aliases(jsonb,text)') is null then
        alter function werdy_private.sync_valid(jsonb, text) rename to sync_valid_before_starter_aliases;
    end if;
end
$$;

create or replace function werdy_private.sync_valid(v jsonb, kind text)
returns boolean language plpgsql immutable set search_path = '' as $$
declare
    body jsonb;
    note_id text;
begin
    if kind = 'pending' and (v->'change' ? 'StarterDeedAlias' or v->'change' ? 'DeedNote') then
        return werdy_private.sync_object(v, array['install','operation','change'])
            and werdy_private.sync_valid_before_deed_notes(v->'install','install')
            and werdy_private.sync_valid_before_deed_notes(v->'operation','positive_u64')
            and werdy_private.sync_valid(v->'change','change');
    end if;
    if kind = 'change' and v ? 'StarterDeedAlias' then
        body := v->'StarterDeedAlias';
        return werdy_private.sync_object(v, array['StarterDeedAlias'])
            and werdy_private.sync_object(body, array['from','into'])
            and werdy_private.sync_valid_before_deed_notes(body->'from','id')
            and werdy_private.sync_valid_before_deed_notes(body->'into','id')
            and body->'from' <> body->'into';
    end if;
    if kind = 'change' and pg_catalog.jsonb_typeof(v #> '{DeedNote,id}') = 'string' then
        note_id := v #>> '{DeedNote,id}';
        return note_id ~ '^[0-9a-f]{32}$'
            and pg_catalog.left(note_id, 16) <> '0000000000000000'
            and werdy_private.sync_valid_before_starter_aliases(
                pg_catalog.jsonb_set(v, '{DeedNote,id}', '1'::jsonb), 'change');
    end if;
    return werdy_private.sync_valid_before_starter_aliases(v, kind);
end
$$;

revoke all on function werdy_private.sync_valid(jsonb, text),
    werdy_private.sync_valid_before_starter_aliases(jsonb, text) from public, anon, authenticated;
commit;

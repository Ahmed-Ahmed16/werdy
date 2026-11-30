-- Deed notes use the existing owner stream and sharing permissions. Legacy
-- clients hold this new change kind and keep reading the rest of the stream.
begin;

-- Keep the existing validator for all other rows and shared field shapes.
do $$
begin
    if pg_catalog.to_regprocedure('werdy_private.sync_valid_before_deed_notes(jsonb,text)') is null then
        alter function werdy_private.sync_valid(jsonb, text) rename to sync_valid_before_deed_notes;
    end if;
end
$$;

create or replace function werdy_private.sync_valid(v jsonb, kind text)
returns boolean language plpgsql immutable set search_path = '' as $$
declare
    body jsonb;
    note jsonb;
    deed jsonb;
begin
    -- Check the envelope here so existing callers reach the new change
    -- validator even if the old validator had a cached recursive call.
    if kind = 'pending' and v->'change' ? 'DeedNote' then
        return werdy_private.sync_object(v, array['install','operation','change'])
            and werdy_private.sync_valid_before_deed_notes(v->'install','install')
            and werdy_private.sync_valid_before_deed_notes(v->'operation','positive_u64')
            and werdy_private.sync_valid(v->'change','change');
    end if;
    if kind <> 'change' or not coalesce(v ? 'DeedNote', false) then
        return werdy_private.sync_valid_before_deed_notes(v, kind);
    end if;

    body := v->'DeedNote';
    if not werdy_private.sync_object(v, array['DeedNote'])
        or not werdy_private.sync_object(body, array['id','note'])
        or not werdy_private.sync_valid_before_deed_notes(body->'id','positive_u64') then
        return false;
    end if;
    note := body->'note';
    if note = 'null'::jsonb then return true; end if;
    if not coalesce(werdy_private.sync_object(note, array['day','text','credit','deeds','entered_on'])
        and werdy_private.sync_valid_before_deed_notes(note->'day','day')
        and werdy_private.sync_valid_before_deed_notes(note->'text','note_text')
        and werdy_private.sync_valid_before_deed_notes(note->'entered_on','day')
        and note->'credit' in ('"none"'::jsonb, '"half"'::jsonb, '"full"'::jsonb)
        and (note->>'text' <> '' or note->>'credit' <> 'none')
        and pg_catalog.jsonb_typeof(note->'deeds') = 'array', false) then
        return false;
    end if;
    if pg_catalog.jsonb_array_length(note->'deeds') = 0 then return false; end if;
    for deed in select pg_catalog.jsonb_array_elements(note->'deeds') loop
        if not werdy_private.sync_valid_before_deed_notes(deed,'id') then return false; end if;
    end loop;
    return true;
end
$$;

revoke all on function werdy_private.sync_valid(jsonb, text),
    werdy_private.sync_valid_before_deed_notes(jsonb, text) from public, anon, authenticated;
commit;

-- Carry the Friday upgrade marker in ordinary deed changes.
begin;

do $$
begin
    if pg_catalog.to_regprocedure('werdy_private.sync_valid_before_friday_upgraded(jsonb,text)') is null then
        alter function werdy_private.sync_valid(jsonb, text) rename to sync_valid_before_friday_upgraded;
    end if;
end
$$;

create or replace function werdy_private.sync_valid(v jsonb, kind text)
returns boolean language plpgsql immutable set search_path = '' as $$
begin
    if kind = 'deed' and pg_catalog.jsonb_typeof(v) = 'object' and v ? 'friday_upgraded' then
        return v->'friday_upgraded' = 'true'::jsonb
            and werdy_private.sync_valid_before_friday_upgraded(v - 'friday_upgraded', kind);
    end if;
    return werdy_private.sync_valid_before_friday_upgraded(v, kind);
end
$$;

revoke all on function werdy_private.sync_valid(jsonb, text),
    werdy_private.sync_valid_before_friday_upgraded(jsonb, text) from public, anon, authenticated;
commit;

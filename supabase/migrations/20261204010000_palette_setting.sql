-- Each palette uses its own settings row. Earlier clients can keep that row
-- for a later upgrade while continuing to sync other changes.
begin;

do $$
begin
    if pg_catalog.to_regprocedure('werdy_private.sync_valid_before_palette(jsonb,text)') is null then
        alter function werdy_private.sync_valid(jsonb, text) rename to sync_valid_before_palette;
    end if;
end
$$;

create or replace function werdy_private.sync_valid(v jsonb, kind text)
returns boolean language plpgsql immutable set search_path = '' as $$
begin
    if kind = 'pending' and (v #> '{change,Setting}') ? 'Palette' then
        return werdy_private.sync_object(v, array['install','operation','change'])
            and werdy_private.sync_valid_before_palette(v->'install', 'install')
            and werdy_private.sync_valid_before_palette(v->'operation', 'positive_u64')
            and werdy_private.sync_valid(v->'change', 'change');
    end if;
    if kind = 'change' and (v->'Setting') ? 'Palette' then
        return werdy_private.sync_object(v, array['Setting'])
            and werdy_private.sync_valid(v->'Setting', 'setting');
    end if;
    if kind = 'setting' and v ? 'Palette' then
        return v in ('{"Palette":"green"}'::jsonb, '{"Palette":"cream"}'::jsonb,
            '{"Palette":"sky"}'::jsonb, '{"Palette":"gray"}'::jsonb);
    end if;
    return werdy_private.sync_valid_before_palette(v, kind);
end
$$;

revoke all on function werdy_private.sync_valid(jsonb, text),
    werdy_private.sync_valid_before_palette(jsonb, text) from public, anon, authenticated;
commit;

-- Accept the gold and fajr palettes alongside green, cream, sky and gray.
-- Safe to rerun: replaces werdy_private.sync_valid in place without renaming
-- sync_valid_before_palette again.
begin;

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
        return v in (
            '{"Palette":"gold"}'::jsonb,
            '{"Palette":"fajr"}'::jsonb,
            '{"Palette":"green"}'::jsonb,
            '{"Palette":"cream"}'::jsonb,
            '{"Palette":"sky"}'::jsonb,
            '{"Palette":"gray"}'::jsonb
        );
    end if;
    return werdy_private.sync_valid_before_palette(v, kind);
end
$$;

revoke all on function werdy_private.sync_valid(jsonb, text) from public, anon, authenticated;
commit;

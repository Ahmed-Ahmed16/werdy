-- Accept any palette code of the right shape (issue #443): 1 to 32 of the
-- letters a to z and underscores, the same rule as `cargo xtask palettes`.
-- A new palette in data/palettes.toml then needs no migration. A client
-- that does not know a code keeps that settings row unread (0052).
-- Safe to rerun: the rename runs only once, and the function is replaced in place.
begin;

do $$
begin
    if pg_catalog.to_regprocedure('werdy_private.sync_valid_before_palette_code(jsonb,text)') is null then
        alter function werdy_private.sync_valid(jsonb, text) rename to sync_valid_before_palette_code;
    end if;
end
$$;

create or replace function werdy_private.sync_valid(v jsonb, kind text)
returns boolean language plpgsql immutable set search_path = '' as $$
begin
    if kind = 'setting' and pg_catalog.jsonb_typeof(v) = 'object' and v ? 'Palette' then
        return v = pg_catalog.jsonb_build_object('Palette', v->'Palette')
            and pg_catalog.jsonb_typeof(v->'Palette') = 'string'
            and (v->>'Palette') ~ '^[a-z_]{1,32}$';
    end if;
    return werdy_private.sync_valid_before_palette_code(v, kind);
end
$$;

revoke all on function werdy_private.sync_valid(jsonb, text),
    werdy_private.sync_valid_before_palette_code(jsonb, text) from public, anon, authenticated;
commit;

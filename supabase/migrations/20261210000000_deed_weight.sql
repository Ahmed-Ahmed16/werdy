-- Keep accepting earlier rules that omit weight. Store both forms as sent.
-- Safe to rerun. The earlier validator is renamed only once.
begin;

do $$
begin
    if pg_catalog.to_regprocedure('werdy_private.sync_valid_before_weight(jsonb,text)') is null then
        alter function werdy_private.sync_valid(jsonb, text) rename to sync_valid_before_weight;
    end if;
end
$$;

create or replace function werdy_private.sync_valid(v jsonb, kind text)
returns boolean language plpgsql immutable set search_path = '' as $$
begin
    if kind = 'rule' and pg_catalog.jsonb_typeof(v) = 'object' and v ? 'weight' then
        return pg_catalog.jsonb_typeof(v->'weight') = 'number'
            and v->>'weight' ~ '^[1-5]$'
            and werdy_private.sync_valid_before_weight(v - 'weight', kind);
    end if;
    return werdy_private.sync_valid_before_weight(v, kind);
end
$$;

revoke all on function werdy_private.sync_valid(jsonb, text),
    werdy_private.sync_valid_before_weight(jsonb, text) from public, anon, authenticated;
commit;

-- Keep accepting earlier rules and entries that omit catch up fields.
-- Safe to rerun. The earlier validator is renamed only once.
begin;

do $$
begin
    if pg_catalog.to_regprocedure('werdy_private.sync_valid_before_catch_up(jsonb,text)') is null then
        alter function werdy_private.sync_valid(jsonb, text) rename to sync_valid_before_catch_up;
    end if;
end
$$;

create or replace function werdy_private.sync_valid(v jsonb, kind text)
returns boolean language plpgsql immutable set search_path = '' as $$
declare
    catch_up jsonb;
begin
    if kind = 'pending' and (v #> '{change,Setting}') ?| array['CatchUpFactor','CatchUpDefaultsApplied'] then
        return werdy_private.sync_object(v, array['install','operation','change'])
            and werdy_private.sync_valid_before_catch_up(v->'install', 'install')
            and werdy_private.sync_valid_before_catch_up(v->'operation', 'positive_u64')
            and werdy_private.sync_valid(v->'change', 'change');
    end if;
    if kind = 'change' and (v->'Setting') ?| array['CatchUpFactor','CatchUpDefaultsApplied'] then
        return werdy_private.sync_object(v, array['Setting'])
            and werdy_private.sync_valid(v->'Setting', 'setting');
    end if;
    if kind = 'rule' and pg_catalog.jsonb_typeof(v) = 'object' and v ? 'catch_up' then
        return v->'catch_up' = 'false'::jsonb
            and werdy_private.sync_valid_before_catch_up(v - 'catch_up', kind);
    end if;
    if kind = 'entry' and pg_catalog.jsonb_typeof(v) = 'object' and v ? 'catch_up' then
        catch_up := v->'catch_up';
        return werdy_private.sync_object(catch_up, array['part','factor','made_on'])
            and werdy_private.sync_valid_before_catch_up(v - 'catch_up', kind)
            and werdy_private.sync_valid_before_catch_up(catch_up->'made_on', 'day')
            and werdy_private.sync_valid_before_catch_up(
                pg_catalog.jsonb_build_object('partial', catch_up->'part'), 'mark')
            and catch_up #> '{part,numerator}' <> '0'::jsonb
            and werdy_private.sync_valid_before_catch_up(
                pg_catalog.jsonb_build_object('partial', catch_up->'factor'), 'mark');
    end if;
    if kind = 'setting' and v ? 'CatchUpFactor' then
        return werdy_private.sync_object(v, array['CatchUpFactor'])
            and werdy_private.sync_valid_before_catch_up(
                pg_catalog.jsonb_build_object('partial', v->'CatchUpFactor'), 'mark');
    end if;
    if kind = 'setting' and v ? 'CatchUpDefaultsApplied' then
        return werdy_private.sync_object(v, array['CatchUpDefaultsApplied'])
            and v->'CatchUpDefaultsApplied' = 'true'::jsonb;
    end if;
    return werdy_private.sync_valid_before_catch_up(v, kind);
end
$$;

revoke all on function werdy_private.sync_valid(jsonb, text),
    werdy_private.sync_valid_before_catch_up(jsonb, text) from public, anon, authenticated;
commit;

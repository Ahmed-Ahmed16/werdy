-- Accept the streak and badges switch as its own settings row (0068).
-- An older client keeps this row unread and goes on syncing (0052).
-- Safe to rerun: the rename runs only once, and the function is replaced in place.
begin;

do $$
begin
    if pg_catalog.to_regprocedure('werdy_private.sync_valid_before_show_streak(jsonb,text)') is null then
        alter function werdy_private.sync_valid(jsonb, text) rename to sync_valid_before_show_streak;
    end if;
end
$$;

create or replace function werdy_private.sync_valid(v jsonb, kind text)
returns boolean language plpgsql immutable set search_path = '' as $$
begin
    if kind = 'setting' and pg_catalog.jsonb_typeof(v) = 'object' and v ? 'ShowStreak' then
        return v in ('{"ShowStreak":true}'::jsonb, '{"ShowStreak":false}'::jsonb);
    end if;
    return werdy_private.sync_valid_before_show_streak(v, kind);
end
$$;

revoke all on function werdy_private.sync_valid(jsonb, text),
    werdy_private.sync_valid_before_show_streak(jsonb, text) from public, anon, authenticated;
commit;

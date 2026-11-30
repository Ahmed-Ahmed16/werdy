begin;
set local request.jwt.claim.sub = '';

insert into auth.users(id, email)
    values ('b1030a5f-2e6d-4107-bb00-000000000001', 'legacy-refresh@boundary.test');
update werdy_private.cohort_settings set value = 1 where key = 'boundary_days_ahead';
set local role authenticated;
set local request.jwt.claim.sub = 'b1030a5f-2e6d-4107-bb00-000000000001';
do $$
declare
    now_ms bigint := public.werdy_sync_server_time();
    today integer := now_ms / 86400000;
    first_order bigint := (public.werdy_day_boundary_begin()->>'upload_order')::bigint;
    expired_window jsonb := jsonb_build_array(jsonb_build_object('day', today - 1,
        'start_ms', (today - 1)::bigint * 86400000, 'end_ms', today::bigint * 86400000));
    legacy_window jsonb := jsonb_build_array(jsonb_build_object('day', today,
        'start_ms', now_ms - 3600000, 'end_ms', now_ms + 82800000));
    location_change jsonb := jsonb_build_array(jsonb_build_object('day', today,
        'start_ms', now_ms - 1800000, 'end_ms', now_ms + 84600000));
begin
    perform public.werdy_day_boundaries_replace_ordered(expired_window, first_order);
    perform public.werdy_day_boundaries_replace(legacy_window);
    perform public.werdy_day_boundaries_replace(location_change);
    if public.werdy_day_boundaries(auth.uid())->'boundaries' is distinct from location_change then
        raise exception 'legacy window could not refresh after a legacy takeover';
    end if;
    perform public.werdy_day_boundaries_replace_ordered(expired_window, first_order);
    if public.werdy_day_boundaries(auth.uid())->'boundaries' is distinct from location_change then
        raise exception 'an old ordered upload overwrote a legacy refresh';
    end if;
end $$;

rollback;

-- Read and write the streak switch through the same RPCs as the app (0068).
begin;
insert into auth.users(id) values ('00000000-0000-4000-8000-000000000068');
set local request.jwt.claim.sub = '00000000-0000-4000-8000-000000000068';
set local role authenticated;

do $$
declare
    shown boolean;
    operation_id integer := 0;
    operation_json jsonb;
    receipt jsonb;
    bad jsonb;
begin
    foreach shown in array array[false, true] loop
        operation_id := operation_id + 1;
        operation_json := pg_catalog.jsonb_build_object('install','streak_test','operation',operation_id,
            'change', pg_catalog.jsonb_build_object('Setting',pg_catalog.jsonb_build_object('ShowStreak',shown)));
        receipt := public.werdy_sync_push(pg_catalog.jsonb_build_array(operation_json));
        assert receipt #> '{changes,0,pending}' = operation_json;
        assert public.werdy_sync_pull(operation_id - 1) = receipt;
    end loop;

    for bad in select pg_catalog.jsonb_array_elements('[
        {"ShowStreak":"yes"}, {"ShowStreak":null}, {"ShowStreak":1},
        {"ShowStreak":true,"Theme":"system"}
    ]') loop
        begin
            perform public.werdy_sync_push(pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
                'install','streak_test','operation',operation_id + 1,'change',pg_catalog.jsonb_build_object('Setting',bad))));
            raise exception 'invalid streak switch accepted: %', bad;
        exception when invalid_parameter_value then null;
        end;
    end loop;
    assert public.werdy_sync_pull(operation_id) = pg_catalog.jsonb_build_object('cursor',operation_id,'changes','[]'::jsonb);
end $$;

rollback;

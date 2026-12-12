-- Read and write palettes through the same RPCs as the mobile app. The server
-- takes any code of 1 to 32 letters a to z and underscores (issue #443), so a
-- palette added later needs no migration.
begin;
insert into auth.users(id) values ('00000000-0000-4000-8000-000000000095');
set local request.jwt.claim.sub = '00000000-0000-4000-8000-000000000095';
set local role authenticated;

do $$
declare
    name text;
    operation_id integer := 0;
    operation_json jsonb;
    receipt jsonb;
    bad jsonb;
begin
    foreach name in array array['gold','fajr','green','cream','sky','gray','purple','night_sky',
        pg_catalog.repeat('z',32)] loop
        operation_id := operation_id + 1;
        operation_json := pg_catalog.jsonb_build_object('install','palette_test','operation',operation_id,
            'change', pg_catalog.jsonb_build_object('Setting',pg_catalog.jsonb_build_object('Palette',name)));
        receipt := public.werdy_sync_push(pg_catalog.jsonb_build_array(operation_json));
        assert receipt #> '{changes,0,pending}' = operation_json;
        assert public.werdy_sync_pull(operation_id - 1) = receipt;
    end loop;

    for bad in select pg_catalog.jsonb_array_elements('[
        {"Palette":"Purple"}, {"Palette":""}, {"Palette":"night-sky"}, {"Palette":"sky2"},
        {"Palette":"sky "}, {"Palette":"zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"}, {"Palette":null},
        {"Palette":7}, {"Palette":["sky"]}, {"Palette":"sky","Theme":"system"}
    ]') loop
        begin
            perform public.werdy_sync_push(pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object(
                'install','palette_test','operation',operation_id + 1,'change',pg_catalog.jsonb_build_object('Setting',bad))));
            raise exception 'invalid palette accepted: %', bad;
        exception when invalid_parameter_value then null;
        end;
    end loop;
    assert public.werdy_sync_pull(operation_id) = pg_catalog.jsonb_build_object('cursor',operation_id,'changes','[]'::jsonb);
end $$;

rollback;

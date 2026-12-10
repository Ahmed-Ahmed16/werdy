-- SQL CI reruns the newest migrations before running these checks.
begin;
insert into auth.users(id) values ('00000000-0000-4000-8000-000000000096');
set local request.jwt.claim.sub = '00000000-0000-4000-8000-000000000096';
set local role authenticated;

do $$
declare
    old_rule jsonb := '{"schedule":"every_day","target":null,"category":"prayer","slot":"fajr"}';
    first_day integer := 20754;
    old_operation jsonb := '{
        "install":"weight_test","operation":1,"change":{"Rule":{
            "id":{"install":"weight_test","sequence":1}
        }}
    }';
    batch jsonb;
    operation_json jsonb;
    receipt jsonb;
    weight integer;
    bad_fields jsonb;
begin
    old_operation := pg_catalog.jsonb_set(old_operation, '{change,Rule,from_day}', pg_catalog.to_jsonb(first_day));
    old_operation := pg_catalog.jsonb_set(old_operation, '{change,Rule,rule}', old_rule);
    batch := pg_catalog.jsonb_build_array(old_operation);
    for weight in 1..5 loop
        operation_json := pg_catalog.jsonb_set(old_operation, '{operation}', pg_catalog.to_jsonb(weight + 1));
        operation_json := pg_catalog.jsonb_set(operation_json, '{change,Rule,from_day}', pg_catalog.to_jsonb(first_day + weight));
        operation_json := pg_catalog.jsonb_set(operation_json, '{change,Rule,rule,weight}', pg_catalog.to_jsonb(weight));
        batch := batch || pg_catalog.jsonb_build_array(operation_json);
    end loop;

    receipt := public.werdy_sync_push(batch);
    assert receipt->>'cursor' = '6';
    for weight in 0..5 loop
        assert (receipt->'changes'->weight->'pending') = batch->weight, 'rule payload changed or reordered';
        assert (receipt->'changes'->weight->'stamp'->>'sequence')::integer = weight + 1;
    end loop;
    assert public.werdy_sync_pull(0) = receipt;

    for bad_fields in select pg_catalog.jsonb_array_elements('[
        {"weight":0}, {"weight":6}, {"weight":"3"}, {"weight":2.5}, {"weight":2.0},
        {"weight":null}, {"weight":true}, {"weight":2,"unknown":true},
        {"weight":2,"target":{"amount":3,"unit":"pages","weight":2}},
        {"target":{"amount":3,"unit":"pages","weight":2}}
    ]') loop
        operation_json := pg_catalog.jsonb_set(old_operation, '{operation}', '7');
        operation_json := pg_catalog.jsonb_set(operation_json, '{change,Rule,rule}', old_rule || bad_fields);
        begin
            perform public.werdy_sync_push(pg_catalog.jsonb_build_array(operation_json));
            raise exception 'invalid weighted rule accepted: %', bad_fields;
        exception when invalid_parameter_value then null;
        end;
    end loop;
    assert public.werdy_sync_pull(0) = receipt;
end $$;

rollback;

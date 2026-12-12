begin;

insert into auth.users(id) values ('00000000-0000-4000-8000-000000000356'),
    ('00000000-0000-4000-8000-000000000357');

set local request.jwt.claim.sub = '00000000-0000-4000-8000-000000000356';
set local role authenticated;

do $$
declare
    legacy jsonb := '{"install":"phone","operation":1,"change":{"Deed":{
        "id":{"install":"phone","sequence":1},
        "row":{"created_on":20754,"archived_from":null,"past_archives":[],
            "name":{"key":"starter-dhuhr"},"starter_key":"dhuhr"}
    }}}';
    header_path text[] := '{change,Deed,row}';
    upgraded jsonb;
    acknowledgement jsonb;
    pulled jsonb;
    bad jsonb;
    invalid_fields jsonb;
    rejected boolean;
begin
    acknowledgement := public.werdy_sync_push(pg_catalog.jsonb_build_array(legacy));
    assert acknowledgement #> '{changes,0,pending}' is not distinct from legacy, 'legacy deed rejected';

    upgraded := pg_catalog.jsonb_set(legacy, '{operation}', '2'::jsonb);
    upgraded := pg_catalog.jsonb_set(upgraded, header_path,
        (upgraded #> header_path) || '{"friday_upgraded":true}'::jsonb);
    acknowledgement := public.werdy_sync_push(pg_catalog.jsonb_build_array(upgraded));
    assert acknowledgement #> '{changes,0,pending}' is not distinct from upgraded, 'push lost the marker';
    assert public.werdy_sync_push(pg_catalog.jsonb_build_array(upgraded)) = acknowledgement, 'retry changed the receipt';
    pulled := public.werdy_sync_pull(0);
    assert pulled #> '{changes,1,pending}' is not distinct from upgraded, 'pull lost the marker';

    for invalid_fields in select pg_catalog.jsonb_array_elements('[
        {"friday_upgraded":false}, {"friday_upgraded":"true"}, {"friday_upgraded":1},
        {"friday_upgraded":null}, {"unknown":true}, {"created_on":"20754"},
        {"past_archives":[[20756,20755]]}, {"cohort_deed":{}},
        {"added_by":"00000000-0000-4000-8000-000000000357"}, {"cohort_locked":false},
        {"starter_edit":{"rename":true,"archive":"keep"}}
    ]') loop
        bad := pg_catalog.jsonb_set(upgraded, header_path, (upgraded #> header_path) || invalid_fields);
        bad := pg_catalog.jsonb_set(bad, '{operation}', '3'::jsonb);
        rejected := false;
        begin
            perform public.werdy_sync_push(pg_catalog.jsonb_build_array(bad));
        exception when invalid_parameter_value then rejected := true;
        end;
        assert rejected, pg_catalog.format('accepted invalid deed header %s', invalid_fields);
    end loop;
    assert public.werdy_sync_pull(0) = pulled, 'invalid operations changed the stream';
end $$;

set local request.jwt.claim.sub = '00000000-0000-4000-8000-000000000357';

do $$
begin
    assert public.werdy_sync_pull(0) = '{"changes":[],"cursor":0}'::jsonb;
    assert not exists (select 1 from public.werdy_sync_changes);
end $$;

reset role;

do $$
begin
    assert not pg_catalog.has_function_privilege('anon', 'werdy_private.sync_valid(jsonb,text)', 'execute');
    assert not pg_catalog.has_function_privilege('authenticated', 'werdy_private.sync_valid(jsonb,text)', 'execute');
    -- The flat validator (20261212100100) dropped this wrapper. Either way no
    -- client may run it.
    assert pg_catalog.to_regprocedure('werdy_private.sync_valid_before_friday_upgraded(jsonb,text)') is null
        or not pg_catalog.has_function_privilege('anon', 'werdy_private.sync_valid_before_friday_upgraded(jsonb,text)', 'execute');
    assert pg_catalog.to_regprocedure('werdy_private.sync_valid_before_friday_upgraded(jsonb,text)') is null
        or not pg_catalog.has_function_privilege('authenticated', 'werdy_private.sync_valid_before_friday_upgraded(jsonb,text)', 'execute');
end $$;

rollback;

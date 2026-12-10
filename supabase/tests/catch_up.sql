-- Read and write catch up fields through the same RPCs as the app.
begin;
insert into auth.users(id) values ('00000000-0000-4000-8000-000000000097');
set local request.jwt.claim.sub = '00000000-0000-4000-8000-000000000097';
set local role authenticated;

do $$
declare
    rule jsonb := '{"schedule":"every_day","target":null,"category":"prayer","slot":"fajr"}';
    rule_change jsonb := '{"Rule":{"id":{"install":"catch_up_test","sequence":1},"from_day":20754}}';
    entry jsonb := '{"mark":{"partial":{"numerator":1,"denominator":2}},"entered_on":20755}';
    mark_change jsonb := '{"Mark":{"id":{"install":"catch_up_test","sequence":1},"day":20754}}';
    catch_up jsonb := '{
        "part":{"numerator":1,"denominator":2},
        "factor":{"numerator":0,"denominator":1},
        "made_on":20755
    }';
    half jsonb := '{"numerator":1,"denominator":2}';
    batch jsonb;
    receipt jsonb;
    change jsonb;
    operation_id integer := 0;
    invalid_operations jsonb := '[]';
    bad jsonb;
begin
    batch := '[]';
    for change in
        select pg_catalog.jsonb_set(rule_change, '{Rule,rule}', rule || fields)
        from pg_catalog.jsonb_array_elements('[
            {}, {"weight":5}, {"catch_up":false}, {"catch_up":false,"weight":5}
        ]') as cases(fields)
        union all
        select pg_catalog.jsonb_set(mark_change, '{Mark,entry}', value)
        from pg_catalog.jsonb_array_elements(pg_catalog.jsonb_build_array(
            entry, entry || pg_catalog.jsonb_build_object('catch_up', catch_up), 'null'::jsonb
        )) as cases(value)
        union all
        select pg_catalog.jsonb_build_object('Setting', pg_catalog.jsonb_build_object('CatchUpFactor', value))
        from pg_catalog.jsonb_array_elements(pg_catalog.jsonb_build_array(
            half, '{"numerator":0,"denominator":1}'::jsonb, '{"numerator":1,"denominator":1}'::jsonb,
            '{"numerator":340282366920938463463374607431768211455,
              "denominator":340282366920938463463374607431768211455}'::jsonb
        )) as cases(value)
        union all
        select '{"Setting":{"CatchUpDefaultsApplied":true}}'::jsonb
    loop
        operation_id := operation_id + 1;
        batch := batch || pg_catalog.jsonb_build_object(
            'install', 'catch_up_test', 'operation', operation_id, 'change', change);
    end loop;
    receipt := public.werdy_sync_push(batch);
    assert receipt->>'cursor' = operation_id::text;
    for index in 0..operation_id - 1 loop
        assert receipt #> array['changes', index::text, 'pending'] = batch->index,
            'catch up payload changed or reordered';
    end loop;
    assert public.werdy_sync_pull(0) = receipt;

    for change in
        select pg_catalog.jsonb_set(rule_change, '{Rule,rule}', rule || fields)
        from pg_catalog.jsonb_array_elements('[
            {"catch_up":true}, {"catch_up":"false"}, {"catch_up":0}, {"catch_up":null},
            {"catch_up":{}}, {"catch_up":[]}, {"catch_up":false,"unknown":true},
            {"catch_up":false,"weight":0}, {"catch_up":false,"weight":6},
            {"catch_up":false,"weight":"2"}, {"catch_up":false,"weight":2.0},
            {"catch_up":false,"weight":null}, {"catch_up":true,"weight":2}
        ]') as cases(fields)
        union all
        select pg_catalog.jsonb_set(mark_change, '{Mark,entry}',
            entry || pg_catalog.jsonb_build_object('catch_up', value))
        from pg_catalog.jsonb_array_elements(pg_catalog.jsonb_build_array(
            'null'::jsonb, true, '[]'::jsonb, '1'::jsonb,
            catch_up - 'part', catch_up - 'factor', catch_up - 'made_on',
            catch_up || '{"unknown":true}', catch_up || '{"part":{"numerator":0,"denominator":1}}',
            catch_up || '{"part":{"numerator":2,"denominator":1}}',
            catch_up || '{"factor":{"numerator":1,"denominator":0}}',
            catch_up || '{"made_on":"20755"}', catch_up || '{"made_on":20755.0}',
            catch_up || '{"made_on":2147483648}'
        )) as cases(value)
        union all
        select pg_catalog.jsonb_set(mark_change, '{Mark,entry}',
            entry || fields || pg_catalog.jsonb_build_object('catch_up', catch_up))
        from pg_catalog.jsonb_array_elements('[
            {"unknown":true}, {"mark":"half"}, {"entered_on":"20755"}
        ]') as cases(fields)
        union all
        select pg_catalog.jsonb_build_object('Setting', pg_catalog.jsonb_build_object('CatchUpFactor', value))
        from pg_catalog.jsonb_array_elements('[
            null, 0.5, "half", [], {},
            {"numerator":1},
            {"numerator":1,"denominator":2,"unknown":true},
            {"numerator":1,"denominator":0},
            {"numerator":3,"denominator":2},
            {"numerator":-1,"denominator":2},
            {"numerator":1.0,"denominator":2},
            {"numerator":"1","denominator":2},
            {"numerator":1,"denominator":340282366920938463463374607431768211456}
        ]') as cases(value)
        union all
        select pg_catalog.jsonb_build_object('Setting',
            pg_catalog.jsonb_build_object('CatchUpFactor', half, 'Palette', 'gold'))
        union all
        select pg_catalog.jsonb_build_object('Setting', pg_catalog.jsonb_build_object('CatchUpFactor', half),
            'ChosenSet', '{"key":"test","chosen":true}'::jsonb)
        union all
        select pg_catalog.jsonb_build_object('Setting', pg_catalog.jsonb_build_object('CatchUpDefaultsApplied', value))
        from pg_catalog.jsonb_array_elements('[false, null, "true", "false", 1, [], {}]') as cases(value)
        union all
        select pg_catalog.jsonb_build_object('Setting',
            pg_catalog.jsonb_build_object('CatchUpDefaultsApplied', true, 'CatchUpFactor', half))
        union all
        select '{"Setting":{"CatchUpDefaultsApplied":true},"ChosenSet":{"key":"test","chosen":true}}'::jsonb
    loop
        invalid_operations := invalid_operations || pg_catalog.jsonb_build_object(
            'install', 'catch_up_test', 'operation', operation_id + 1, 'change', change);
    end loop;
    change := pg_catalog.jsonb_build_object('Setting', pg_catalog.jsonb_build_object('CatchUpFactor', half));
    invalid_operations := invalid_operations || pg_catalog.jsonb_build_array(
        pg_catalog.jsonb_build_object('install', 'catch_up_test', 'operation', 0, 'change', change),
        pg_catalog.jsonb_build_object('install', 'invalid-install', 'operation', operation_id + 1, 'change', change),
        pg_catalog.jsonb_build_object('install', 'catch_up_test', 'operation', operation_id + 1, 'change', change,
            'unknown', true)
    );
    for bad in select pg_catalog.jsonb_array_elements(invalid_operations) loop
        begin
            perform public.werdy_sync_push(pg_catalog.jsonb_build_array(bad));
            raise exception 'invalid catch up operation accepted: %', bad;
        exception when invalid_parameter_value then null;
        end;
    end loop;
    assert public.werdy_sync_pull(0) = receipt;
end $$;

rollback;

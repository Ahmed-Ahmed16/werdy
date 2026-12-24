-- Amounts with a fraction (issue #530) travel as hundredths, and each amount
-- has one accepted form. Rust also reads these cases, so the server and the
-- app agree on every one of them.
begin;

do $$
begin
    assert not pg_catalog.has_function_privilege('anon', 'werdy_private.sync_valid(jsonb,text)', 'execute');
    assert not pg_catalog.has_function_privilege('authenticated', 'werdy_private.sync_valid(jsonb,text)', 'execute');
end $$;

do $$
declare
    cases jsonb := $cases$[
      {"kind":"mark","value":{"count":20},"accepted":true},
      {"kind":"mark","value":{"count":0},"accepted":true},
      {"kind":"mark","value":{"hundredths":2050},"accepted":true},
      {"kind":"mark","value":{"hundredths":1},"accepted":true},
      {"kind":"mark","value":{"hundredths":429496729499},"accepted":true},
      {"kind":"mark","value":{"hundredths":200},"accepted":false},
      {"kind":"mark","value":{"hundredths":0},"accepted":false},
      {"kind":"mark","value":{"hundredths":-50},"accepted":false},
      {"kind":"mark","value":{"hundredths":2050.5},"accepted":false},
      {"kind":"mark","value":{"hundredths":2050.0},"accepted":false},
      {"kind":"mark","value":{"hundredths":"2050"},"accepted":false},
      {"kind":"mark","value":{"hundredths":null},"accepted":false},
      {"kind":"mark","value":{"hundredths":429496729500},"accepted":false},
      {"kind":"mark","value":{"hundredths":429496729501},"accepted":false},
      {"kind":"mark","value":{"hundredths":18446744073709551616},"accepted":false},
      {"kind":"mark","value":{"count":20.5},"accepted":false},
      {"kind":"mark","value":{"count":1,"hundredths":50},"accepted":false},
      {"kind":"target","value":{"amount":20,"unit":"pages"},"accepted":true},
      {"kind":"target","value":{"hundredths":2050,"unit":"pages"},"accepted":true},
      {"kind":"target","value":{"hundredths":50,"unit":"times"},"accepted":true},
      {"kind":"target","value":{"hundredths":200,"unit":"pages"},"accepted":false},
      {"kind":"target","value":{"hundredths":0,"unit":"pages"},"accepted":false},
      {"kind":"target","value":{"hundredths":-50,"unit":"pages"},"accepted":false},
      {"kind":"target","value":{"hundredths":2050.5,"unit":"pages"},"accepted":false},
      {"kind":"target","value":{"hundredths":"2050","unit":"pages"},"accepted":false},
      {"kind":"target","value":{"hundredths":429496729501,"unit":"pages"},"accepted":false},
      {"kind":"target","value":{"amount":20,"hundredths":2050,"unit":"pages"},"accepted":false},
      {"kind":"target","value":{"amount":null,"hundredths":2050,"unit":"pages"},"accepted":false},
      {"kind":"target","value":{"amount":20.5,"unit":"pages"},"accepted":false},
      {"kind":"target","value":{"amount":0,"unit":"pages"},"accepted":false},
      {"kind":"target","value":{"unit":"pages"},"accepted":false},
      {"kind":"target","value":{"hundredths":2050},"accepted":false},
      {"kind":"target","value":{"hundredths":2050,"unit":""},"accepted":false}
    ]$cases$;
    c jsonb;
    change jsonb;
    accepted boolean;
    got boolean;
begin
    for c in select pg_catalog.jsonb_array_elements(cases) loop
        accepted := (c->>'accepted')::boolean;
        got := werdy_private.sync_valid(c->'value', c->>'kind');
        assert got is not distinct from accepted,
            pg_catalog.format('%s: gave %s, wanted %s', c, got, accepted);
        -- The same value on the path a push takes.
        change := case c->>'kind'
            when 'mark' then pg_catalog.jsonb_build_object('Mark', pg_catalog.jsonb_build_object(
                'id', pg_catalog.jsonb_build_object('install', 't', 'sequence', 1), 'day', 20754,
                'entry', pg_catalog.jsonb_build_object('mark', c->'value', 'entered_on', 20754)))
            else pg_catalog.jsonb_build_object('Rule', pg_catalog.jsonb_build_object(
                'id', pg_catalog.jsonb_build_object('install', 't', 'sequence', 1), 'from_day', 20754,
                'rule', pg_catalog.jsonb_build_object('schedule', 'every_day', 'target', c->'value',
                    'category', 'quran', 'slot', 'any_time')))
        end;
        got := werdy_private.sync_valid(pg_catalog.jsonb_build_object(
            'install', 'decimal_test', 'operation', 1, 'change', change), 'pending');
        assert got is not distinct from accepted,
            pg_catalog.format('%s: pending gave %s, wanted %s', c, got, accepted);
    end loop;
end $$;

rollback;

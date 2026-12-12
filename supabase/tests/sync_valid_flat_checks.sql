-- The flat sync validator (issue #451) gives the same answers as the old chain
-- of sync_valid_before_* wrappers. Every case below was also run against that
-- chain. Each pending row goes through the same path a push takes.
begin;

do $$
declare
    name text;
begin
    foreach name in array array['show_streak', 'friday_upgraded', 'palette', 'palette_code', 'starter_aliases', 'deed_notes'] loop
        assert pg_catalog.to_regprocedure(pg_catalog.format('werdy_private.sync_valid_before_%s(jsonb,text)', name)) is null,
            pg_catalog.format('wrapper sync_valid_before_%s still exists', name);
    end loop;
    assert not exists (select 1 from pg_catalog.pg_proc
        where pg_catalog.strpos(prosrc, 'sync_valid_before_') > 0), 'a function still calls an old wrapper';
    assert not pg_catalog.has_function_privilege('anon', 'werdy_private.sync_valid(jsonb,text)', 'execute');
    assert not pg_catalog.has_function_privilege('authenticated', 'werdy_private.sync_valid(jsonb,text)', 'execute');
end $$;

create temporary table sync_valid_cases(label text, kind text, v jsonb, expected boolean) on commit drop;
insert into sync_valid_cases values
    -- Valid changes, one of each kind.
    ('deed', 'change', '{"Deed":{"id":{"install":"t","sequence":1},"row":{"created_on":20754,"archived_from":20758,"past_archives":[[20754,20755]],"name":{"text":"Prayer"},"starter_key":null}}}', true),
    ('deed removed', 'change', '{"Deed":{"id":{"install":"t","sequence":1},"row":null}}', true),
    ('friday marker', 'change', '{"Deed":{"id":{"install":"t","sequence":1},"row":{"created_on":20754,"archived_from":null,"past_archives":[],"name":{"key":"starter-dhuhr"},"starter_key":"dhuhr","friday_upgraded":true}}}', true),
    ('rule weekdays', 'change', '{"Rule":{"id":{"install":"t","sequence":1},"from_day":20755,"rule":{"schedule":{"weekdays":["monday","friday"]},"target":{"amount":5,"unit":"pages"},"category":"quran","slot":"night"}}}', true),
    ('rule hijri', 'change', '{"Rule":{"id":{"install":"t","sequence":1},"from_day":20756,"rule":{"schedule":{"hijri":{"month":9,"first_day":1,"last_day":30}},"target":null,"category":"fasting","slot":"any_time"}}}', true),
    ('rule when it comes up', 'change', '{"Rule":{"id":{"install":"t","sequence":1},"from_day":20756,"rule":{"schedule":"when_it_comes_up","target":null,"category":"other","slot":"any_time"}}}', true),
    ('mark partial', 'change', '{"Mark":{"id":{"install":"t","sequence":1},"day":20755,"entry":{"mark":{"partial":{"numerator":1,"denominator":2}},"entered_on":20755}}}', true),
    ('mark cleared', 'change', '{"Mark":{"id":{"install":"t","sequence":1},"day":20758,"entry":null}}', true),
    ('day note', 'change', '{"Note":{"day":20754,"note":{"text":"ill","credit":"half","entered_on":20754}}}', true),
    ('language', 'change', '{"Setting":{"Language":"ar"}}', true),
    ('calendar', 'change', '{"Setting":{"Calendar":{"first_offset":1,"later_offsets":[[20754,0],[20755,-1]]}}}', true),
    ('palette', 'change', '{"Setting":{"Palette":"gold"}}', true),
    ('show streak', 'change', '{"Setting":{"ShowStreak":false}}', true),
    ('chosen set', 'change', '{"ChosenSet":{"key":"prayers","chosen":true}}', true),
    ('deed note number id', 'change', '{"DeedNote":{"id":51,"note":{"day":20755,"text":"Keep","credit":"half","deeds":[{"install":"t","sequence":1}],"entered_on":20755}}}', true),
    ('deed note text id', 'change', '{"DeedNote":{"id":"ffffffffffffffffffffffffffffffff","note":{"day":20754,"text":"","credit":"full","deeds":[{"install":"t","sequence":1}],"entered_on":20754}}}', true),
    ('deed note removed', 'change', '{"DeedNote":{"id":"0000000000000001ffffffffffffffff","note":null}}', true),
    ('starter alias', 'change', '{"StarterDeedAlias":{"from":{"install":"t","sequence":1},"into":{"install":"u","sequence":1}}}', true),
    -- Invalid changes.
    ('friday marker false', 'change', '{"Deed":{"id":{"install":"t","sequence":1},"row":{"created_on":20754,"archived_from":null,"past_archives":[],"name":null,"starter_key":null,"friday_upgraded":false}}}', false),
    ('friday marker on a bad deed', 'change', '{"Deed":{"id":{"install":"t","sequence":1},"row":{"created_on":"20754","archived_from":null,"past_archives":[],"name":null,"starter_key":null,"friday_upgraded":true}}}', false),
    ('archives out of order', 'change', '{"Deed":{"id":{"install":"t","sequence":1},"row":{"created_on":20754,"archived_from":null,"past_archives":[[20756,20755]],"name":null,"starter_key":null}}}', false),
    ('install with a space', 'change', '{"Deed":{"id":{"install":"a b","sequence":1},"row":null}}', false),
    ('sequence zero', 'change', '{"Deed":{"id":{"install":"t","sequence":0},"row":null}}', false),
    ('repeated weekday', 'change', '{"Rule":{"id":{"install":"t","sequence":1},"from_day":20755,"rule":{"schedule":{"weekdays":["monday","monday"]},"target":null,"category":"c","slot":"s"}}}', false),
    ('hijri day 31', 'change', '{"Rule":{"id":{"install":"t","sequence":1},"from_day":20756,"rule":{"schedule":{"hijri":{"month":9,"first_day":1,"last_day":31}},"target":null,"category":"c","slot":"s"}}}', false),
    ('zero target', 'change', '{"Rule":{"id":{"install":"t","sequence":1},"from_day":20756,"rule":{"schedule":"every_day","target":{"amount":0,"unit":"pages"},"category":"c","slot":"s"}}}', false),
    ('partial above one', 'change', '{"Mark":{"id":{"install":"t","sequence":1},"day":20755,"entry":{"mark":{"partial":{"numerator":3,"denominator":2}},"entered_on":20755}}}', false),
    ('empty note with no credit', 'change', '{"Note":{"day":20754,"note":{"text":"","credit":"none","entered_on":20754}}}', false),
    ('calendar not increasing', 'change', '{"Setting":{"Calendar":{"first_offset":1,"later_offsets":[[20755,0],[20755,-1]]}}}', false),
    -- Any palette code of the right shape is accepted since #443.
    ('palette code this build does not know', 'change', '{"Setting":{"Palette":"red"}}', true),
    ('palette code with a capital', 'change', '{"Setting":{"Palette":"Red"}}', false),
    ('palette code with a hyphen', 'change', '{"Setting":{"Palette":"night-sky"}}', false),
    ('palette and theme together', 'change', '{"Setting":{"Palette":"gold","Theme":"dark"}}', false),
    ('show streak as text', 'change', '{"Setting":{"ShowStreak":"yes"}}', false),
    ('show streak and theme together', 'change', '{"Setting":{"ShowStreak":true,"Theme":"dark"}}', false),
    ('unknown setting', 'change', '{"Setting":{"Font":"large"}}', false),
    ('deed note text id with zero first half', 'change', '{"DeedNote":{"id":"0000000000000000ffffffffffffffff","note":null}}', false),
    ('deed note upper case id', 'change', '{"DeedNote":{"id":"FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF","note":null}}', false),
    ('deed note id zero', 'change', '{"DeedNote":{"id":0,"note":null}}', false),
    ('deed note with no deeds', 'change', '{"DeedNote":{"id":5,"note":{"day":20755,"text":"Keep","credit":"half","deeds":[],"entered_on":20755}}}', false),
    ('deed note beside a setting', 'change', '{"DeedNote":{"id":5,"note":null},"Setting":{"Palette":"gold"}}', false),
    ('starter alias into itself', 'change', '{"StarterDeedAlias":{"from":{"install":"t","sequence":1},"into":{"install":"t","sequence":1}}}', false),
    ('starter alias with extra field', 'change', '{"StarterDeedAlias":{"from":{"install":"t","sequence":1},"into":{"install":"u","sequence":1},"note":null}}', false),
    ('unknown change', 'change', '{"Cohort":{}}', false),
    ('two changes in one', 'change', '{"Setting":{"Theme":"dark"},"ChosenSet":{"key":"k","chosen":true}}', false),
    -- Bare values and kinds.
    ('sql null', 'change', null, false),
    ('json null', 'change', 'null', false),
    ('unknown kind', 'bogus', '1', false),
    ('day', 'day', '20754', true),
    ('day too large', 'day', '2147483648', false),
    ('offset', 'offset', '-1', true),
    ('offset too large', 'offset', '2', false),
    ('install', 'install', '"phone_1"', true),
    ('schedule word', 'schedule', '"once_a_week"', true),
    ('mark word', 'mark', '"missed"', true),
    ('show streak setting', 'setting', '{"ShowStreak":true}', true),
    ('friday marker deed', 'deed', '{"created_on":20754,"archived_from":null,"past_archives":[],"name":null,"starter_key":null,"friday_upgraded":true}', true);

do $$
declare
    c record;
    pending jsonb;
    got boolean;
begin
    for c in select * from sync_valid_cases loop
        got := werdy_private.sync_valid(c.v, c.kind);
        assert got is not distinct from c.expected,
            pg_catalog.format('%s: sync_valid(%s) gave %s, wanted %s', c.label, c.kind, got, c.expected);
        if c.kind = 'change' and c.v is not null then
            pending := pg_catalog.jsonb_build_object('install', 'flat_test', 'operation', 1, 'change', c.v);
            got := werdy_private.sync_valid(pending, 'pending');
            assert got = c.expected, pg_catalog.format('%s: pending gave %s, wanted %s', c.label, got, c.expected);
            -- A bad envelope fails whatever the change is.
            assert not werdy_private.sync_valid(pending || '{"operation":0}', 'pending'), c.label;
            assert not werdy_private.sync_valid(pending || '{"extra":1}', 'pending'), c.label;
        end if;
    end loop;
end $$;

rollback;

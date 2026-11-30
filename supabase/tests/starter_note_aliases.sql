begin;
set local request.jwt.claim.sub = '';
create temporary table alias_test(owner uuid);
insert into alias_test values (pg_catalog.gen_random_uuid());
insert into auth.users(id, email) select owner, 'alias@test.example' from alias_test;
select pg_catalog.set_config('request.jwt.claims',
    pg_catalog.jsonb_build_object('sub', owner, 'role', 'authenticated')::text, true) from alias_test;
set local role authenticated;

do $$
declare
    op jsonb := '{"install":"phone","operation":1,"change":{"DeedNote":{"id":"ffffffffffffffffffffffffffffffff","note":{"day":20754,"text":"Ill","credit":"half","deeds":[{"install":"phone","sequence":1}],"entered_on":20754}}}}';
    alias_row jsonb := '{"install":"phone","operation":2,"change":{"StarterDeedAlias":{"from":{"install":"phone","sequence":1},"into":{"install":"other","sequence":1}}}}';
    rejected boolean;
    bad_id text;
begin
    perform public.werdy_sync_push(pg_catalog.jsonb_build_array(op, alias_row));
    if public.werdy_sync_pull(0)->'changes'->0 #>> '{pending,change,DeedNote,id}'
        is distinct from 'ffffffffffffffffffffffffffffffff' then
        raise exception 'wide note id did not round trip';
    end if;
    if public.werdy_sync_pull(0)->'changes'->1 #> '{pending,change}'
        is distinct from alias_row->'change' then
        raise exception 'starter alias did not round trip';
    end if;
    foreach bad_id in array array['fffffffffffffffffffffffffffffff',
        'gggggggggggggggggggggggggggggggg', '0000000000000000ffffffffffffffff'] loop
        rejected := false;
        begin
            perform public.werdy_sync_push(pg_catalog.jsonb_build_array(
                pg_catalog.jsonb_set(op, '{change,DeedNote,id}', pg_catalog.to_jsonb(bad_id))));
        exception when invalid_parameter_value then
            rejected := sqlerrm = 'invalid sync operation';
        end;
        if not rejected then raise exception 'bad wide note id was accepted'; end if;
    end loop;
end $$;
rollback;

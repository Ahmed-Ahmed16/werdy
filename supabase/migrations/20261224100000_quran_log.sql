-- Accept Quran logs and the Quran plan (#530). A log is
-- {"QuranLog":{"id":"<32 hex>","log":{...}}}, or a null log once deleted. The
-- plan is {"Setting":{"QuranPlan":{"direction":...,"new_paused":...}}}. A
-- watcher can not write either: werdy_private.watcher_op_kind stays unchanged.
-- This is the sync_valid from 20261224000000_decimal_amounts.sql with only
-- those two checks and their variables added.
-- Safe to rerun: the function is replaced in place.
begin;

create or replace function werdy_private.sync_valid(v jsonb, kind text)
returns boolean language plpgsql immutable set search_path = '' as $$
declare
    ok boolean := false;
    tag text;
    body jsonb;
    child jsonb;
    note jsonb;
    note_id text;
    previous_day bigint;
    start_day bigint;
    end_day bigint;
    quran jsonb;
    quran_id text;
    last_end bigint;
    range_start bigint;
    range_end bigint;
begin
    -- Changes added after the first wire format. Older clients keep rows they
    -- cannot read and go on syncing (decision 0052).

    -- The streak and badges switch is its own settings row (0068).
    if kind = 'setting' and pg_catalog.jsonb_typeof(v) = 'object' and v ? 'ShowStreak' then
        return v in ('{"ShowStreak":true}'::jsonb, '{"ShowStreak":false}'::jsonb);
    end if;

    -- A deed header may carry the Friday upgrade marker, and only as true.
    -- The rest of the header is checked as an ordinary deed below.
    if kind = 'deed' and pg_catalog.jsonb_typeof(v) = 'object' and v ? 'friday_upgraded' then
        if v->'friday_upgraded' <> 'true'::jsonb then return false; end if;
        v := v - 'friday_upgraded';
    end if;

    -- Each palette is its own settings row. Any code of the right shape
    -- works (#443): 1 to 32 of the letters a to z and underscores, the same
    -- rule as `cargo xtask palettes`. A client that does not know a code
    -- keeps that row unread (0052).
    if kind = 'setting' and v ? 'Palette' then
        return pg_catalog.jsonb_typeof(v) = 'object'
            and v = pg_catalog.jsonb_build_object('Palette', v->'Palette')
            and pg_catalog.jsonb_typeof(v->'Palette') = 'string'
            and (v->>'Palette') ~ '^[a-z_]{1,32}$';
    end if;

    -- A starter merge publishes its own row and never resends a saved note.
    if kind = 'change' and v ? 'StarterDeedAlias' then
        body := v->'StarterDeedAlias';
        return werdy_private.sync_object(v, array['StarterDeedAlias'])
            and werdy_private.sync_object(body, array['from','into'])
            and werdy_private.sync_valid(body->'from','id')
            and werdy_private.sync_valid(body->'into','id')
            and body->'from' <> body->'into';
    end if;

    -- A deed note id is either a positive number or 32 hex digits whose first
    -- half is not zero. A text id is checked, then the note is checked as if
    -- its id were the number 1.
    if kind = 'change' and pg_catalog.jsonb_typeof(v #> '{DeedNote,id}') = 'string' then
        note_id := v #>> '{DeedNote,id}';
        if not (note_id ~ '^[0-9a-f]{32}$'
            and pg_catalog.left(note_id, 16) <> '0000000000000000') then return false; end if;
        v := pg_catalog.jsonb_set(v, '{DeedNote,id}', '1'::jsonb);
    end if;

    -- A deed note change. A null kind also lands here, as it did in the chain;
    -- no caller passes one.
    if (kind = 'change' or kind is null) and coalesce(v ? 'DeedNote', false) then
        body := v->'DeedNote';
        if not werdy_private.sync_object(v, array['DeedNote'])
            or not werdy_private.sync_object(body, array['id','note'])
            or not werdy_private.sync_valid(body->'id','positive_u64') then
            return false;
        end if;
        note := body->'note';
        if note = 'null'::jsonb then return true; end if;
        if not coalesce(werdy_private.sync_object(note, array['day','text','credit','deeds','entered_on'])
            and werdy_private.sync_valid(note->'day','day')
            and werdy_private.sync_valid(note->'text','note_text')
            and werdy_private.sync_valid(note->'entered_on','day')
            and note->'credit' in ('"none"'::jsonb, '"half"'::jsonb, '"full"'::jsonb)
            and (note->>'text' <> '' or note->>'credit' <> 'none')
            and pg_catalog.jsonb_typeof(note->'deeds') = 'array', false) then
            return false;
        end if;
        if pg_catalog.jsonb_array_length(note->'deeds') = 0 then return false; end if;
        for child in select pg_catalog.jsonb_array_elements(note->'deeds') loop
            if not werdy_private.sync_valid(child,'id') then return false; end if;
        end loop;
        return true;
    end if;

    -- The Quran plan is its own settings row. The app reads the directions
    -- from its data, so any short key passes, or null for the default (#530).
    if kind = 'setting' and pg_catalog.jsonb_typeof(v) = 'object' and v ? 'QuranPlan' then
        body := v->'QuranPlan';
        if not (werdy_private.sync_object(v, array['QuranPlan'])
            and werdy_private.sync_object(body, array['direction','new_paused'])) then return false; end if;
        return coalesce(pg_catalog.jsonb_typeof(body->'new_paused') = 'boolean'
            and (body->'direction' = 'null'::jsonb
                or werdy_private.sync_valid(body->'direction','key')), false);
    end if;

    -- A Quran log change (#530). The id is 32 hex digits, not all zeros. The
    -- number 1 is the one row "memorised before": it has no day and may hold
    -- nothing. Ranges are half ayahs from 0 to 12472, sorted with gaps.
    if kind = 'change' and pg_catalog.jsonb_typeof(v) = 'object' and v ? 'QuranLog' then
        body := v->'QuranLog';
        if not (werdy_private.sync_object(v, array['QuranLog'])
            and werdy_private.sync_object(body, array['id','log'])) then return false; end if;
        if pg_catalog.jsonb_typeof(body->'id') <> 'string' then return false; end if;
        quran_id := body->>'id';
        if quran_id !~ '^[0-9a-f]{32}$' or quran_id = pg_catalog.repeat('0', 32) then return false; end if;
        quran := body->'log';
        if quran = 'null'::jsonb then return true; end if;
        if not coalesce(werdy_private.sync_object(quran, array['kind','day','ranges','filled','entered_on'])
            and quran->'kind' in ('"memorised"'::jsonb, '"revised"'::jsonb, '"before"'::jsonb)
            and (quran->>'kind' = 'before') = (quran_id = pg_catalog.repeat('0', 31) || '1')
            and case when quran->>'kind' = 'before' then quran->'day' = 'null'::jsonb
                else werdy_private.sync_valid(quran->'day','day') end
            and werdy_private.sync_valid(quran->'entered_on','day')
            and pg_catalog.jsonb_typeof(quran->'ranges') = 'array'
            and pg_catalog.jsonb_typeof(quran->'filled') = 'array', false) then
            return false;
        end if;
        if pg_catalog.jsonb_array_length(quran->'ranges') > 200
            or pg_catalog.jsonb_array_length(quran->'filled') > 8
            or (quran->>'kind' <> 'before' and pg_catalog.jsonb_array_length(quran->'ranges') = 0)
            then return false; end if;
        last_end := -1;
        for child in select pg_catalog.jsonb_array_elements(quran->'ranges') loop
            if pg_catalog.jsonb_typeof(child) <> 'array' then return false; end if;
            if pg_catalog.jsonb_array_length(child) <> 2
                or not werdy_private.sync_valid(child->0,'u32')
                or not werdy_private.sync_valid(child->1,'u32') then return false; end if;
            range_start := (child->>0)::bigint;
            range_end := (child->>1)::bigint;
            if range_start <= last_end or range_end <= range_start or range_end > 12472 then
                return false;
            end if;
            last_end := range_end;
        end loop;
        for child in select pg_catalog.jsonb_array_elements(quran->'filled') loop
            if not werdy_private.sync_valid(child,'id') then return false; end if;
        end loop;
        return true;
    end if;

    -- The first wire format (20261028000000_sync.sql and its later copies).
    if v is null then return false; end if;
    case kind
    when 'day', 'u32', 'u64', 'positive_u64', 'u128', 'offset', 'hundredths' then
        if pg_catalog.jsonb_typeof(v) <> 'number' or v::text !~ '^-?(0|[1-9][0-9]*)$'
            then return false; end if;
        case kind
        when 'day' then ok := v::text::numeric between -2147483648 and 2147483647;
        when 'u32' then ok := v::text::numeric between 0 and 4294967295;
        when 'u64' then ok := v::text::numeric between 0 and 18446744073709551615;
        when 'positive_u64' then ok := v::text::numeric between 1 and 18446744073709551615;
        when 'u128' then ok := v::text::numeric between 0 and 340282366920938463463374607431768211455;
        when 'offset' then ok := v::text::numeric between -1 and 1;
        -- An amount with a fraction, at most u32::MAX whole (#530). A whole
        -- amount has its own form, so it is refused here.
        when 'hundredths' then ok := v::text::numeric between 1 and 429496729500
            and pg_catalog.mod(v::text::numeric, 100) <> 0;
        end case;
    when 'install', 'key', 'name_text', 'note_text', 'language' then
        if pg_catalog.jsonb_typeof(v) <> 'string' then return false; end if;
        tag := v #>> '{}';
        case kind
        when 'install' then ok := tag ~ '^[A-Za-z0-9_]{1,128}$';
        when 'key' then ok := pg_catalog.octet_length(tag) between 1 and 128;
        when 'name_text' then ok := pg_catalog.octet_length(tag) <= 1024;
        when 'note_text' then ok := pg_catalog.octet_length(tag) <= 8192;
        when 'language' then ok := pg_catalog.octet_length(tag) between 1 and 16;
        end case;
    when 'id' then
        ok := werdy_private.sync_object(v, array['install','sequence'])
            and werdy_private.sync_valid(v->'install', 'install')
            and werdy_private.sync_valid(v->'sequence', 'positive_u64');
    when 'pending' then
        ok := werdy_private.sync_object(v, array['install','operation','change'])
            and werdy_private.sync_valid(v->'install', 'install')
            and werdy_private.sync_valid(v->'operation', 'positive_u64')
            and werdy_private.sync_valid(v->'change', 'change');
    when 'change', 'setting', 'name', 'schedule', 'mark' then
        if kind = 'schedule' and v in ('"every_day"'::jsonb, '"once_a_week"'::jsonb,
            '"when_it_comes_up"'::jsonb) then return true; end if;
        if kind = 'mark' and v in ('"done"'::jsonb, '"missed"'::jsonb) then return true; end if;
        if pg_catalog.jsonb_typeof(v) <> 'object' then return false; end if;
        if (select pg_catalog.count(*) from pg_catalog.jsonb_object_keys(v)) <> 1 then return false; end if;
        select entry.key, entry.value into tag, body from pg_catalog.jsonb_each(v) as entry;
        case kind
        when 'change' then
            case tag
            when 'Deed' then ok := werdy_private.sync_object(body, array['id','row'])
                and werdy_private.sync_valid(body->'id','id')
                and (body->'row' = 'null'::jsonb or werdy_private.sync_valid(body->'row','deed'));
            when 'Rule' then ok := werdy_private.sync_object(body, array['id','from_day','rule'])
                and werdy_private.sync_valid(body->'id','id')
                and werdy_private.sync_valid(body->'from_day','day')
                and werdy_private.sync_valid(body->'rule','rule');
            when 'Mark' then ok := werdy_private.sync_object(body, array['id','day','entry'])
                and werdy_private.sync_valid(body->'id','id')
                and werdy_private.sync_valid(body->'day','day')
                and (body->'entry' = 'null'::jsonb or werdy_private.sync_valid(body->'entry','entry'));
            when 'Note' then ok := werdy_private.sync_object(body, array['day','note'])
                and werdy_private.sync_valid(body->'day','day')
                and (body->'note' = 'null'::jsonb or werdy_private.sync_valid(body->'note','note'));
            when 'Setting' then ok := werdy_private.sync_valid(body,'setting');
            when 'ChosenSet' then ok := werdy_private.sync_object(body, array['key','chosen'])
                and werdy_private.sync_valid(body->'key','key')
                and pg_catalog.jsonb_typeof(body->'chosen') = 'boolean';
            else return false;
            end case;
        when 'setting' then
            case tag
            when 'Language' then ok := werdy_private.sync_valid(body,'language');
            when 'Theme' then ok := body in ('"system"'::jsonb, '"light"'::jsonb, '"dark"'::jsonb);
            when 'Digits' then ok := body in ('"western"'::jsonb, '"arabic_indic"'::jsonb);
            when 'Calendar' then ok := werdy_private.sync_valid(body,'calendar');
            else return false;
            end case;
        when 'name' then
            case tag
            when 'key' then ok := werdy_private.sync_valid(body,'key');
            when 'text' then ok := werdy_private.sync_valid(body,'name_text');
            else return false;
            end case;
        when 'schedule' then
            case tag
            when 'weekdays' then
                if pg_catalog.jsonb_typeof(body) <> 'array' then return false; end if;
                if pg_catalog.jsonb_array_length(body) > 7 then return false; end if;
                ok := not exists (select 1 from pg_catalog.jsonb_array_elements(body) as weekday(v)
                    where weekday.v not in ('"monday"'::jsonb, '"tuesday"'::jsonb, '"wednesday"'::jsonb,
                        '"thursday"'::jsonb, '"friday"'::jsonb, '"saturday"'::jsonb, '"sunday"'::jsonb));
                if (select pg_catalog.count(distinct weekday.v) from pg_catalog.jsonb_array_elements(body) as weekday(v))
                    <> pg_catalog.jsonb_array_length(body) then return false; end if;
            when 'hijri' then
                if not werdy_private.sync_object(body, array['month','first_day','last_day']) then return false; end if;
                if not werdy_private.sync_valid(body->'first_day','u32')
                    or not werdy_private.sync_valid(body->'last_day','u32') then return false; end if;
                if body->'month' <> 'null'::jsonb then
                    if not werdy_private.sync_valid(body->'month','u32') then return false; end if;
                    if (body->>'month')::numeric not between 1 and 12 then return false; end if;
                end if;
                ok := (body->>'first_day')::numeric between 1 and (body->>'last_day')::numeric
                    and (body->>'last_day')::numeric <= 30;
            else return false;
            end case;
        when 'mark' then
            case tag
            when 'count' then ok := werdy_private.sync_valid(body,'u32');
            when 'hundredths' then ok := werdy_private.sync_valid(body,'hundredths');
            when 'partial' then
                if not werdy_private.sync_object(body,array['numerator','denominator']) then return false; end if;
                if not werdy_private.sync_valid(body->'numerator','u128')
                    or not werdy_private.sync_valid(body->'denominator','u128') then return false; end if;
                ok := (body->>'denominator')::numeric > 0
                    and (body->>'numerator')::numeric <= (body->>'denominator')::numeric;
            else return false;
            end case;
        end case;
    when 'deed' then
        if not werdy_private.sync_object(v,array['created_on','archived_from','past_archives','name','starter_key'])
            or not werdy_private.sync_valid(v->'created_on','day') then return false; end if;
        ok := (v->'name' = 'null'::jsonb or werdy_private.sync_valid(v->'name','name'))
            and (v->'starter_key' = 'null'::jsonb or werdy_private.sync_valid(v->'starter_key','key'));
        if pg_catalog.jsonb_typeof(v->'past_archives') <> 'array' then return false; end if;
        if pg_catalog.jsonb_array_length(v->'past_archives') > 4096 then return false; end if;
        previous_day := (v->>'created_on')::bigint;
        for child in select pg_catalog.jsonb_array_elements(v->'past_archives') loop
            if not werdy_private.sync_valid(child,'day_pair') then return false; end if;
            start_day := (child->>0)::bigint; end_day := (child->>1)::bigint;
            if start_day < previous_day or end_day <= start_day then return false; end if;
            previous_day := end_day;
        end loop;
        if v->'archived_from' <> 'null'::jsonb then
            if not werdy_private.sync_valid(v->'archived_from','day') then return false; end if;
            ok := ok and (v->>'archived_from')::bigint >= previous_day;
        end if;
    when 'day_pair' then
        if pg_catalog.jsonb_typeof(v) <> 'array' then return false; end if;
        ok := pg_catalog.jsonb_array_length(v) = 2
            and werdy_private.sync_valid(v->0,'day') and werdy_private.sync_valid(v->1,'day');
    when 'rule' then
        ok := werdy_private.sync_object(v,array['schedule','target','category','slot'])
            and werdy_private.sync_valid(v->'schedule','schedule')
            and (v->'target' = 'null'::jsonb or werdy_private.sync_valid(v->'target','target'))
            and werdy_private.sync_valid(v->'category','key') and werdy_private.sync_valid(v->'slot','key');
    when 'target' then
        -- Either a whole amount or hundredths, never both (#530).
        if pg_catalog.jsonb_typeof(v) = 'object' and v ? 'hundredths' then
            ok := werdy_private.sync_object(v,array['hundredths','unit'])
                and werdy_private.sync_valid(v->'hundredths','hundredths')
                and werdy_private.sync_valid(v->'unit','key');
        else
            if not werdy_private.sync_object(v,array['amount','unit'])
                or not werdy_private.sync_valid(v->'amount','u32') then return false; end if;
            ok := (v->>'amount')::numeric > 0 and werdy_private.sync_valid(v->'unit','key');
        end if;
    when 'entry' then
        ok := werdy_private.sync_object(v,array['mark','entered_on'])
            and werdy_private.sync_valid(v->'mark','mark') and werdy_private.sync_valid(v->'entered_on','day');
    when 'note' then
        ok := werdy_private.sync_object(v,array['text','credit','entered_on'])
            and werdy_private.sync_valid(v->'text','note_text')
            and v->'credit' in ('"none"'::jsonb, '"half"'::jsonb, '"full"'::jsonb)
            and werdy_private.sync_valid(v->'entered_on','day')
            and (v->>'text' <> '' or v->>'credit' <> 'none');
    when 'calendar' then
        if not werdy_private.sync_object(v,array['first_offset','later_offsets'])
            or not werdy_private.sync_valid(v->'first_offset','offset') then return false; end if;
        if pg_catalog.jsonb_typeof(v->'later_offsets') <> 'array' then return false; end if;
        if pg_catalog.jsonb_array_length(v->'later_offsets') > 4096 then return false; end if;
        previous_day := -2147483649;
        for child in select pg_catalog.jsonb_array_elements(v->'later_offsets') loop
            if pg_catalog.jsonb_typeof(child) <> 'array' then return false; end if;
            if pg_catalog.jsonb_array_length(child) <> 2
                or not werdy_private.sync_valid(child->0,'day')
                or not werdy_private.sync_valid(child->1,'offset') then return false; end if;
            start_day := (child->>0)::bigint;
            if start_day <= previous_day then return false; end if;
            previous_day := start_day;
        end loop;
        ok := true;
    else return false;
    end case;
    return coalesce(ok, false);
end
$$;

revoke all on function werdy_private.sync_valid(jsonb, text) from public, anon, authenticated;

commit;

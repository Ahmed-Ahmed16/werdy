# Weighted score planning, 2026-12-02

## What is settled

Decision 0055 and issue #221 describe weights for a deed on a werdy day. The owner chose whole weights from 1 to 5, with 1 for every existing or starter deed. A deed worth 2 with a mark of 3 out of 5 earns exactly 6/5 towards a possible 2. A late entry uses the weight on the day of the deed. Category scores use their own due deeds. The headline pools every due deed. Per deed rate and consistency keep their current meaning.

## Checks before changing the score

The category report test in `crates/werdy-core/tests/report.rs` follows one deed as it changes category. With no weights configured, prayer earns 1/3, study 1/2, and work 0/1. The headline earns 2/6 and shows 33 percent. Averaging the three category percentages would give 28 percent. The test checks all four displayed percentages.

The core scoring suite also covers no due deeds, finished days, exact partial marks and display rounding. In `crates/werdy-core/src/score.rs`, `Score.due` counts due entries. Reports show that count to readers. A weighted denominator needs its own total. In `crates/werdy-core/src/report.rs`, the headline and series call `score`, categories accumulate independently, and per deed rates also call `score`. These call sites need separate coverage when weights land.

## Questions for the owner

1. For #224, a weight 4 deed is half done and a full excuse covers it. Should it earn 4 of 4? Decision 0055 proposes applying the excuse to the fraction before multiplying by the weight.
2. For #224, should missing half of a weight 4 deed rank ahead of missing all of a weight 1 deed? The proposed order is lost weight, then earlier time slot for ties. Today equal losses use deed ID.
3. For #224, if the exact final percentage is 62.5, should it display as 63? The proposal keeps fractions exact across the whole period and rounds half up once, matching the current unweighted score.
4. For #228, which starter deeds, if any, should start with catch up off? The agreed general default is on. The separate catch up action accepts yesterday only and stores the factor used. Its ticket asks for a visible sign even for a next day entry, earlier than the ordinary late mark threshold in decision 0021.
5. For #230, after a mentor sets the weight of a student's own deed, may the student change it later? The decision already gives a mentor priority for competing edits and calls for a visible change record. This question concerns a later edit.

## Ticket order

After the owner replans, start with the pure calculation in #224. Then add dated storage and sync in #225, the editor in #227, next day catch up in #228 and mentor edits in #230. The mentor permissions prerequisite, #232, is complete. Keep the starter sheet mapping in #106 separate until the owner chooses how its 10 point entries fit the 1 to 5 scale. This session added compatibility assertions only.

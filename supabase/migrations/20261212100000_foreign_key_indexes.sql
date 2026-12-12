-- Indexes for foreign key and filter columns (issue #451).
-- Deleting a user or a cohort checks every table that points at it. Without
-- an index that check reads the whole table. archived_by is not in the issue
-- list, but it is the one other foreign key with the same gap.
-- The push claim reads each recipient's newest Language setting. The partial
-- index holds only Language rows, so that lookup is one index entry instead of
-- a walk back through the recipient's whole stream.
-- Safe to rerun: every index is "if not exists".
begin;

create index if not exists werdy_cohort_students_set_by
    on public.werdy_cohort_students(set_by);
create index if not exists cohort_locks_cohort_id on werdy_private.cohort_locks(cohort_id);
create index if not exists cohort_locks_added_by on werdy_private.cohort_locks(added_by);
create index if not exists cohort_ops_added_by on werdy_private.cohort_ops(added_by);
create index if not exists archived_cohort_notes_archived_by
    on werdy_private.archived_cohort_notes(archived_by);
create index if not exists watch_requests_cohort_id on werdy_private.watch_requests(cohort_id);
create index if not exists flag_warning_notices_cohort on werdy_private.flag_warning_notices(cohort);
create index if not exists flag_warning_notices_recipient
    on werdy_private.flag_warning_notices(recipient);
create index if not exists flag_push_subscribers_owner on werdy_private.flag_push_subscribers(owner);
create index if not exists flag_push_outbox_subscription
    on werdy_private.flag_push_outbox(subscription);
create index if not exists flag_poll_shown_notice on werdy_private.flag_poll_shown(notice);

create index if not exists werdy_sync_language_history
    on public.werdy_sync_changes(owner, sequence desc)
    where pending #> '{change,Setting}' ? 'Language';

commit;

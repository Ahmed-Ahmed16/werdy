# 2026-12-22: late and missing web push reminders

## Asked
The owner said reminders have been inconsistent, late and sometimes missing lately. Find the cause and prepare a fix.

## Found
Server side, read on the live project on 2026-12-22:

* Both cron jobs (`werdy-push-each-minute`, `werdy-flag-scan`) ran every minute for the last 7 days, 10,080 runs each, all succeeded. Every `push-send` call in the last 24 hours returned 200, except one run on 2026-12-21 at 13:29 UTC that ended with "Signal timed out" together with flag-scan.
* The owner's browser subscription holds a full 7 day batch (35 rows through 2026-12-28), uploaded today. The planned times match each prayer plus its delay.
* So the server sends on time. Reminders go to the push service within about a second of their minute.
* One delivery was refused with 400 on 2026-12-22 at 10:23 UTC, the minute of a Dhuhr reminder. The log held only the status, so the reason is unknown.
* `werdy_push_claim_due` deleted each row at claim, before delivery. A 429 or 5xx reply, a network error, a timeout or a run that stopped early lost that reminder for good. The "retry" reply class existed but nothing retried.
* Logs older than one day are not kept on this plan, so earlier failures cannot be counted.

Device side, not visible from the server: once the push service accepts a message, Chrome on Android shows it only when the phone and Chrome can receive it. Battery limits on Chrome, an OEM "sleeping apps" list, or no network for longer than the 15 minute TTL delay or drop the message.

## Changed
* `20261222000000_push_reminder_lease.sql`: `werdy_push_lease_due`, `werdy_push_ack`, `werdy_push_release`. Rows are leased for two minutes, acked after delivery or a final refusal, released after a reply worth retrying, at most five attempts. The old claim stays for the sender that runs until the new one deploys.
* `push-send`: uses the lease, acks or releases each prayer reminder, and logs each refusal with status, host and the start of the reply.
* Tests: `supabase/tests/push_lease_checks.sql`, two new tests in `core.test.ts`.

## Pending
* Owner checks on his phone, listed in the pull request.
* After a few days, read the `push-send` logs for "Push failed with" lines to see what the push services refuse.
* Option not taken: a longer TTL than 15 minutes, so an offline phone gets a late reminder instead of none.

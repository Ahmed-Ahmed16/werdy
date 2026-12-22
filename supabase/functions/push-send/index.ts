import webpush from "npm:web-push@3.6.7";
import { buildHeaders, buildPayload, classifyReply, describeFailure, planSends, runLimited, settleReminder, shouldClaimMore } from "./core.ts";
import { callTimeout, errorMessage, requireCronAuth, rpc as callRpc, RUN_BUDGET_MS, type RpcTarget } from "../_shared/cron.ts";

const CLAIM_SIZE = 20;
const SEND_CONCURRENCY = 10;
/// An ack or release after a delivery gets this long, apart from the run budget.
const SETTLE_TIMEOUT_MS = 2_000;

type DueReminder = {
  subscription: string;
  title: string;
  body: string;
  topic: string;
  endpoint: string;
  p256dh: string;
  auth: string;
  /// Set on a prayer reminder: its id within the subscription.
  reminder?: string;
  /// Set on a flag warning.
  notice?: string;
  lease?: string;
};

function requiredEnv(name: string): string {
  const value = Deno.env.get(name);
  if (!value) throw new Error(`Missing ${name}`);
  return value;
}

Deno.serve(async (request) => {
  const denied = await requireCronAuth(request, Deno.env.get("PUSH_CRON_SECRET"), "Push sender failed");
  if (denied) return denied;

  try {
    const startedMs = Date.now();
    const deadline = startedMs + RUN_BUDGET_MS;
    const target: RpcTarget = { url: requiredEnv("SUPABASE_URL"), key: requiredEnv("SUPABASE_SERVICE_ROLE_KEY") };
    // Every call stops at the run deadline, so the next cron run never overlaps this one.
    const rpc = async <T>(name: string, body: object): Promise<T> => {
      const response = await callRpc(target, name, body, callTimeout(deadline, Date.now()));
      if (response.status === 204) return undefined as T;
      return await response.json() as T;
    };
    const vapidDetails = {
      subject: requiredEnv("VAPID_SUBJECT"),
      publicKey: requiredEnv("VAPID_PUBLIC_KEY"),
      privateKey: requiredEnv("VAPID_PRIVATE_KEY"),
    };
    let claimed = 0;
    let sent = 0;
    let dropped = 0;
    let claimMore = true;
    while (claimMore) {
      const prayers = await rpc<DueReminder[]>("werdy_push_lease_due", { max_rows: CLAIM_SIZE });
      if (!Array.isArray(prayers)) throw new Error("Claim returned no array");
      const warnings = await rpc<DueReminder[]>("werdy_flag_push_claim", { max_rows: CLAIM_SIZE })
        .then((rows) => {
          if (!Array.isArray(rows)) throw new Error("Warning claim returned no array");
          return rows;
        })
        .catch((error) => {
          console.error("Warning push claim failed", errorMessage(error));
          return [];
        });
      const due = [...prayers, ...warnings];
      claimed += due.length;

      const planned = planSends(due);
      const dropOutcomes = await runLimited(planned.drop, SEND_CONCURRENCY, async (row) => {
        await rpc<unknown>("werdy_push_drop_subscription", { id: row.subscription });
        return "dropped";
      });
      // A prayer reminder is leased, not deleted, by the claim. Ack it when it
      // is done and release it when it is worth another try. A lease that is
      // neither ends on its own two minutes later, so the reminder comes back.
      // These calls get their own short timeout, not what is left of the run,
      // so a delivery near the deadline is still settled. An ack is tried
      // twice, since a lost ack sends the reminder again.
      const settlePrayer = async (row: DueReminder, settle: "ack" | "release") => {
        if (row.notice || !row.reminder || !row.lease) return;
        const name = settle === "ack" ? "werdy_push_ack" : "werdy_push_release";
        const body = { subscription_id: row.subscription, reminder_id: row.reminder, lease_id: row.lease };
        const tries = settle === "ack" ? 2 : 1;
        for (let attempt = 1; ; attempt++) {
          try {
            await callRpc(target, name, body, SETTLE_TIMEOUT_MS);
            return;
          } catch (error) {
            if (attempt >= tries) throw error;
          }
        }
      };
      const sendOutcomes = await runLimited(planned.send, SEND_CONCURRENCY, async (row) => {
        let details: ReturnType<typeof webpush.generateRequestDetails>;
        try {
          details = webpush.generateRequestDetails(
            { endpoint: row.endpoint, keys: { p256dh: row.p256dh, auth: row.auth } },
            buildPayload(row.title, row.body, row.topic),
            { vapidDetails, TTL: 900, contentEncoding: "aes128gcm", urgency: "high", topic: row.topic },
          );
        } catch (error) {
          // Bad keys or payload never get better: do not retry.
          await settlePrayer(row, "ack").catch(() => {});
          throw error;
        }
        const headers = new Headers(details.headers);
        for (const [name, value] of Object.entries(buildHeaders(row.topic))) headers.set(name, value);
        let response: Response;
        try {
          response = await fetch(details.endpoint, {
            method: "POST",
            headers,
            body: details.body,
            redirect: "error",
            signal: AbortSignal.timeout(callTimeout(deadline, Date.now())),
          });
        } catch (error) {
          // A network error or the run deadline: try again next run.
          await settlePrayer(row, "release").catch(() => {});
          throw error;
        }
        const action = classifyReply(response.status);
        const settle = settleReminder(action);
        if (settle === "drop_subscription") {
          await rpc<unknown>("werdy_push_drop_subscription", { id: row.subscription });
          return "dropped";
        }
        if (action !== "sent") {
          const reply = await response.text().catch(() => "");
          console.error(describeFailure(response.status, row.endpoint, reply));
        } else {
          await response.body?.cancel().catch(() => {});
        }
        if (row.notice && row.lease && action !== "retry") {
          await rpc("werdy_flag_push_ack", {
            notice_id: row.notice, subscription_id: row.subscription, lease_id: row.lease,
          });
        }
        await settlePrayer(row, settle);
        return action === "sent" ? "sent" : "failed";
      });
      for (const outcome of [...dropOutcomes, ...sendOutcomes]) {
        if (outcome.status === "rejected") {
          console.error("Push failed", errorMessage(outcome.reason));
        } else if (outcome.value === "sent") {
          sent++;
        } else if (outcome.value === "dropped") {
          dropped++;
        }
      }
      claimMore = shouldClaimMore(startedMs, Date.now(), due.length);
    }

    return Response.json({ claimed, sent, dropped });
  } catch (error) {
    console.error("Push sender failed", errorMessage(error));
    return new Response("Push sender failed", { status: 500 });
  }
});

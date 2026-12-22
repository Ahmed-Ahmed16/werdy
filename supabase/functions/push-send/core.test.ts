import assert from "node:assert/strict";
import test from "node:test";
import { buildHeaders, buildPayload, classifyReply, CLAIM_WINDOW_MS, describeFailure, isAllowedPushEndpoint, planSends, runLimited, settleReminder, shouldClaimMore } from "./core.ts";
import { CALL_TIMEOUT_MS, RUN_BUDGET_MS } from "../_shared/cron.ts";

test("allows only push service endpoints with safe URL parts", () => {
  for (const endpoint of [
    "https://fcm.googleapis.com/send",
    "HTTPS://FCM.GOOGLEAPIS.COM:443/send",
    "https://updates.push.services.mozilla.com/send",
    "https://web.push.apple.com/send",
    "https://a.b.push.apple.com/send",
    "https://a.notify.windows.com/send",
    "https://a.b.notify.windows.com/send",
  ]) {
    assert.equal(isAllowedPushEndpoint(endpoint), true, endpoint);
  }
  for (const endpoint of [
    "not a URL",
    "http://fcm.googleapis.com/send",
    "https://user@fcm.googleapis.com/send",
    "https://@fcm.googleapis.com/send",
    "https://user:pass@fcm.googleapis.com/send",
    "https://fcm.googleapis.com:8443/send",
    "https://evil.test/send",
    "https://push.apple.com.evil.test/send",
    "https://evilnotify.windows.com/send",
    "https://push.apple.com/send",
    "https://notify.windows.com/send",
  ]) {
    assert.equal(isAllowedPushEndpoint(endpoint), false, endpoint);
  }
});

test("disallowed rows never reach the send function", async () => {
  const rows = [
    { subscription: "safe", endpoint: "https://fcm.googleapis.com/send" },
    { subscription: "unsafe", endpoint: "https://evil.test/send" },
  ];
  const planned = planSends(rows);
  const reached: string[] = [];
  await runLimited(planned.send, 2, async (row) => { reached.push(row.subscription); });
  assert.deepEqual(reached, ["safe"]);
  assert.deepEqual(planned.drop.map((row) => row.subscription), ["unsafe"]);
});

test("builds a Declarative Web Push payload with the topic", () => {
  const payload = JSON.parse(buildPayload("Dhuhr deeds", "Open today's sheet", "abc_123"));
  assert.deepEqual(payload, {
    web_push: 8030,
    notification: {
      title: "Dhuhr deeds",
      body: "Open today's sheet",
      navigate: "https://ahmed-ahmed16.github.io/werdy/",
      tag: "abc_123",
    },
  });
});

test("builds delivery headers with the topic unchanged", () => {
  assert.deepEqual(buildHeaders("AbC_09-xy"), {
    TTL: "900",
    Urgency: "high",
    Topic: "AbC_09-xy",
  });
});

test("classifies push service replies", () => {
  for (const status of [200, 201, 202, 204]) {
    assert.equal(classifyReply(status), "sent");
  }
  for (const status of [404, 410]) {
    assert.equal(classifyReply(status), "drop_subscription");
  }
  for (const status of [301, 400, 401, 403, 413]) {
    assert.equal(classifyReply(status), "log_and_drop_row");
  }
  for (const status of [408, 425, 429, 500, 503]) {
    assert.equal(classifyReply(status), "retry");
  }
});

test("processes every row with at most the allowed sends in flight after a failure", async () => {
  let active = 0;
  let peak = 0;
  const processed: number[] = [];
  const outcomes = await runLimited([0, 1, 2, 3, 4, 5, 6], 3, async (item) => {
    active++;
    peak = Math.max(peak, active);
    await new Promise<void>((resolve) => setImmediate(resolve));
    processed.push(item);
    active--;
    if (item === 1) throw new Error("push failed");
    return item * 2;
  });

  assert.equal(peak, 3);
  assert.deepEqual(processed.sort((a, b) => a - b), [0, 1, 2, 3, 4, 5, 6]);
  assert.deepEqual(outcomes.map((outcome) => outcome.status), [
    "fulfilled", "rejected", "fulfilled", "fulfilled", "fulfilled", "fulfilled", "fulfilled",
  ]);
  assert.equal(outcomes[1].status === "rejected" && outcomes[1].reason.message, "push failed");
});

test("claims again only after a nonempty batch within the time budget", () => {
  assert.equal(shouldClaimMore(1_000, 1_000, 20), true);
  assert.equal(shouldClaimMore(1_000, 25_999, 1), true);
  assert.equal(shouldClaimMore(1_000, 26_000, 1), false);
  assert.equal(shouldClaimMore(1_000, 2_000, 0), false);
});

test("stops claiming early enough for a full batch to end inside the run budget", () => {
  // A batch starts with two claims. The cron request waits 55 seconds and
  // the next one comes after 60, so a run must end before then.
  assert.ok(CLAIM_WINDOW_MS + 2 * CALL_TIMEOUT_MS <= RUN_BUDGET_MS);
  assert.ok(RUN_BUDGET_MS < 55_000);
});

test("a reminder is done after delivery or a final refusal, and retried after a busy reply", () => {
  assert.equal(settleReminder(classifyReply(201)), "ack");
  assert.equal(settleReminder(classifyReply(400)), "ack");
  assert.equal(settleReminder(classifyReply(403)), "ack");
  for (const status of [408, 425, 429, 500, 502, 503]) {
    assert.equal(settleReminder(classifyReply(status)), "release", String(status));
  }
  assert.equal(settleReminder(classifyReply(404)), "drop_subscription");
  assert.equal(settleReminder(classifyReply(410)), "drop_subscription");
});

test("a failure log names the status, host and reply, never the device token", () => {
  const line = describeFailure(400, "https://fcm.googleapis.com/fcm/send/SECRET_TOKEN", "  invalid\n  topic header ");
  assert.equal(line, "Push failed with 400 from fcm.googleapis.com: invalid topic header");
  assert.equal(line.includes("SECRET_TOKEN"), false);
  assert.equal(describeFailure(429, "not a url", ""), "Push failed with 429 from unknown host");
  assert.equal(describeFailure(500, "https://web.push.apple.com/x", "x".repeat(500)).length,
    "Push failed with 500 from web.push.apple.com: ".length + 200);
});

import assert from "node:assert/strict";
import test from "node:test";
import { CALL_TIMEOUT_MS, callTimeout, errorMessage, requireCronAuth, rpc, RUN_BUDGET_MS, sameText } from "./cron.ts";

const SECRET = "cron-secret-value";

function cronRequest(authorization: string | null, method = "POST"): Request {
  const headers = new Headers();
  if (authorization !== null) headers.set("Authorization", authorization);
  return new Request("https://example.test/functions/v1/flag-scan", { method, headers });
}

test("lets a POST with the right bearer token through", async () => {
  assert.equal(await requireCronAuth(cronRequest(`Bearer ${SECRET}`), SECRET, "Unavailable"), null);
});

test("refuses other methods, a missing secret and any other token", async () => {
  const notPost = await requireCronAuth(cronRequest(`Bearer ${SECRET}`, "GET"), SECRET, "Unavailable");
  assert.equal(notPost?.status, 405);
  const noSecret = await requireCronAuth(cronRequest(`Bearer ${SECRET}`), undefined, "Flag scanner unavailable");
  assert.equal(noSecret?.status, 500);
  assert.equal(await noSecret?.text(), "Flag scanner unavailable");
  const emptySecret = await requireCronAuth(cronRequest("Bearer "), "", "Push sender failed");
  assert.equal(emptySecret?.status, 500);
  for (const authorization of [
    null, "", SECRET, `Bearer  ${SECRET}`, `bearer ${SECRET}`, `Bearer ${SECRET}x`,
    `Bearer ${SECRET.slice(0, -1)}`, "Bearer ", `Basic ${SECRET}`,
  ]) {
    const refused = await requireCronAuth(cronRequest(authorization), SECRET, "Unavailable");
    assert.equal(refused?.status, 401, String(authorization));
  }
});

test("compares text exactly", async () => {
  assert.equal(await sameText("abc", "abc"), true);
  assert.equal(await sameText("", ""), true);
  assert.equal(await sameText("abc", "abd"), false);
  assert.equal(await sameText("abc", "abcd"), false);
  assert.equal(await sameText("ä", "a"), false);
});

test("caps every call by the run deadline", () => {
  assert.equal(callTimeout(100_000, 0), CALL_TIMEOUT_MS);
  assert.equal(callTimeout(100_000, 95_000), 5_000);
  assert.equal(callTimeout(100_000, 100_000), 0);
  assert.equal(callTimeout(100_000, 120_000), 0);
  assert.ok(RUN_BUDGET_MS < 55_000, "a run must end before the cron request gives up");
});

test("calls a database function with the service key and a timeout", async () => {
  let seen: { url: string; init: RequestInit } | undefined;
  const fetcher = (async (url: string, init: RequestInit) => {
    seen = { url, init };
    return new Response("[1]", { status: 200 });
  }) as typeof fetch;
  const response = await rpc({ url: "https://db.test", key: "service" }, "werdy_flag_scan_claim", { max_rows: 8 }, 5_000, fetcher);
  assert.deepEqual(await response.json(), [1]);
  assert.equal(seen?.url, "https://db.test/rest/v1/rpc/werdy_flag_scan_claim");
  assert.equal(seen?.init.method, "POST");
  assert.deepEqual(seen?.init.headers, {
    apikey: "service", Authorization: "Bearer service", "Content-Type": "application/json",
  });
  assert.equal(seen?.init.body, JSON.stringify({ max_rows: 8 }));
  assert.ok(seen?.init.signal instanceof AbortSignal);
});

test("throws on an error reply and when the call takes too long", async () => {
  const failing = (async () => new Response("no", { status: 503 })) as typeof fetch;
  await assert.rejects(rpc({ url: "https://db.test", key: "k" }, "werdy_push_claim_due", {}, 1_000, failing),
    /werdy_push_claim_due failed with 503/);
  // Node does not wait for the abort timer on its own, so a plain timer keeps the test alive.
  const hanging = ((_url: string, init: RequestInit) => new Promise<Response>((_resolve, reject) => {
    const alive = setTimeout(() => reject(new Error("never aborted")), 5_000);
    init.signal?.addEventListener("abort", () => {
      clearTimeout(alive);
      reject(init.signal?.reason);
    });
  })) as typeof fetch;
  await assert.rejects(rpc({ url: "https://db.test", key: "k" }, "werdy_push_claim_due", {}, 20, hanging),
    (error: unknown) => error instanceof Error && error.name === "TimeoutError");
});

test("logs only an error's message", () => {
  assert.equal(errorMessage(new Error("claim failed with 500")), "claim failed with 500");
  assert.equal(errorMessage({ secret: "x" }), "unknown error");
});

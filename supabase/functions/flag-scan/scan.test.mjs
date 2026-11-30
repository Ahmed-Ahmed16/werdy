import assert from "node:assert/strict";
import { test } from "node:test";

import init, { FlagScan } from "./generated/worker.js";
import { wasmBase64 } from "./generated/embedded.js";
import { scanBatch } from "./work.mjs";

await init({ module_or_path: Uint8Array.from(atob(wasmBase64), (char) => char.charCodeAt(0)) });

async function scanPhoneWithClosedApp(note) {
  const deed = { install: "phone", sequence: 1 };
  const changes = [
    { Deed: { id: deed, row: {
      created_on: 0, archived_from: null, past_archives: [], name: null, starter_key: null,
    } } },
    { Rule: { id: deed, from_day: 0, rule: {
      schedule: "every_day", target: null, category: "other", slot: "any_time",
    } } },
  ];
  if (note) changes.push({ DeedNote: {
    id: "00000000000000010000000000000001",
    note: { day: 1, text: "Away", credit: "none", deeds: [deed], entered_on: 1 },
  } });
  const candidate = {
    owner: "student",
    cohort: "cohort",
    lease: "lease",
    head: String(changes.length),
    plan_hash: "version",
    input: {
      now_ms: 172800000,
      under_logged_percent: 50,
      flag_run_days: 2,
      plan: { first_day: 0, boundaries: [{ day: 0, start_ms: 0, end_ms: 86400000 }] },
    },
  };
  const page = (change, sequence) => ({
    changes: [{
      pending: { install: "phone", operation: sequence, change },
      stamp: { received_at: sequence, sequence },
    }],
    cursor: sequence,
  });
  const published = [];
  const outcome = await scanBatch(async (rpc, body) => {
    switch (rpc) {
      case "werdy_flag_scan_claim": return JSON.stringify([candidate]);
      case "werdy_flag_scan_page": {
        const offset = Number(body.after_cursor);
        return JSON.stringify(page(changes[offset], offset + 1));
      }
      case "werdy_flag_scan_finish":
        published.push(body);
        return "true";
      default: throw new Error(`Unexpected RPC ${rpc}`);
    }
  }, () => new FlagScan());
  assert.deepEqual(outcome, { completed: 1, stale: 0, failed: 0 });
  return published;
}

test("cron publishes a flagged run from the expired phone plan", async () => {
  assert.deepEqual(await scanPhoneWithClosedApp(false), [{
    student: "student", cohort: "cohort", scan_lease: "lease", scan_head: "2", plan_hash: "version",
    finished_day: 1, run_start: 0,
  }]);
});

test("a synced note with a wide ID and no credit breaks an otherwise flagged run", async () => {
  assert.deepEqual(await scanPhoneWithClosedApp(true), [{
    student: "student", cohort: "cohort", scan_lease: "lease", scan_head: "3", plan_hash: "version",
    finished_day: 1, run_start: null,
  }]);
});

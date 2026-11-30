import assert from "node:assert/strict";
import { test } from "node:test";

import init, { FlagScan } from "./generated/worker.js";
import { wasmBase64 } from "./generated/embedded.js";
import { CPU_BUDGET_MS, PAGES_PER_STUDENT, PAGES_PER_TICK, scanBatch } from "./work.mjs";

await init({ module_or_path: Uint8Array.from(atob(wasmBase64), (char) => char.charCodeAt(0)) });

const DAY = 86400000;
const scanners = { resume: (saved, input) => FlagScan.resume(saved, input) };
const deed = (sequence) => ({ install: "phone", sequence });

function dailyDeed(sequence, createdOn = 0) {
  return [
    { Deed: { id: deed(sequence), row: {
      created_on: createdOn, archived_from: null, past_archives: [], name: null, starter_key: null,
    } } },
    { Rule: { id: deed(sequence), from_day: createdOn, rule: {
      schedule: "every_day", target: null, category: "other", slot: "any_time",
    } } },
  ];
}

/// One student on a fake server that keeps the stored checkpoint like the SQL functions.
class FakeStudent {
  constructor(changes, { finishedDay = 1, flagRunDays = 2 } = {}) {
    this.changes = changes.map((change) => ({ change, received_at: 1 }));
    this.finishedDay = finishedDay;
    this.flagRunDays = flagRunDays;
    this.stored = { checkpoint: null, cursor: null, base_day: null, replay: null, boundaries: null };
    this.finished = [];
    this.pageReads = 0;
    this.failPage = null;
    this.lease = 0;
  }

  get head() { return this.changes.length; }

  input() {
    return {
      now_ms: (this.finishedDay + 1) * DAY,
      under_logged_percent: 50,
      flag_run_days: this.flagRunDays,
      plan: { first_day: 0, boundaries: [{ day: 0, start_ms: 0, end_ms: DAY }] },
    };
  }

  /// Like `flag_scan_keep`: a null checkpoint keeps the stored one at the same cursor.
  keep(body, cursor) {
    if (body.scan_checkpoint === null && this.stored.cursor !== Number(cursor)) return;
    this.stored = {
      checkpoint: body.scan_checkpoint ?? this.stored.checkpoint, cursor: Number(cursor),
      base_day: body.scan_progress.base_day, replay: body.scan_progress.replay,
      boundaries: body.scan_progress.boundaries ?? null,
    };
  }

  rpc = async (name, body) => {
    switch (name) {
      case "werdy_flag_scan_claim":
        this.lease++;
        this.claimedHead = this.head;
        return JSON.stringify([{
          owner: "student", cohort: "cohort", lease: `lease ${this.lease}`, head: String(this.head),
          plan_hash: "version", input: this.input(),
        }]);
      case "werdy_flag_scan_resume": {
        if (body.scan_lease !== `lease ${this.lease}`) return "null";
        const usable = this.stored.cursor !== null && this.stored.cursor <= this.head;
        const { checkpoint, base_day, replay, boundaries } = this.stored;
        return JSON.stringify(usable
          ? { checkpoint, base_day, replay, ...(boundaries === null ? {} : { boundaries }) }
          : { checkpoint: null, base_day: null, replay: null });
      }
      case "werdy_flag_scan_page": {
        this.pageReads++;
        if (this.failPage !== null && this.pageReads === this.failPage) throw new Error("network");
        const after = Number(body.after_cursor);
        const last = Math.min(after + 500, Number(body.scan_head));
        const changes = [];
        for (let sequence = after + 1; sequence <= last; sequence++) {
          const row = this.changes[sequence - 1];
          changes.push({
            pending: { install: "phone", operation: sequence, change: row.change },
            stamp: { received_at: row.received_at, sequence },
          });
        }
        return JSON.stringify({ changes, cursor: last });
      }
      case "werdy_flag_scan_save":
        if (body.scan_lease !== `lease ${this.lease}` || Number(body.scan_cursor) > this.head) return "false";
        this.keep(body, body.scan_cursor);
        return "true";
      case "werdy_flag_scan_finish": {
        if (body.scan_lease !== `lease ${this.lease}`) return "false";
        if (Number(body.scan_head) !== this.head) {
          this.keep(body, body.scan_head);
          return "false";
        }
        this.finished.push(body);
        const latest = body.scan_steps.at(-1).finished_day ?? body.scan_progress.base_day;
        this.keep({ ...body, scan_progress: { ...body.scan_progress, base_day: latest, replay: null } }, body.scan_head);
        return "true";
      }
      default: throw new Error(`Unexpected RPC ${name}`);
    }
  };
}

async function scanPhoneWithClosedApp(noteDay, finishedDay = 1, flagRunDays = 2) {
  const changes = dailyDeed(1);
  if (noteDay !== undefined) changes.push({ DeedNote: {
    id: "00000000000000010000000000000001",
    note: { day: noteDay, text: "Away", credit: "none", deeds: [deed(1)], entered_on: finishedDay },
  } });
  const student = new FakeStudent(changes, { finishedDay, flagRunDays });
  const outcome = await scanBatch(student.rpc, scanners);
  assert.deepEqual(outcome, { completed: 1, paused: 0, stale: 0, failed: 0, pages: 1 });
  return student.finished;
}

test("cron publishes a flagged run from the expired phone plan", async () => {
  const [published] = await scanPhoneWithClosedApp();
  assert.equal(typeof published.scan_checkpoint, "string");
  assert.deepEqual({ ...published, scan_checkpoint: "saved" }, {
    student: "student", cohort: "cohort", scan_lease: "lease 1", scan_head: "2", plan_hash: "version",
    scan_steps: [{ finished_day: 1, run_start: 0, qualified_day: 1 }],
    scan_checkpoint: "saved", scan_progress: { base_day: null, replay: null, boundaries: [{ day: 0, start_ms: 0, end_ms: DAY }] },
  });
});

test("a synced note with a wide ID and no credit breaks an otherwise flagged run", async () => {
  const [published] = await scanPhoneWithClosedApp(1);
  assert.deepEqual(published.scan_steps, [{ finished_day: 1, run_start: null, qualified_day: null }]);
});

test("a late note moves the qualifying day of the remaining run", async () => {
  const [cleared] = await scanPhoneWithClosedApp(0);
  assert.equal(cleared.scan_steps.at(-1).run_start, null);
  const [next] = await scanPhoneWithClosedApp(0, 2);
  assert.deepEqual(next.scan_steps.at(-1), { finished_day: 2, run_start: 1, qualified_day: 2 });
  const [trimmed] = await scanPhoneWithClosedApp(0, 3);
  assert.deepEqual(trimmed.scan_steps.at(-1), { finished_day: 3, run_start: 1, qualified_day: 2 });
});

test("a run reaching the scan limit reports a possible earlier start", async () => {
  const [long] = await scanPhoneWithClosedApp(undefined, 370);
  assert.equal(long.scan_steps.at(-1).run_start, 5);
  assert.equal(long.scan_steps.at(-1).qualified_day, null);
});

test("a noted day separates two runs at the 366 day threshold", async () => {
  const [first] = await scanPhoneWithClosedApp(undefined, 365, 366);
  assert.deepEqual(first.scan_steps.at(-1), { finished_day: 365, run_start: 0, qualified_day: 365 });
  const [clear] = await scanPhoneWithClosedApp(366, 731, 366);
  assert.equal(clear.scan_steps.at(-1).run_start, null);
  const [next] = await scanPhoneWithClosedApp(366, 732, 366);
  assert.deepEqual(next.scan_steps.at(-1), { finished_day: 732, run_start: 367, qualified_day: 732 });
});

/// Two years of marks on twenty daily deeds, with every tenth mark entered twice.
function longHistory() {
  const changes = [];
  for (let id = 1; id <= 20; id++) changes.push(...dailyDeed(id));
  for (let day = 0; day < 730; day++) {
    for (let id = 1; id <= 20; id++) {
      const entry = { mark: "done", entered_on: day };
      changes.push({ Mark: { id: deed(id), day, entry } });
      if ((day + id) % 10 === 0) changes.push({ Mark: { id: deed(id), day, entry: { mark: "missed", entered_on: day } } });
    }
  }
  return changes;
}

test("a long first scan finishes over bounded ticks with the result of one full replay", async (t) => {
  const student = new FakeStudent(longHistory(), { finishedDay: 731 });
  const ticks = [];
  for (let tick = 0; tick < 20 && student.finished.length === 0; tick++) {
    const reads = student.pageReads;
    const started = performance.now();
    const outcome = await scanBatch(student.rpc, scanners);
    ticks.push({ ms: Math.round(performance.now() - started), pages: student.pageReads - reads, outcome });
  }
  t.diagnostic(`changes ${student.head}, ticks ${JSON.stringify(ticks.map(({ ms, pages }) => ({ ms, pages })))}`);
  assert.equal(student.finished.length, 1);
  assert.ok(ticks.length > 1, "the first scan should need more than one tick");
  for (const { pages, outcome } of ticks) {
    assert.ok(pages <= Math.min(PAGES_PER_STUDENT, PAGES_PER_TICK));
    assert.equal(outcome.failed, 0);
  }
  assert.equal(student.pageReads, Math.ceil(student.head / 500));

  const full = new FlagScan();
  const fresh = new FakeStudent(student.changes.map((row) => row.change), { finishedDay: 731 });
  for (let cursor = 0; cursor < fresh.head; cursor += 500) {
    full.apply_page(await fresh.rpc("werdy_flag_scan_page", { after_cursor: cursor, scan_head: fresh.head }));
  }
  assert.deepEqual(student.finished[0].scan_steps, JSON.parse(full.finish(JSON.stringify(fresh.input()))));
  assert.equal(student.finished[0].scan_checkpoint, full.checkpoint());
  full.free();

  // An unchanged stream reads no pages on the next scan.
  const reads = student.pageReads;
  const started = performance.now();
  assert.deepEqual(await scanBatch(student.rpc, scanners), { completed: 1, paused: 0, stale: 0, failed: 0, pages: 0 });
  t.diagnostic(`unchanged rescan ${Math.round(performance.now() - started)} ms`);
  assert.equal(student.pageReads, reads);
  assert.equal(student.finished.length, 2);
  // Nor does it send back the checkpoint it did not change.
  assert.equal(student.finished[1].scan_checkpoint, null);
  assert.equal(student.stored.checkpoint, student.finished[0].scan_checkpoint);
});

test("a failed page keeps the pages read before it, and the retry warns once", async () => {
  const student = new FakeStudent(longHistory().slice(0, 3000), { finishedDay: 140 });
  student.failPage = 4;
  assert.deepEqual(await scanBatch(student.rpc, scanners), { completed: 0, paused: 0, stale: 0, failed: 1, pages: 3 });
  assert.equal(student.stored.cursor, 1500);
  assert.deepEqual(await scanBatch(student.rpc, scanners), { completed: 1, paused: 0, stale: 0, failed: 0, pages: 3 });
  assert.equal(student.finished.length, 1);
  assert.equal(student.pageReads, 7);
});

test("a stream that grew during the scan keeps the checkpoint and rejects the result", async () => {
  const student = new FakeStudent(dailyDeed(1));
  const growing = student.rpc;
  student.rpc = async (name, body) => {
    if (name === "werdy_flag_scan_finish") student.changes.push({ change: { Setting: { Language: "ar" } }, received_at: 2 });
    return growing(name, body);
  };
  assert.deepEqual(await scanBatch(student.rpc, scanners), { completed: 0, paused: 0, stale: 1, failed: 0, pages: 1 });
  assert.equal(student.finished.length, 0);
  assert.equal(student.stored.cursor, 2);
  student.rpc = growing;
  assert.deepEqual(await scanBatch(student.rpc, scanners), { completed: 1, paused: 0, stale: 0, failed: 0, pages: 1 });
});

test("a lost lease reads nothing", async () => {
  const student = new FakeStudent(dailyDeed(1));
  const leased = student.rpc;
  student.rpc = async (name, body) => {
    const reply = await leased(name, body);
    if (name === "werdy_flag_scan_claim") student.lease++;
    return reply;
  };
  assert.deepEqual(await scanBatch(student.rpc, scanners), { completed: 0, paused: 0, stale: 1, failed: 0, pages: 0 });
});

test("a tick pauses once the scanner has used its CPU budget", async () => {
  const student = new FakeStudent(longHistory(), { finishedDay: 731 });
  // Every scanner call appears to take a third of the budget.
  let now = 0;
  const clock = () => (now += CPU_BUDGET_MS / 3);
  const outcome = await scanBatch(student.rpc, scanners, clock);
  assert.deepEqual(outcome, { completed: 0, paused: 1, stale: 0, failed: 0, pages: 2 });
  assert.equal(student.stored.cursor, 1000);
});

test("a checkpoint whose restore takes the whole budget still reads a page each tick", async () => {
  const student = new FakeStudent(longHistory(), { finishedDay: 731 });
  await scanBatch(student.rpc, scanners);
  const paused = student.stored.cursor;
  assert.ok(paused > 0 && paused < student.head);
  // Restoring the checkpoint appears to take the whole CPU budget.
  let now = 0;
  const clock = () => now;
  const slowRestore = {
    resume: (saved, input) => {
      now += CPU_BUDGET_MS;
      return scanners.resume(saved, input);
    },
  };
  for (const tick of [1, 2]) {
    const before = student.stored.cursor;
    assert.deepEqual(await scanBatch(student.rpc, slowRestore, clock),
      { completed: 0, paused: 1, stale: 0, failed: 0, pages: 1 }, `tick ${tick}`);
    assert.equal(student.stored.cursor, before + 500);
  }
});

test("a student skipped for budget goes first on the next tick", async () => {
  const heavy = new FakeStudent(longHistory(), { finishedDay: 731, flagRunDays: 3 });
  const light = new FakeStudent(dailyDeed(1));
  // Like werdy_flag_scan_claim: oldest pick first, then owner.
  const students = { a: heavy, b: light };
  const picked = { a: 1, b: 1 };
  let tick = 1;
  let now = 0;
  const slowHeavy = {
    resume: (saved, input) => {
      if (JSON.parse(input).flag_run_days === 3) now += CPU_BUDGET_MS;
      return scanners.resume(saved, input);
    },
  };
  const rpc = async (name, body) => {
    if (name === "werdy_flag_scan_claim") {
      tick++;
      const order = Object.keys(students).sort((x, y) => picked[x] - picked[y] || x.localeCompare(y));
      const claims = [];
      for (const owner of order) {
        picked[owner] = tick;
        claims.push({ ...JSON.parse(await students[owner].rpc(name, body))[0], owner });
      }
      return JSON.stringify(claims);
    }
    const student = students[body.student];
    if (name === "werdy_flag_scan_release") {
      if (body.scan_lease !== `lease ${student.lease}`) return "false";
      picked[body.student] = 0;
      student.lease++;
      return "true";
    }
    return student.rpc(name, { ...body, student: "student" });
  };
  assert.deepEqual(await scanBatch(rpc, slowHeavy, () => now),
    { completed: 0, paused: 2, stale: 0, failed: 0, pages: 1 });
  assert.equal(light.finished.length, 0);
  assert.deepEqual(await scanBatch(rpc, slowHeavy, () => now),
    { completed: 1, paused: 1, stale: 0, failed: 0, pages: 2 });
  assert.equal(light.finished.length, 1);
  assert.equal(heavy.stored.cursor, 1000);
});

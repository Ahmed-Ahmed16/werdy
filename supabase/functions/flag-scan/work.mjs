import { errorMessage } from "../_shared/cron.ts";

const STUDENTS_PER_TICK = 8;
// Each page holds up to 500 changes. These limits keep one tick well inside
// the 45 second lease, the 55 second cron request and the Edge Function CPU
// limit, whatever the streams hold. CPU time counts only the scanner's own work.
export const PAGES_PER_TICK = 40;
export const PAGES_PER_STUDENT = 20;
export const TICK_BUDGET_MS = 30_000;
export const CPU_BUDGET_MS = 1_000;

/// `scanners.resume(saved, input)` builds a scanner from the stored checkpoint.
export async function scanBatch(rpc, scanners, clock = Date.now) {
  const students = JSON.parse(await rpc("werdy_flag_scan_claim", { max_rows: STUDENTS_PER_TICK }));
  const budget = { pages: PAGES_PER_TICK, deadline: clock() + TICK_BUDGET_MS, read: 0, cpu: 0 };
  const outcome = { completed: 0, paused: 0, stale: 0, failed: 0, pages: 0 };
  for (const student of students) {
    try {
      outcome[await scanStudent(student, rpc, scanners, budget, clock)]++;
    } catch (error) {
      // One bad stream should leave the other leased students scannable.
      console.error("Flag scan failed for one student", errorMessage(error));
      outcome.failed++;
    }
  }
  outcome.pages = budget.read;
  return outcome;
}

async function scanStudent(student, rpc, scanners, budget, clock) {
  const timed = (work) => {
    const started = clock();
    try {
      return work();
    } finally {
      budget.cpu += clock() - started;
    }
  };
  // A restore costs CPU too, so a tick that has spent its budget leaves the
  // rest of its students for later ticks. Releasing the claim puts each of
  // them first in the next claim, so no student waits behind the same one.
  if (budget.cpu >= CPU_BUDGET_MS || clock() >= budget.deadline) {
    await rpc("werdy_flag_scan_release", { student: student.owner, scan_lease: student.lease })
      .catch((error) => console.error("Flag scan release failed", errorMessage(error)));
    return "paused";
  }
  const saved = await rpc("werdy_flag_scan_resume", { student: student.owner, scan_lease: student.lease });
  if (JSON.parse(saved) === null) return "stale";
  const scanner = timed(() => scanners.resume(saved, JSON.stringify(student.input)));
  const start = scanner.cursor();
  const keep = async () => JSON.parse(await rpc("werdy_flag_scan_save", {
    student: student.owner, scan_lease: student.lease, scan_cursor: scanner.cursor(),
    scan_checkpoint: timed(() => scanner.checkpoint()), scan_progress: JSON.parse(scanner.progress()),
  }));
  try {
    let pages = 0;
    while (scanner.cursor() !== student.head) {
      // The first page is always read, so a checkpoint whose restore takes
      // the whole budget still moves forward.
      if (pages >= PAGES_PER_STUDENT || budget.pages <= 0 || clock() >= budget.deadline
        || (pages > 0 && budget.cpu >= CPU_BUDGET_MS)) {
        if (scanner.cursor() === start) return "paused";
        return (await keep()) ? "paused" : "stale";
      }
      const cursor = scanner.cursor();
      const rawPage = await rpc("werdy_flag_scan_page", {
        student: student.owner, after_cursor: cursor, scan_head: student.head,
      });
      pages++;
      budget.pages--;
      budget.read++;
      timed(() => scanner.apply_page(rawPage));
      if (scanner.cursor() === cursor) throw new Error("Incomplete flag scan page");
    }
    const steps = timed(() => scanner.finish(JSON.stringify(student.input)));
    return JSON.parse(await rpc("werdy_flag_scan_finish", {
      student: student.owner, cohort: student.cohort, scan_lease: student.lease,
      scan_head: student.head, plan_hash: student.plan_hash, scan_steps: JSON.parse(steps),
      // An unchanged checkpoint is not sent back, so the server keeps its copy.
      scan_checkpoint: scanner.checkpoint_changed() ? timed(() => scanner.checkpoint()) : null,
      scan_progress: JSON.parse(scanner.progress()),
    })) ? "completed" : "stale";
  } catch (error) {
    // Keep the pages already read, so a retry continues from there.
    if (scanner.cursor() !== start) {
      await keep().catch((saveError) => console.error("Flag scan save failed", errorMessage(saveError)));
    }
    throw error;
  } finally {
    scanner.free();
  }
}

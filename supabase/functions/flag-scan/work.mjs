const STUDENTS_PER_TICK = 8;

export async function scanBatch(rpc, createScanner) {
  const students = JSON.parse(await rpc("werdy_flag_scan_claim", { max_rows: STUDENTS_PER_TICK }));
  let completed = 0;
  let stale = 0;
  let failed = 0;
  for (const student of students) {
    try {
      if (await scanStudent(student, rpc, createScanner)) completed++;
      else stale++;
    } catch {
      // One bad stream should leave the other leased students scannable.
      failed++;
    }
  }
  return { completed, stale, failed };
}

async function scanStudent(student, rpc, createScanner) {
  const scanner = createScanner();
  try {
    while (scanner.cursor() !== student.head) {
      const cursor = scanner.cursor();
      const rawPage = await rpc("werdy_flag_scan_page", {
        student: student.owner, after_cursor: cursor, scan_head: student.head,
      });
      scanner.apply_page(rawPage);
      if (scanner.cursor() === cursor) throw new Error("Incomplete flag scan page");
    }
    const assessment = JSON.parse(scanner.assess(JSON.stringify(student.input)));
    return JSON.parse(await rpc("werdy_flag_scan_finish", {
      student: student.owner, cohort: student.cohort, scan_lease: student.lease,
      scan_head: student.head, plan_hash: student.plan_hash, ...assessment,
    }));
  } finally {
    scanner.free();
  }
}

import assert from "node:assert/strict";
import { test } from "node:test";
import { qrPath } from "./qr.mjs";

test("the same address always gives the same code", () => {
  assert.deepEqual(qrPath("https://werdy-app.vercel.app/"), qrPath("https://werdy-app.vercel.app/"));
});

test("the code has dark modules and a quiet zone around the square", () => {
  const { d, size } = qrPath("https://werdy-app.vercel.app/en/");
  assert.ok(d.startsWith("M"));
  assert.ok(size >= 21 + 8);
  // No module is drawn inside the quiet zone.
  const starts = [...d.matchAll(/M(\d+) (\d+)h/g)].map((m) => [Number(m[1]), Number(m[2])]);
  for (const [x, y] of starts) {
    assert.ok(x >= 4 && y >= 4 && x < size - 4 && y < size - 4);
  }
});

test("different pages give different codes", () => {
  assert.notEqual(qrPath("https://werdy-app.vercel.app/").d, qrPath("https://werdy-app.vercel.app/en/").d);
});

import assert from "node:assert/strict";
import { test } from "node:test";

import { formatDate, formatSizeMb } from "./format.mjs";

test("a size shows megabytes with one decimal", () => {
  assert.equal(formatSizeMb(41_234_567), "41.2");
  assert.equal(formatSizeMb(1_000_000), "1.0");
});

test("a size that is missing or not a number shows nothing", () => {
  for (const bad of [null, undefined, 0, -5, 1.5, "41", Number.NaN]) {
    assert.equal(formatSizeMb(bad), null);
  }
});

test("an English date names the month and uses the UTC day", () => {
  assert.equal(formatDate("2026-12-10T08:30:00Z", "en"), "10 December 2026");
  assert.equal(formatDate("2026-12-10T23:59:59Z", "en"), "10 December 2026");
});

test("an Arabic date uses Western digits and the Arabic month", () => {
  const text = formatDate("2026-12-10T08:30:00Z", "ar");
  assert.match(text, /^10 /);
  assert.match(text, /2026/);
  assert.match(text, /ديسمبر/);
});

test("a date that is missing or invalid shows nothing", () => {
  for (const bad of [null, undefined, "", "not a date"]) {
    assert.equal(formatDate(bad, "en"), null);
  }
});

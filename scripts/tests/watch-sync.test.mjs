import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import { runInNewContext } from "node:vm";

test("only one check runs while visible, including after resume and reconnect", async () => {
  const script = await readFile(new URL("../../crates/werdy-app/src/account/watch-sync.js", import.meta.url), "utf8");
  const document = Object.assign(new EventTarget(), { hidden: false });
  const window = new EventTarget();
  const navigator = { onLine: true };
  let now = 0;
  let count = 0;
  let reply;
  let tick;
  const watching = runInNewContext(`(async () => { ${script} })()`, {
    document, window, navigator, performance: { now: () => now },
    dioxus: {
      send() { count++; },
      recv() { return new Promise(resolve => { reply = resolve; }); },
    },
    setInterval(callback, delay) {
      assert.equal(delay, 15000);
      tick = callback;
      return 1;
    },
    clearInterval() { tick = undefined; },
  });
  assert.equal(count, 1);
  now = 15000;
  tick();
  assert.equal(count, 1);
  reply("ready");
  await new Promise(resolve => setImmediate(resolve));
  tick();
  assert.equal(count, 2);
  reply("ready");
  await new Promise(resolve => setImmediate(resolve));

  document.hidden = true;
  document.dispatchEvent(new Event("visibilitychange"));
  assert.equal(tick, undefined);
  now += 60000;
  document.hidden = false;
  document.dispatchEvent(new Event("visibilitychange"));
  window.dispatchEvent(new Event("pageshow"));
  assert.equal(count, 3);
  reply("ready");
  await new Promise(resolve => setImmediate(resolve));

  navigator.onLine = false;
  window.dispatchEvent(new Event("offline"));
  assert.equal(tick, undefined);
  now += 60000;
  navigator.onLine = true;
  window.dispatchEvent(new Event("online"));
  assert.equal(count, 4);
  reply("stop");
  await watching;
  assert.equal(tick, undefined);
  window.dispatchEvent(new Event("online"));
  assert.equal(count, 4);
});

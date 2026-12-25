import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

const script = readFileSync(new URL("../src/platform/spill_storage.js", import.meta.url), "utf8");

function load() {
    const context = { setTimeout, clearTimeout };
    vm.createContext(context);
    vm.runInContext(script, context);
    return context.werdySpillCreate;
}

// localStorage that refuses a write once the stored text passes `limit`
// characters, the way browsers refuse past about 5 MB.
function fakeLocal(limit = 100) {
    const items = new Map();
    const used = (skip) =>
        [...items].reduce((sum, [key, value]) => sum + (key === skip ? 0 : key.length + value.length), 0);
    return {
        items,
        getItem: (key) => (items.has(key) ? items.get(key) : null),
        setItem(key, value) {
            if (used(key) + key.length + value.length > limit) {
                const error = new Error("full");
                error.name = "QuotaExceededError";
                throw error;
            }
            items.set(key, String(value));
        },
        removeItem: (key) => items.delete(key),
    };
}

// IndexedDB stand in. Writes wait until `flush()`, so a test can look at the
// state in between, and `failNext` makes the next write fail.
function fakeKv() {
    const rows = new Map();
    const waiting = [];
    const kv = {
        rows,
        failNext: false,
        get: async (key) => rows.get(key),
        stall: false,
        putIfNewer: (key, row) =>
            new Promise((resolve, reject) => {
                const fail = kv.failNext;
                kv.failNext = false;
                if (kv.stall) return;
                waiting.push(() => {
                    if (fail) return reject(new Error("write failed"));
                    const stored = rows.get(key);
                    if (stored && stored.seq >= row.seq) return resolve(false);
                    rows.set(key, row);
                    resolve(true);
                });
            }),
        del: (key) =>
            new Promise((resolve) => {
                waiting.push(() => (rows.delete(key), resolve()));
            }),
        // Runs queued writes, and any they queue, until none is left.
        async flush() {
            const tick = () => new Promise((resolve) => setImmediate(resolve));
            await tick();
            while (waiting.length) {
                waiting.shift()();
                await tick();
            }
        },
    };
    return kv;
}

const big = (char) => char.repeat(300);

test("keys that fit stay in localStorage, and other keys pass straight through", () => {
    const local = fakeLocal(1000);
    const spill = load()(local, fakeKv());
    spill.set("werdy.records", "{}");
    spill.set("werdy.session", "s");
    assert.equal(local.getItem("werdy.records"), "{}");
    assert.equal(spill.get("werdy.records"), "{}");
    assert.equal(spill.get("werdy.session"), "s");
    assert.equal(local.getItem("werdy.records.spilled"), null);
});

test("a write that no longer fits moves to IndexedDB, and the old copy goes only after it is stored", async () => {
    const local = fakeLocal(200);
    const kv = fakeKv();
    const spill = load()(local, kv);
    spill.set("werdy.records", "small");
    spill.set("werdy.records", big("a"));
    // Until IndexedDB has it, this tab reads the new value and storage keeps the old one.
    assert.equal(spill.get("werdy.records"), big("a"));
    assert.equal(local.getItem("werdy.records"), "small");
    assert.equal(local.getItem("werdy.records.spilled"), null);

    await kv.flush();
    assert.equal(kv.rows.get("werdy.records").value, big("a"));
    assert.equal(local.getItem("werdy.records"), null);
    assert.notEqual(local.getItem("werdy.records.spilled"), null);

    // A fresh start loads it before the app reads anything.
    const restarted = load()(local, kv);
    assert.throws(() => restarted.get("werdy.records"), /still loading/);
    await restarted.ready();
    assert.equal(restarted.get("werdy.records"), big("a"));
});

test("a spilled key that can not be loaded never reads as empty", async () => {
    const local = fakeLocal(200);
    local.setItem("werdy.records.spilled", "1");
    const kv = { get: async () => { throw new Error("no IndexedDB"); } };
    const spill = load()(local, kv);
    await spill.ready();
    assert.throws(() => spill.get("werdy.records"), /still loading/);
    assert.throws(() => spill.set("werdy.records", "{}"), /still loading/);
});

test("a full device with no IndexedDB refuses the write and keeps what was saved", () => {
    const local = fakeLocal(200);
    const spill = load()(local, null);
    spill.set("werdy.records", "saved");
    assert.throws(() => spill.set("werdy.records", big("b")), { name: "QuotaExceededError" });
    assert.equal(spill.get("werdy.records"), "saved");
});

test("a failed IndexedDB write keeps the old copy, and the next save says so", async () => {
    const local = fakeLocal(200);
    const kv = fakeKv();
    const spill = load()(local, kv);
    spill.set("werdy.records", "saved");
    kv.failNext = true;
    spill.set("werdy.records", big("c"));
    await kv.flush();
    assert.equal(local.getItem("werdy.records"), "saved");
    assert.equal(local.getItem("werdy.records.spilled"), null);
    // The next change is still written, but the app is told the last one failed.
    assert.throws(() => spill.set("werdy.records", big("d")), /did not reach IndexedDB/);
    await kv.flush();
    assert.equal(kv.rows.get("werdy.records").value, big("d"));
    spill.set("werdy.records", big("e"));
    await kv.flush();
    assert.equal(spill.get("werdy.records"), big("e"));
});

test("writes reach IndexedDB in order, and only the newest one moves the marker", async () => {
    const local = fakeLocal(200);
    const kv = fakeKv();
    let clock = 1;
    const spill = load()(local, kv, () => {}, () => clock++);
    spill.set("werdy.records", big("1"));
    spill.set("werdy.records", big("2"));
    spill.set("werdy.records", big("3"));
    await kv.flush();
    const row = kv.rows.get("werdy.records");
    assert.equal(row.value, big("3"));
    assert.equal(local.getItem("werdy.records.spilled"), String(row.seq));
});

test("a key that has spilled stays spilled, so it does not move back and forth", async () => {
    const local = fakeLocal(200);
    const kv = fakeKv();
    const spill = load()(local, kv);
    spill.set("werdy.records", big("a"));
    await kv.flush();
    spill.set("werdy.records", "small again");
    await kv.flush();
    assert.equal(local.getItem("werdy.records"), null);
    assert.notEqual(local.getItem("werdy.records.spilled"), null);
    assert.equal(kv.rows.get("werdy.records").value, "small again");
    assert.equal(spill.get("werdy.records"), "small again");
});

test("a start with nothing spilled never opens IndexedDB", async () => {
    const local = fakeLocal(200);
    local.setItem("werdy.records", "{}");
    let opened = 0;
    const kv = { get: async () => { opened += 1; } };
    const spill = load()(local, kv);
    await spill.ready();
    assert.equal(opened, 0);
    assert.equal(spill.get("werdy.records"), "{}");
});

test("removing a key clears both copies", async () => {
    const local = fakeLocal(200);
    const kv = fakeKv();
    const spill = load()(local, kv);
    spill.set("werdy.sync", big("s"));
    await kv.flush();
    spill.remove("werdy.sync");
    await kv.flush();
    assert.equal(local.getItem("werdy.sync"), null);
    assert.equal(local.getItem("werdy.sync.spilled"), null);
    assert.equal(kv.rows.has("werdy.sync"), false);
    assert.equal(spill.get("werdy.sync"), null);
});

test("another tab's spilled write is loaded and announced", async () => {
    const local = fakeLocal(200);
    const kv = fakeKv();
    const seen = [];
    const spill = load()(local, kv, (key) => seen.push(key));
    kv.rows.set("werdy.records", { seq: 5, value: big("t") });
    local.setItem("werdy.records.spilled", "5");
    await spill.storageEvent("werdy.records.spilled", "5");
    assert.deepEqual(seen, ["werdy.records"]);
    assert.equal(spill.get("werdy.records"), big("t"));
    local.removeItem("werdy.records.spilled");
    local.setItem("werdy.records", "back");
    await spill.storageEvent("werdy.records.spilled", null);
    assert.equal(spill.get("werdy.records"), "back");
    await spill.storageEvent("werdy.session", "x");
    assert.equal(seen.length, 2);
});

test("removing a key that never spilled does not open IndexedDB", () => {
    const local = fakeLocal(200);
    let opened = 0;
    const kv = { get: async () => { opened += 1; }, putIfNewer: async () => { opened += 1; }, del: async () => { opened += 1; } };
    const spill = load()(local, kv);
    spill.set("werdy.sync", "{}");
    spill.remove("werdy.sync");
    assert.equal(opened, 0);
    assert.equal(local.getItem("werdy.sync"), null);
});

test("a copy another tab saves while this tab moves the key is kept, and this tab is told", async () => {
    const local = fakeLocal(200);
    const kv = fakeKv();
    const told = [];
    const tabA = load()(local, kv, (key) => told.push(key));
    const tabB = load()(local, kv);
    tabA.set("werdy.records", "old");
    tabA.set("werdy.records", big("a"));
    // Tab B saves a smaller value that fits before A's move is stored.
    tabB.set("werdy.records", "from B");
    await kv.flush();
    assert.equal(local.getItem("werdy.records"), "from B");
    assert.equal(local.getItem("werdy.records.spilled"), null);
    assert.deepEqual(told, ["werdy.records"]);
    assert.equal(tabA.get("werdy.records"), "from B");
    assert.throws(() => tabA.set("werdy.records", "next"), /did not reach IndexedDB/);
});

test("an older write from another tab never replaces a newer one in IndexedDB", async () => {
    const local = fakeLocal(200);
    const kv = fakeKv();
    let clockA = 1;
    let clockB = 100;
    const tabA = load()(local, kv, () => {}, () => clockA++);
    const tabB = load()(local, kv, () => {}, () => clockB++);
    tabA.set("werdy.records", big("a"));
    await kv.flush();
    await tabB.ready();
    assert.equal(tabB.get("werdy.records"), big("a"));
    tabB.set("werdy.records", big("b"));
    await kv.flush();
    // Tab A has not heard of B's write and saves with an older clock.
    tabA.set("werdy.records", big("c"));
    await kv.flush();
    await tabA.settled();
    assert.equal(kv.rows.get("werdy.records").value, big("b"));
    assert.equal(tabA.get("werdy.records"), big("b"));
    assert.throws(() => tabA.set("werdy.records", big("d")), /did not reach IndexedDB/);
    assert.notEqual(local.getItem("werdy.records.spilled"), null);
});

test("while another tab's move loads, this tab reads the copy it last saw instead of failing", async () => {
    const local = fakeLocal(200);
    const kv = fakeKv();
    const told = [];
    const tabB = load()(local, kv, (key) => told.push(key));
    local.setItem("werdy.records", "seen by B");
    assert.equal(tabB.get("werdy.records"), "seen by B");
    // Tab A moves it.
    const tabA = load()(local, kv);
    tabA.set("werdy.records", big("a"));
    await kv.flush();
    assert.equal(local.getItem("werdy.records"), null);
    assert.equal(tabB.get("werdy.records"), "seen by B");
    assert.throws(() => tabB.set("werdy.records", "x"), /still loading/);
    await tabB.settled();
    assert.deepEqual(told, ["werdy.records"]);
    assert.equal(tabB.get("werdy.records"), big("a"));
});

test("a marker that does not fit puts the old copy back", async () => {
    const local = fakeLocal(330);
    const kv = fakeKv();
    const spill = load()(local, kv);
    spill.set("werdy.sync", "x".repeat(290));
    // Fill the rest, so neither the new value nor the marker fits.
    local.setItem("werdy.lease", "y".repeat(16));
    spill.set("werdy.sync", big("s"));
    await kv.flush();
    // Dropping the old copy frees room, so here the marker fits after all.
    assert.notEqual(local.getItem("werdy.sync.spilled"), null);
    assert.equal(local.getItem("werdy.sync"), null);

    const tight = fakeLocal(30);
    const kv2 = fakeKv();
    const second = load()(tight, kv2);
    tight.setItem("werdy.lease", "z".repeat(18));
    second.set("werdy.sync", big("t"));
    await kv2.flush();
    assert.equal(tight.getItem("werdy.sync.spilled"), null);
    assert.throws(() => second.set("werdy.sync", big("u")), /did not reach IndexedDB/);
});

test("a write that never answers counts as failed", async () => {
    const local = fakeLocal(200);
    const kv = fakeKv();
    kv.stall = true;
    const spill = load()(local, kv, () => {}, () => Date.now(), { write: 20 });
    spill.set("werdy.records", "saved");
    spill.set("werdy.records", big("a"));
    await new Promise((resolve) => setTimeout(resolve, 60));
    assert.equal(local.getItem("werdy.records"), "saved");
    kv.stall = false;
    assert.throws(() => spill.set("werdy.records", big("b")), /did not reach IndexedDB/);
});

test("a load that finishes after this tab wrote does not undo the write", async () => {
    const local = fakeLocal(200);
    const kv = fakeKv();
    let clock = 1000;
    kv.rows.set("werdy.records", { seq: 5, value: big("old") });
    local.setItem("werdy.records.spilled", "5");
    const spill = load()(local, kv, () => {}, () => clock++);
    await spill.ready();
    // Another tab's marker event starts a load; this tab writes before it ends.
    const event = spill.storageEvent("werdy.records.spilled", "6");
    kv.rows.set("werdy.records", { seq: 6, value: big("other") });
    spill.set("werdy.records", big("mine"));
    await event;
    assert.equal(spill.get("werdy.records"), big("mine"));
});

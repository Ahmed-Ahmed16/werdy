import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

const script = readFileSync(new URL("../src/ui/adhkar/page.js", import.meta.url), "utf8");
const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;
const settled = () => new Promise(resolve => setImmediate(resolve));

// A page with the listeners, the wake lock and the channel to the app.
function openPage({ refuse = false, noLock = false } = {}) {
    const listeners = {};
    const log = [];
    const sent = [];
    const inbox = [];
    let waiting = null;
    const target = {
        addEventListener(kind, listener) { listeners[kind] = listener; },
        removeEventListener(kind, listener) { if (listeners[kind] === listener) delete listeners[kind]; }
    };
    const page = { ...target, visibilityState: "visible" };
    const wakeLock = noLock ? undefined : {
        async request(kind) {
            if (refuse) throw new Error("refused");
            log.push(`request ${kind}`);
            return { async release() { log.push("release"); } };
        }
    };
    const dioxus = {
        send: value => sent.push(value),
        recv: () => new Promise(resolve => {
            if (inbox.length) resolve(inbox.shift());
            else waiting = resolve;
        })
    };
    const tell = message => {
        if (waiting) { const resolve = waiting; waiting = null; resolve(message); }
        else inbox.push(message);
    };
    const run = vm.runInNewContext(
        `(AsyncFunction) => new AsyncFunction("dioxus", "document", "window", "navigator", script)`,
        { script }
    )(AsyncFunction);
    const done = run(dioxus, page, target, { wakeLock });
    return { listeners, log, sent, page, tell, done };
}

test("the screen stays on while open, is asked again on return and let go on leaving", async () => {
    const page = openPage();
    page.tell("werdy.demo.adhkar");
    await settled();
    assert.deepEqual(page.log, ["request screen"]);

    page.page.visibilityState = "hidden";
    await page.listeners.visibilitychange();
    assert.deepEqual(page.log, ["request screen"], "a hidden page asked for the lock");
    page.page.visibilityState = "visible";
    await page.listeners.visibilitychange();
    assert.deepEqual(page.log, ["request screen", "request screen"]);

    page.tell(true);
    await page.done;
    assert.equal(page.log.at(-1), "release");
    assert.deepEqual(Object.keys(page.listeners), []);
});

test("only a change to this record's key tells the app", async () => {
    const page = openPage();
    page.tell("werdy.demo.adhkar");
    await settled();
    page.listeners.storage({ key: "werdy.demo.records" });
    assert.deepEqual(page.sent, []);
    page.listeners.storage({ key: "werdy.demo.adhkar" });
    assert.deepEqual(page.sent, [true]);
});

test("a refused or missing wake lock changes nothing", async () => {
    for (const options of [{ refuse: true }, { noLock: true }]) {
        const page = openPage(options);
        page.tell("werdy.adhkar");
        await settled();
        page.tell(true);
        await page.done;
        assert.deepEqual(page.log, []);
    }
});

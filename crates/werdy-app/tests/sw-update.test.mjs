import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

const script = readFileSync(new URL("../src/platform/sw_update.js", import.meta.url), "utf8");
const helper = `window.werdySwUpdate = async (operation) => {\n${script}\n};`;

function makeEmitter() {
    const map = new Map();
    return {
        addEventListener(type, fn) {
            if (!map.has(type)) map.set(type, new Set());
            map.get(type).add(fn);
        },
        removeEventListener(type, fn) {
            map.get(type)?.delete(fn);
        },
        dispatchEvent(event) {
            for (const fn of map.get(event.type) ?? []) fn(event);
        },
    };
}

function makeWorker(state = "installing", onMessage) {
    const emitter = makeEmitter();
    const messages = [];
    const worker = {
        state,
        messages,
        addEventListener: emitter.addEventListener,
        removeEventListener: emitter.removeEventListener,
        postMessage(data, ports) {
            messages.push(data);
            onMessage?.(data, ports);
        },
        setState(next) {
            worker.state = next;
            emitter.dispatchEvent({ type: "statechange" });
        },
    };
    return worker;
}

function browser({
    registration,
    controller = null,
    onLine = true,
    now = 100_000,
    supported = true,
} = {}) {
    let clock = now;
    let reloads = 0;
    const windowEvents = [];
    const winEmitter = makeEmitter();
    const docEmitter = makeEmitter();
    const swEmitter = makeEmitter();
    const windowObj = {
        addEventListener: winEmitter.addEventListener,
        dispatchEvent(event) {
            windowEvents.push(event.type);
            winEmitter.dispatchEvent(event);
        },
        werdySwRegistration: registration ? Promise.resolve(registration) : undefined,
    };
    const documentObj = {
        visibilityState: "visible",
        addEventListener: docEmitter.addEventListener,
    };
    const navigatorObj = supported
        ? {
            onLine,
            serviceWorker: {
                controller,
                addEventListener: swEmitter.addEventListener,
                getRegistration: async () => registration ?? null,
            },
        }
        : { onLine };
    class FakeMessageChannel {
        constructor() {
            this.port1 = { onmessage: null };
            this.port2 = {
                postMessage: (data) => {
                    queueMicrotask(() => this.port1.onmessage?.({ data }));
                },
            };
        }
    }
    const context = vm.createContext({
        window: windowObj,
        document: documentObj,
        navigator: navigatorObj,
        location: { reload: () => { reloads += 1; } },
        Event: class { constructor(type) { this.type = type; } },
        Date: { now: () => clock },
        MessageChannel: FakeMessageChannel,
        // The script waits 10 and 15 seconds; run those waits 1000 times faster.
        setTimeout: (fn, ms) => setTimeout(fn, ms / 1000),
        clearTimeout,
    });
    return {
        // The app defines the helper once, with the "init" call, and then
        // calls it for each operation (SW_UPDATE_HELPER in update.rs, #442).
        run: (operation) => {
            if (!windowObj.werdySwUpdate) vm.runInContext(helper, context);
            return vm.runInContext(`window.werdySwUpdate(${JSON.stringify(operation)})`, context);
        },
        advance: (ms) => { clock += ms; },
        setOnline: (value) => { navigatorObj.onLine = value; },
        setController: (value) => { navigatorObj.serviceWorker.controller = value; },
        emitVisibility: (state) => {
            documentObj.visibilityState = state;
            docEmitter.dispatchEvent({ type: "visibilitychange" });
        },
        emitOnline: () => winEmitter.dispatchEvent({ type: "online" }),
        emitControllerChange: () => swEmitter.dispatchEvent({ type: "controllerchange" }),
        windowEvents,
        windowObj,
        get reloads() { return reloads; },
    };
}

function makeRegistration({ waiting = null, installing = null, active = null, onUpdate } = {}) {
    const emitter = makeEmitter();
    let updates = 0;
    const reg = {
        waiting,
        installing,
        active,
        addEventListener: emitter.addEventListener,
        emitUpdateFound: () => emitter.dispatchEvent({ type: "updatefound" }),
        update: async () => {
            updates += 1;
            if (onUpdate) await onUpdate(reg);
        },
        get updates() { return updates; },
    };
    return reg;
}

test("first install controllerchange does not reload and an unrequested takeover only shows the toast", async () => {
    const reg = makeRegistration();
    const page = browser({ registration: reg, controller: null });
    assert.deepEqual(structuredClone(await page.run("init")), { supported: true, ready: false });

    // First time clients.claim() must not reload the page.
    page.emitControllerChange();
    assert.equal(page.reloads, 0);

    // Another tab applied an update. This tab may hold an unsaved note, so it
    // must not reload by itself. It shows the update toast instead.
    page.emitControllerChange();
    page.emitControllerChange();
    assert.equal(page.reloads, 0);
    assert.equal(page.windowEvents.includes("werdyupdate"), true);

    // The reload button then reloads this tab even though no worker is waiting.
    assert.equal(await page.run("apply"), true);
    assert.equal(page.reloads, 1);
});

test("a takeover shows the toast again in a tab that dismissed it earlier", async () => {
    const waiting = makeWorker("installed");
    const active = makeWorker("activated");
    const reg = makeRegistration({ waiting, active });
    const page = browser({ registration: reg, controller: active });
    await page.run("init");
    assert.deepEqual(page.windowEvents, ["werdyupdate"]);
    page.emitControllerChange();
    assert.deepEqual(page.windowEvents, ["werdyupdate", "werdyupdate"]);
    assert.equal(page.reloads, 0);
});

test("the tab that asked for the update reloads once on controllerchange", async () => {
    const waiting = makeWorker("installed");
    const active = makeWorker("activated");
    const reg = makeRegistration({ waiting, active });
    const page = browser({ registration: reg, controller: active });
    await page.run("init");
    assert.equal(await page.run("apply"), true);
    page.emitControllerChange();
    page.emitControllerChange();
    assert.equal(page.reloads, 1);
});

test("the toast listener sees an update that became ready before it attached", async () => {
    const waiting = makeWorker("installed");
    const active = makeWorker("activated");
    const reg = makeRegistration({ waiting, active });
    const page = browser({ registration: reg, controller: active });
    await page.run("init");
    assert.equal(page.windowObj.werdyUpdateReady, true);
    // The event already fired. Waiting must still resolve, and consume the flag.
    assert.equal(await page.run("wait"), true);
    assert.equal(page.windowObj.werdyUpdateReady, false);
});

test("the toast listener waits for a future update when none is ready yet", async () => {
    const next = makeWorker("installing");
    const active = makeWorker("activated");
    const reg = makeRegistration({ active });
    const page = browser({ registration: reg, controller: active });
    await page.run("init");
    let resolved = false;
    const pending = page.run("wait").then((value) => { resolved = value; });
    await new Promise((done) => setTimeout(done, 5));
    assert.equal(resolved, false);
    reg.installing = next;
    reg.emitUpdateFound();
    next.setState("installed");
    await pending;
    assert.equal(resolved, true);
});

test("waiting worker fires werdyupdate and apply sends SKIP_WAITING", async () => {
    const waiting = makeWorker("installed");
    const active = makeWorker("activated");
    const reg = makeRegistration({ waiting, active });
    const page = browser({ registration: reg, controller: active });

    assert.deepEqual(structuredClone(await page.run("init")), { supported: true, ready: true });
    assert.deepEqual(page.windowEvents, ["werdyupdate"]);

    assert.equal(await page.run("apply"), true);
    assert.deepEqual(structuredClone(waiting.messages), [{ type: "SKIP_WAITING" }]);
});

test("visibility resume and online checks are throttled to once per minute", async () => {
    const reg = makeRegistration();
    const page = browser({ registration: reg, controller: makeWorker("activated") });
    await page.run("init");

    page.emitVisibility("hidden");
    assert.equal(reg.updates, 0);

    page.emitVisibility("visible");
    assert.equal(reg.updates, 1);

    // Second check within 60s is skipped.
    page.advance(30_000);
    page.emitOnline();
    assert.equal(reg.updates, 1);

    // After 60s, check runs again.
    page.advance(31_000);
    page.emitOnline();
    assert.equal(reg.updates, 2);
});

test("manual check detects a newly installing worker and marks update ready", async () => {
    const active = makeWorker("activated");
    const next = makeWorker("installing");
    const reg = makeRegistration({
        active,
        onUpdate: async (r) => {
            r.installing = next;
            r.emitUpdateFound();
            queueMicrotask(() => {
                r.waiting = next;
                r.installing = null;
                next.setState("installed");
            });
        },
    });
    const page = browser({ registration: reg, controller: active });
    await page.run("init");
    assert.equal(await page.run("check"), "ready");
    assert.deepEqual(page.windowEvents, ["werdyupdate"]);
});

test("reset refuses to run while offline so cached files stay safe", async () => {
    const reg = makeRegistration({ active: makeWorker("activated") });
    const page = browser({ registration: reg, controller: reg.active, onLine: false });
    assert.equal(await page.run("reset"), "offline");
    assert.equal(await page.run("check"), "offline");
    assert.equal(reg.updates, 0);
    assert.equal(page.reloads, 0);
});

test("reset activates a waiting worker when an update is found", async () => {
    const waiting = makeWorker("installed");
    const active = makeWorker("activated");
    const reg = makeRegistration({
        active,
        onUpdate: async (r) => { r.waiting = waiting; },
    });
    const page = browser({ registration: reg, controller: active });
    await page.run("init");

    assert.equal(await page.run("reset"), "reloading");
    assert.deepEqual(structuredClone(waiting.messages), [{ type: "SKIP_WAITING" }]);
    assert.equal(page.reloads, 0); // Reload happens on controllerchange.
});

test("reset asks the active worker to purge and recache when no newer worker exists", async () => {
    const active = makeWorker("activated", (data, ports) => {
        assert.equal(data.type, "PURGE_AND_RECACHE");
        ports[0].postMessage({ ok: true });
    });
    const reg = makeRegistration({ active });
    const page = browser({ registration: reg, controller: active });
    await page.run("init");

    assert.equal(await page.run("reset"), "reloading");
    assert.equal(page.reloads, 1);
});

test("reset reports error without reloading if recache fails", async () => {
    const active = makeWorker("activated", (_data, ports) => {
        ports[0].postMessage({ ok: false, error: "503" });
    });
    const reg = makeRegistration({ active });
    const page = browser({ registration: reg, controller: active });
    await page.run("init");

    assert.equal(await page.run("reset"), "error");
    assert.equal(page.reloads, 0);
});

function slowInstallRegistration(active) {
    const next = makeWorker("installing");
    return makeRegistration({
        active,
        onUpdate: async (r) => {
            r.installing = next;
            r.emitUpdateFound();
        },
    });
}

test("check says installing when the new worker is still downloading after the wait", async () => {
    const active = makeWorker("activated");
    const reg = slowInstallRegistration(active);
    const page = browser({ registration: reg, controller: active });
    await page.run("init");
    assert.equal(await page.run("check"), "installing");
    assert.equal(page.windowEvents.includes("werdyupdate"), false);
});

test("reset leaves a still installing release alone instead of purging its cache", async () => {
    const active = makeWorker("activated");
    const reg = slowInstallRegistration(active);
    const page = browser({ registration: reg, controller: active });
    await page.run("init");
    assert.equal(await page.run("reset"), "installing");
    assert.deepEqual(structuredClone(active.messages), []);
    assert.equal(page.reloads, 0);
});

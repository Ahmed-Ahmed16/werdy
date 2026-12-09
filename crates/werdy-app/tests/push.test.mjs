import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

const script = readFileSync(new URL("../src/platform/push.js", import.meta.url), "utf8");

test("open prayer messages reach the app once per tap while the listener is mounted", async () => {
    const listener = readFileSync(new URL("../src/platform/reminder_click.js", import.meta.url), "utf8");
    const serviceWorker = new EventTarget();
    const prayers = [];
    let stop;
    const closing = new Promise(resolve => { stop = resolve; });
    const session = vm.runInNewContext(`(async () => {${listener}\n})()`, {
        navigator: { serviceWorker },
        dioxus: { send: prayer => prayers.push(prayer), recv: () => closing }
    });
    const message = data => serviceWorker.dispatchEvent(new MessageEvent("message", { data }));
    for (const data of [null, {}, "OPEN_PRAYER", { type: "OTHER", prayer: "isha" },
        { type: "OPEN_PRAYER", prayer: 1 }]) message(data);
    message({ type: "OPEN_PRAYER", prayer: "isha" });
    message({ type: "OPEN_PRAYER", prayer: "isha" });
    assert.deepEqual(prayers, ["isha", "isha"]);
    stop();
    await session;
    message({ type: "OPEN_PRAYER", prayer: "asr" });
    assert.deepEqual(prayers, ["isha", "isha"]);
});

function browser(registration, {
    ready = new Promise(() => {}), supported = true, hasNotification = supported,
    userAgent = "", getRegistration, permission = "granted", requestPermission = async () => permission
} = {}) {
    let expire;
    let clock = 0;
    let deadline;
    let startTimer;
    const timerStarted = new Promise(resolve => { startTimer = resolve; });
    const serviceWorker = {
        ready,
        getRegistration: getRegistration ?? (async scope => {
            assert.equal(scope, "/werdy/");
            return registration;
        })
    };
    const context = vm.createContext({
        navigator: { serviceWorker, userAgent, maxTouchPoints: 0 },
        window: {
            ...(supported ? { PushManager: class {} } : {}),
            ...(hasNotification ? { Notification: class {} } : {})
        },
        Notification: { permission, requestPermission },
        matchMedia: () => ({ matches: false }),
        atob,
        setTimeout(callback, delay) { assert.equal(delay, 10_000); expire = callback; deadline = clock + delay; startTimer(); return 1; },
        clearTimeout() { expire = undefined; }
    });
    return {
        run: operation => vm.runInContext(`(async () => {const operation=${JSON.stringify(operation)}; const key="AQ"; ${script}\n})()`, context),
        timerStarted,
        expire: () => { assert.ok(expire, "operation must set timeout"); expire(); },
        advance: milliseconds => { clock += milliseconds; if (expire && clock >= deadline) expire(); }
    };
}

test("missing service worker lets subscription lookup and removal finish", async () => {
    const page = browser(undefined);
    const answer = operation => Promise.race([
        page.run(operation),
        new Promise(resolve => setTimeout(() => resolve("hung"), 50))
    ]);
    assert.equal(await answer("current"), null);
    assert.equal(await answer("unsubscribe"), true);
});

test("unsupported browser treats removal as complete", async () => {
    assert.equal(await browser(undefined, { supported: false }).run("unsubscribe"), true);
});

test("an iPhone outside the Home Screen app still reports denied permission", async () => {
    const page = browser(undefined, {
        supported: false,
        hasNotification: true,
        userAgent: "iPhone",
        permission: "denied"
    });
    assert.deepEqual({ ...await page.run("status") }, {
        supported: false,
        ios: true,
        standalone: false,
        permission: "denied"
    });
});

test("registered subscription can be read and removed", async () => {
    let removed = false;
    const subscription = {
        toJSON: () => ({ endpoint: "https://push.example.test/a", keys: { p256dh: "key", auth: "auth" } }),
        unsubscribe: async () => { removed = true; return true; }
    };
    const page = browser({ pushManager: { getSubscription: async () => subscription } });
    assert.equal((await page.run("current")).endpoint, "https://push.example.test/a");
    assert.equal(await page.run("unsubscribe"), true);
    assert.equal(removed, true);
});

test("registration lookup timeout answers Rust", async () => {
    const page = browser(undefined, { getRegistration: () => new Promise(() => {}) });
    const pending = page.run("current");
    page.expire();
    await assert.rejects(pending, /timed out/);
});

test("subscribe timeout answers Rust when registration never becomes ready", async () => {
    const page = browser(undefined);
    const pending = page.run("subscribe");
    await page.timerStarted;
    page.expire();
    await assert.rejects(pending, /timed out/);
});

test("permission answered after 15 seconds still subscribes", async () => {
    let answerPermission;
    const prompt = new Promise(resolve => { answerPermission = resolve; });
    const subscription = {
        toJSON: () => ({ endpoint: "https://push.example.test/late", keys: { p256dh: "key", auth: "auth" } })
    };
    const registration = { pushManager: { subscribe: async () => subscription } };
    const page = browser(registration, { ready: Promise.resolve(registration), requestPermission: () => prompt });
    const pending = page.run("subscribe");
    page.advance(15_000);
    answerPermission("granted");
    assert.equal((await pending).endpoint, "https://push.example.test/late");
});

test("subscribe timeout removes a subscription created by the browser", async () => {
    let startedSubscribe;
    const subscribeStarted = new Promise(resolve => { startedSubscribe = resolve; });
    let created = false;
    let removed = false;
    const subscription = { unsubscribe: async () => { removed = true; return true; } };
    const registration = { pushManager: {
        subscribe: () => { created = true; startedSubscribe(); return new Promise(() => {}); },
        getSubscription: async () => (created ? subscription : null)
    } };
    const page = browser(registration, { ready: Promise.resolve(registration) });
    const pending = page.run("subscribe");
    await page.timerStarted;
    await subscribeStarted;
    page.expire();
    await assert.rejects(pending, /timed out/);
    assert.equal(removed, true);
});

test("subscribe reuses an existing subscription with a matching key", async () => {
    let unsubscribed = false;
    let subscribed = false;
    const existing = {
        options: { applicationServerKey: new Uint8Array([1]).buffer },
        toJSON: () => ({ endpoint: "https://push.example.test/existing", keys: { p256dh: "old", auth: "auth" } }),
        unsubscribe: async () => { unsubscribed = true; return true; }
    };
    const registration = { pushManager: {
        getSubscription: async () => existing,
        subscribe: async () => { subscribed = true; throw new Error("should not subscribe"); }
    } };
    const page = browser(registration, { ready: Promise.resolve(registration) });
    const result = await page.run("subscribe");
    assert.deepEqual({ ...result }, { endpoint: "https://push.example.test/existing", p256dh: "old", auth: "auth" });
    assert.equal(unsubscribed, false);
    assert.equal(subscribed, false);
});

test("subscribe unsubscribes a mismatched key before subscribing again", async () => {
    const events = [];
    const stale = {
        options: { applicationServerKey: new Uint8Array([2]).buffer },
        unsubscribe: async () => { events.push("unsubscribe"); return true; }
    };
    const fresh = {
        toJSON: () => ({ endpoint: "https://push.example.test/fresh", keys: { p256dh: "new", auth: "auth2" } })
    };
    const registration = { pushManager: {
        getSubscription: async () => stale,
        subscribe: async options => {
            events.push("subscribe");
            assert.equal(options.userVisibleOnly, true);
            assert.deepEqual(Array.from(options.applicationServerKey), [1]);
            return fresh;
        }
    } };
    const page = browser(registration, { ready: Promise.resolve(registration) });
    const result = await page.run("subscribe");
    assert.deepEqual({ ...result }, { endpoint: "https://push.example.test/fresh", p256dh: "new", auth: "auth2" });
    assert.deepEqual(events, ["unsubscribe", "subscribe"]);
});

test("subscribe reuses an existing subscription when the browser omits applicationServerKey", async () => {
    const events = [];
    const existing = {
        options: { applicationServerKey: null },
        unsubscribe: async () => { events.push("unsubscribe"); return true; },
        toJSON: () => ({ endpoint: "https://push.example.test/shared", keys: { p256dh: "k", auth: "a" } })
    };
    const registration = { pushManager: {
        getSubscription: async () => existing,
        subscribe: async () => { events.push("subscribe"); throw new Error("should not resubscribe"); }
    } };
    const page = browser(registration, { ready: Promise.resolve(registration) });
    const result = await page.run("subscribe");
    assert.deepEqual({ ...result }, { endpoint: "https://push.example.test/shared", p256dh: "k", auth: "a" });
    assert.deepEqual(events, []);
});

test("resubscribe recovers a missing subscription without prompting when permission is granted", async () => {
    let prompted = false;
    const fresh = {
        toJSON: () => ({ endpoint: "https://push.example.test/recovered", keys: { p256dh: "k2", auth: "a2" } })
    };
    const registration = { pushManager: {
        getSubscription: async () => null,
        subscribe: async () => fresh
    } };
    const page = browser(registration, {
        ready: Promise.resolve(registration),
        permission: "granted",
        requestPermission: async () => { prompted = true; return "granted"; }
    });
    const result = await page.run("resubscribe");
    assert.deepEqual({ ...result }, { endpoint: "https://push.example.test/recovered", p256dh: "k2", auth: "a2" });
    assert.equal(prompted, false);
});

test("resubscribe returns null without prompting when permission is not granted", async () => {
    let prompted = false;
    let subscribed = false;
    const registration = { pushManager: {
        subscribe: async () => { subscribed = true; return null; }
    } };
    for (const permission of ["denied", "default"]) {
        const page = browser(registration, {
            ready: Promise.resolve(registration),
            permission,
            requestPermission: async () => { prompted = true; return "granted"; }
        });
        assert.equal(await page.run("resubscribe"), null);
    }
    assert.equal(prompted, false);
    assert.equal(subscribed, false);
});

test("subscribe timeout during initial lookup keeps an existing shared subscription intact", async () => {
    let lookupStarted;
    const started = new Promise(resolve => { lookupStarted = resolve; });
    let unsubscribed = false;
    let calls = 0;
    const existing = {
        unsubscribe: async () => { unsubscribed = true; return true; }
    };
    const registration = { pushManager: {
        getSubscription: () => {
            calls += 1;
            if (calls === 1) {
                lookupStarted();
                return new Promise(() => {});
            }
            return Promise.resolve(existing);
        },
        subscribe: async () => { throw new Error("should not reach subscribe"); }
    } };
    const page = browser(registration, { ready: Promise.resolve(registration) });
    const pending = page.run("subscribe");
    await page.timerStarted;
    await started;
    page.expire();
    await assert.rejects(pending, /timed out/);
    assert.equal(unsubscribed, false);
});

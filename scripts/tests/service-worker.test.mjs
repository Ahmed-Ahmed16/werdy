// Runs the service worker template against fake caches and a fake network.
// Run: node --test --test-timeout=5000 scripts/tests/service-worker.test.mjs
// SERVICE_WORKER=<file> runs the same checks against another copy.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const templatePath = process.env.SERVICE_WORKER ??
  fileURLToPath(new URL("../service-worker.template.js", import.meta.url));
const ORIGIN = "https://example.test";

class FakeRequest {
  constructor(input, init = {}) {
    this.url = new URL(typeof input === "string" ? input : input.url, ORIGIN).href;
    this.cache = init.cache ?? "default";
  }
}

function fakeCaches(stores = new Map(), { rejectPut = false, failSecondPut = false } = {}) {
  let puts = 0;
  const key = (request) => new URL(typeof request === "string" ? request : request.url, ORIGIN).href;
  const added = [];
  const open = async (name) => {
    if (!stores.has(name)) stores.set(name, new Map());
    const entries = stores.get(name);
    return {
      match: async (request) => entries.get(key(request))?.clone(),
      put: async (request, response) => {
        puts += 1;
        if (rejectPut || (failSecondPut && puts === 2)) throw new Error("cache write failed");
        // A real Cache reads the whole body, so a broken body rejects here.
        entries.set(key(request), new Response(await response.arrayBuffer()));
      },
      addAll: async (requests) => {
        for (const request of requests) {
          added.push(request);
          const url = typeof request === "string" ? request : new URL(request.url).pathname;
          entries.set(key(request), new Response(`cached ${url}`));
        }
      },
    };
  };
  return {
    stores,
    added,
    open,
    keys: async () => [...stores.keys()],
    has: async (name) => stores.has(name),
    delete: async (name) => stores.delete(name),
    match: async (request) => {
      for (const name of stores.keys()) {
        const found = await (await open(name)).match(request);
        if (found) return found;
      }
      return undefined;
    },
  };
}

function loadWorker(version, stores, cacheOptions, precache = ["/werdy/index.html", "/werdy/assets/app.wasm"]) {
  const handlers = {};
  const network = { mode: "online", seen: [] };
  const caches = fakeCaches(stores, cacheOptions);
  const fetch = (request) => {
    network.requests = (network.requests ?? 0) + 1;
    network.seen.push(request);
    if (network.mode === "offline") return Promise.reject(new TypeError("Load failed"));
    if (network.mode === "hanging") return new Promise(() => {});
    if (network.mode === "error") return Promise.resolve(new Response("bad", { status: 503 }));
    if (network.mode === "broken-body") {
      // Good headers, then the body stream fails halfway.
      const stream = new ReadableStream({ pull: (controller) => controller.error(new Error("connection lost")) });
      return Promise.resolve(new Response(stream, { status: 200 }));
    }
    return Promise.resolve(new Response(`network ${request.url ?? request}`));
  };
  const notifications = [];
  const clientsState = { windows: [], opened: [], claimed: 0 };
  let skippedWaiting = 0;
  const self = {
    location: new URL(ORIGIN),
    addEventListener: (type, handler) => { handlers[type] = handler; },
    skipWaiting: async () => { skippedWaiting += 1; },
    registration: {
      showNotification: async (title, options) => { notifications.push({ title, options }); },
    },
  };
  const clients = {
    claim: async () => { clientsState.claimed += 1; },
    matchAll: async () => clientsState.windows,
    openWindow: async (url) => {
      clientsState.opened.push(url);
      return { url };
    },
  };
  const source = readFileSync(templatePath, "utf8")
    .replace("__VERSION__", version)
    .replace("__PRECACHE__", JSON.stringify(precache))
    .replace(/NETWORK_TIMEOUT_MS = \d+/, "NETWORK_TIMEOUT_MS = 20");
  vm.runInNewContext(source, {
    self, caches, fetch, URL, Request: FakeRequest, Response, Promise, Error, TypeError,
    setTimeout, clearTimeout, clients,
  });
  return {
    handlers,
    network,
    caches,
    notifications,
    clients: clientsState,
    get skippedWaiting() { return skippedWaiting; },
  };
}

async function dispatch(worker, type, extra = {}) {
  let waited;
  let responded;
  worker.handlers[type]({
    ...extra,
    waitUntil: (promise) => { waited = promise; },
    respondWith: (promise) => { responded = promise; },
  });
  await waited;
  return responded;
}

async function pushNotification(worker, notification) {
  await dispatch(worker, "push", { data: { json: () => ({ notification }) } });
  return worker.notifications.at(-1);
}

async function installed(version = "one", stores = undefined, cacheOptions, precache) {
  const worker = loadWorker(version, stores, cacheOptions, precache);
  await dispatch(worker, "install");
  await dispatch(worker, "activate");
  return worker;
}

// Resolves to the response text, or to "timeout" if nothing answers in time.
async function body(worker, url, mode = "cors") {
  const request = { url: new URL(url, ORIGIN).href, method: "GET", mode };
  const response = await dispatch(worker, "fetch", { request });
  assert.ok(response, `the worker answers ${url}`);
  const late = new Promise((resolve) => setTimeout(() => resolve("timeout"), 500));
  return Promise.race([Promise.resolve(response).then((r) => r.text()), late]);
}

test("offline, opening the app serves the cached app shell", async () => {
  const worker = await installed();
  worker.network.mode = "offline";
  assert.equal(await body(worker, "/werdy/", "navigate"), "cached /werdy/index.html");
});

test("a network that never answers still opens the cached app shell", async () => {
  const worker = await installed();
  worker.network.mode = "hanging";
  assert.equal(await body(worker, "/werdy/", "navigate"), "cached /werdy/index.html");
});

test("the installed start page and query variants open without a network request", async () => {
  const worker = await installed();
  for (const path of ["/werdy/", "/werdy/?demo", "/werdy/?reminder=dhuhr", "/werdy/index.html"]) {
    assert.equal(await body(worker, path, "navigate"), "cached /werdy/index.html");
  }
  assert.equal(worker.network.requests ?? 0, 0);
});

test("a waiting update cannot supply the active worker's start page", async () => {
  const stores = new Map();
  const first = await installed("one", stores);
  const next = loadWorker("two", stores);
  await dispatch(next, "install");
  const cache = await next.caches.open("werdy-two");
  await cache.put("/werdy/index.html", new Response("updated shell"));
  assert.equal(await body(first, "/werdy/", "navigate"), "cached /werdy/index.html");
  await dispatch(next, "activate");
  assert.equal(await body(next, "/werdy/", "navigate"), "updated shell");
});

test("a separate document still opens its own page", async () => {
  const worker = await installed();
  assert.equal(await body(worker, "/werdy/privacy.html", "navigate"), `network ${ORIGIN}/werdy/privacy.html`);
});

test("install precaches with reload mode so HTTP disk cache cannot serve stale HTML", async () => {
  const worker = await installed("one");
  assert.equal(worker.caches.added.length, 2);
  for (const request of worker.caches.added) {
    assert.equal(request.cache, "reload");
  }
});

test("activate purges old werdy caches, leaves foreign caches alone and claims clients", async () => {
  const stores = new Map([
    ["werdy-old", new Map()],
    ["fonts-v1", new Map()],
    ["stray-cache", new Map()],
  ]);
  const worker = await installed("two", stores);
  assert.deepEqual([...stores.keys()].sort(), ["fonts-v1", "stray-cache", "werdy-two"]);
  assert.equal(worker.clients.claimed, 1);
});

test("a worker whose cache an older worker deleted while it waited refills it on activation", async () => {
  const stores = new Map();
  await installed("two", stores);
  const newer = loadWorker("three", stores);
  await dispatch(newer, "install");
  // The older worker activates after the newer one installed and purges it.
  stores.delete("werdy-three");
  await dispatch(newer, "activate");
  assert.ok(stores.has("werdy-three"));
  newer.network.mode = "offline";
  assert.equal(await body(newer, "/werdy/", "navigate"), "cached /werdy/index.html");
});

test("SKIP_WAITING message activates a waiting worker", async () => {
  const worker = loadWorker("two");
  await dispatch(worker, "install");
  assert.equal(worker.skippedWaiting, 0);
  await dispatch(worker, "message", { data: { type: "SKIP_WAITING" } });
  assert.equal(worker.skippedWaiting, 1);
});

async function reset(worker) {
  const replies = [];
  await dispatch(worker, "message", {
    data: { type: "PURGE_AND_RECACHE" },
    ports: [{ postMessage: (msg) => replies.push(structuredClone(msg)) }],
  });
  return replies;
}

test("PURGE_AND_RECACHE refreshes this release's cache with reload fetches", async () => {
  const stores = new Map();
  const worker = await installed("one", stores);
  const cache = await worker.caches.open("werdy-one");
  await cache.put("/werdy/index.html", new Response("corrupt shell"));
  worker.network.seen.length = 0;
  assert.deepEqual(await reset(worker), [{ ok: true }]);
  assert.deepEqual([...stores.keys()], ["werdy-one"]);
  assert.equal(worker.network.seen.length, 2);
  assert.ok(worker.network.seen.every((req) => req.cache === "reload"));
  worker.network.mode = "offline";
  assert.equal(await body(worker, "/werdy/", "navigate"), `network ${ORIGIN}/werdy/index.html`);
});

test("PURGE_AND_RECACHE leaves foreign caches and a newer release's cache alone", async () => {
  const stores = new Map();
  const worker = await installed("one", stores);
  stores.set("werdy-two", new Map([["https://example.test/werdy/index.html", new Response("filling")]]));
  stores.set("stray-cache", new Map());
  stores.set("fonts-v1", new Map());
  assert.deepEqual(await reset(worker), [{ ok: true }]);
  assert.deepEqual([...stores.keys()].sort(), ["fonts-v1", "stray-cache", "werdy-one", "werdy-two"]);
  assert.equal(stores.get("werdy-two").size, 1);
});

test("PURGE_AND_RECACHE keeps the existing cache if refresh fails offline", async () => {
  const stores = new Map();
  const worker = await installed("one", stores);
  worker.network.mode = "error";
  const replies = await reset(worker);
  assert.equal(replies.length, 1);
  assert.equal(replies[0].ok, false);
  assert.ok(stores.has("werdy-one"));
  worker.network.mode = "offline";
  assert.equal(await body(worker, "/werdy/", "navigate"), "cached /werdy/index.html");
});

test("PURGE_AND_RECACHE keeps the offline copy when a body breaks after good headers", async () => {
  const stores = new Map();
  const worker = await installed("one", stores);
  worker.network.mode = "broken-body";
  const replies = await reset(worker);
  assert.equal(replies.length, 1);
  assert.equal(replies[0].ok, false);
  assert.ok(stores.has("werdy-one"));
  worker.network.mode = "offline";
  assert.equal(await body(worker, "/werdy/", "navigate"), "cached /werdy/index.html");
  assert.equal(await body(worker, "/werdy/assets/app.wasm"), "cached /werdy/assets/app.wasm");
});

test("PURGE_AND_RECACHE restores the old files when a later write fails", async () => {
  const stores = new Map();
  const worker = await installed("one", stores, { failSecondPut: true });
  const replies = await reset(worker);
  assert.equal(replies[0].ok, false);
  worker.network.mode = "offline";
  // The first file was already rewritten with network text, then restored.
  assert.equal(await body(worker, "/werdy/", "navigate"), "cached /werdy/index.html");
  assert.equal(await body(worker, "/werdy/assets/app.wasm"), "cached /werdy/assets/app.wasm");
});

test("two overlapping resets run one at a time, so a failed one cannot undo a good one", async () => {
  const stores = new Map();
  const worker = await installed("one", stores, { failSecondPut: true });
  const [first, second] = await Promise.all([reset(worker), reset(worker)]);
  assert.equal(first[0].ok, false);
  assert.deepEqual(second, [{ ok: true }]);
  worker.network.mode = "offline";
  assert.equal(await body(worker, "/werdy/", "navigate"), `network ${ORIGIN}/werdy/index.html`);
  assert.equal(await body(worker, "/werdy/assets/app.wasm"), `network ${ORIGIN}/werdy/assets/app.wasm`);
});

test("PURGE_AND_RECACHE keeps the offline copy when the cache write is rejected", async () => {
  const stores = new Map();
  const worker = await installed("one", stores, { rejectPut: true });
  const replies = await reset(worker);
  assert.equal(replies.length, 1);
  assert.equal(replies[0].ok, false);
  assert.ok(stores.has("werdy-one"));
  worker.network.mode = "offline";
  assert.equal(await body(worker, "/werdy/", "navigate"), "cached /werdy/index.html");
});

test("push shows notification with renotify, sound, icon, and badge", async () => {
  const worker = await installed();
  await dispatch(worker, "push", {
    data: {
      json: () => ({
        notification: {
          title: "Dhuhr deeds",
          body: "Open today's sheet",
          navigate: "/werdy/?tab=today",
          tag: "dhuhr-2026-12-09",
        },
      }),
    },
  });
  assert.equal(worker.notifications.length, 1);
  assert.deepEqual(structuredClone(worker.notifications[0]), {
    title: "Dhuhr deeds",
    options: {
      body: "Open today's sheet",
      tag: "dhuhr-2026-12-09",
      renotify: true,
      silent: false,
      icon: "/werdy/icons/icon-192.png",
      badge: "/werdy/icons/icon-192.png",
      data: { url: `${ORIGIN}/werdy/?tab=today` },
    },
  });
});

test("push for each prayer at the app root stores the prayer and reminder url", async () => {
  const worker = await installed();
  const cases = [
    ["fajr", "fajr-2026-12-09", "/werdy/"],
    ["dhuhr", "dhuhr-2026-12-09", `${ORIGIN}/werdy/`],
    ["asr", "asr-A_1", "/werdy/"],
    ["maghrib", "maghrib-2026-12-09", `${ORIGIN}/werdy/`],
    ["isha", "isha-2026-12-09", "/werdy/"],
  ];
  for (const [prayer, tag, navigate] of cases) {
    const { options } = await pushNotification(worker, { tag, navigate });
    assert.equal(options.data.url, `${ORIGIN}/werdy/?reminder=${prayer}`, tag);
    assert.equal(options.data.prayer, prayer, tag);
  }
});

test("push keeps the normal target unless a prayer tag and the app root both match", async () => {
  const worker = await installed();
  const cases = [
    { tag: "fajr", navigate: "/werdy/" },
    { tag: "dhuhr-", navigate: "/werdy/" },
    { tag: "asr-2026/12/09", navigate: "/werdy/" },
    { tag: "sunrise-2026-12-09", navigate: "/werdy/" },
    { tag: "flag-123", navigate: "/werdy/" },
    { navigate: "/werdy/" },
    { tag: "isha-2026-12-09" },
    { tag: "isha-2026-12-09", navigate: "http://[::1" },
    { tag: "isha-2026-12-09", navigate: "https://evil.test/werdy/" },
    { tag: "isha-2026-12-09", navigate: "/other/" },
    { tag: "isha-2026-12-09", navigate: "/werdy/privacy.html", target: "/werdy/privacy.html" },
  ];
  for (const { tag, navigate, target = "/werdy/" } of cases) {
    const { options } = await pushNotification(worker, { tag, navigate });
    assert.equal(options.data.url, `${ORIGIN}${target}`, JSON.stringify({ tag, navigate }));
    assert.equal(options.data.prayer, undefined, JSON.stringify({ tag, navigate }));
  }
});

test("push without a tag omits renotify so browsers accept it", async () => {
  const worker = await installed();
  await dispatch(worker, "push", {
    data: {
      json: () => ({
        notification: {
          title: "Reminder",
          body: "Check in",
          navigate: "/werdy/",
        },
      }),
    },
  });
  assert.equal(worker.notifications.length, 1);
  assert.equal(worker.notifications[0].options.renotify, undefined);
  assert.equal(worker.notifications[0].options.tag, undefined);
  assert.equal(worker.notifications[0].options.silent, false);
  assert.equal(worker.notifications[0].options.icon, "/werdy/icons/icon-192.png");
  assert.equal(worker.notifications[0].options.badge, "/werdy/icons/icon-192.png");
});

// A release that ships the prayer pictures for two palettes and the badge.
const WITH_ART = [
  "/werdy/index.html",
  "/werdy/assets/app.wasm",
  "/werdy/icons/badge-96.png",
  ...["gold", "sky"].flatMap((palette) =>
    ["fajr", "dhuhr", "asr", "maghrib", "isha"].map((prayer) => `/werdy/notify/${palette}-${prayer}.png`)),
];

async function withLook(look) {
  const worker = await installed("one", undefined, undefined, WITH_ART);
  if (look !== undefined) {
    const cache = await worker.caches.open("werdy.look");
    await cache.put(`${ORIGIN}/werdy/look.json`, new Response(look));
  }
  return worker;
}

test("a prayer reminder shows the sky picture of the chosen palette and the bead badge", async () => {
  const worker = await withLook(JSON.stringify({ palette: "sky" }));
  for (const prayer of ["fajr", "dhuhr", "asr", "maghrib", "isha"]) {
    const { options } = await pushNotification(worker, { tag: `${prayer}-2026-12-12`, navigate: "/werdy/" });
    assert.equal(options.icon, `/werdy/notify/sky-${prayer}.png`, prayer);
    assert.equal(options.badge, "/werdy/icons/badge-96.png", prayer);
  }
});

test("a prayer reminder falls back to the default palette's picture", async () => {
  const looks = [
    undefined,
    "not json",
    JSON.stringify({}),
    JSON.stringify({ palette: "../icons/icon-512" }),
    JSON.stringify({ palette: "rose" }),
  ];
  for (const look of looks) {
    const worker = await withLook(look);
    const { options } = await pushNotification(worker, { tag: "isha-2026-12-12", navigate: "/werdy/" });
    assert.equal(options.icon, "/werdy/notify/gold-isha.png", String(look));
  }
});

test("a reminder that is not for a prayer keeps the app icon", async () => {
  const worker = await withLook(JSON.stringify({ palette: "sky" }));
  for (const tag of ["streak-2026-12-12", "sunrise-2026-12-12", undefined]) {
    const { options } = await pushNotification(worker, { tag, navigate: "/werdy/" });
    assert.equal(options.icon, "/werdy/icons/icon-192.png", String(tag));
    assert.equal(options.badge, "/werdy/icons/badge-96.png", String(tag));
  }
});

test("a new release keeps the saved look", async () => {
  const stores = new Map();
  const first = await installed("one", stores, undefined, WITH_ART);
  await (await first.caches.open("werdy.look"))
    .put(`${ORIGIN}/werdy/look.json`, new Response(JSON.stringify({ palette: "sky" })));
  const second = await installed("two", stores, undefined, WITH_ART);
  assert.ok(stores.has("werdy.look"));
  const { options } = await pushNotification(second, { tag: "asr-2026-12-12", navigate: "/werdy/" });
  assert.equal(options.icon, "/werdy/notify/sky-asr.png");
});

test("push with malformed or missing payload still shows a fallback notification for iOS", async () => {
  const cases = [
    { data: { json: () => { throw new Error("bad json"); } } },
    { data: { json: () => ({}) } },
    {},
  ];
  for (const event of cases) {
    const worker = await installed();
    await dispatch(worker, "push", event);
    assert.equal(worker.notifications.length, 1);
    assert.deepEqual(structuredClone(worker.notifications[0]), {
      title: "werdy",
      options: {
        body: "",
        icon: "/werdy/icons/icon-192.png",
        badge: "/werdy/icons/icon-192.png",
      },
    });
  }
});

test("prayer notification click opens the reminder url when no app window exists", async () => {
  const worker = await installed();
  const { options } = await pushNotification(worker, {
    tag: "fajr-2026-12-09",
    navigate: "/werdy/",
  });
  let closed = false;
  await dispatch(worker, "notificationclick", {
    notification: {
      data: options.data,
      close: () => { closed = true; },
    },
  });
  assert.equal(closed, true);
  assert.deepEqual(worker.clients.opened, [`${ORIGIN}/werdy/?reminder=fajr`]);
});

test("prayer notification click posts the prayer to an open window before focusing", async () => {
  const worker = await installed();
  const { options } = await pushNotification(worker, {
    tag: "asr-2026-12-09",
    navigate: `${ORIGIN}/werdy/`,
  });
  const steps = [];
  const client = {
    url: `${ORIGIN}/werdy/`,
    navigate: async () => { steps.push("navigate"); return client; },
    postMessage: (message) => { steps.push(structuredClone(message)); },
    focus: async () => {
      steps.push("focus");
    },
  };
  worker.clients.windows = [client];
  await dispatch(worker, "notificationclick", {
    notification: {
      data: options.data,
      close: () => {},
    },
  });
  assert.deepEqual(steps, [{ type: "OPEN_PRAYER", prayer: "asr" }, "focus"]);
  assert.deepEqual(worker.clients.opened, []);
});

test("prayer notification click moves an open demo window to the real app", async () => {
  const worker = await installed();
  const { options } = await pushNotification(worker, {
    tag: "asr-2026-12-09",
    navigate: `${ORIGIN}/werdy/`,
  });
  const steps = [];
  const client = {
    url: `${ORIGIN}/werdy/?demo`,
    navigate: async (url) => { steps.push(`navigate:${url}`); return client; },
    postMessage: (message) => { steps.push(message); },
    focus: async () => { steps.push("focus"); },
  };
  worker.clients.windows = [client];
  await dispatch(worker, "notificationclick", {
    notification: { data: options.data, close: () => {} },
  });
  assert.deepEqual(steps, [`navigate:${ORIGIN}/werdy/?reminder=asr`, "focus"]);
});

test("prayer notification click prefers the app window over another page in the folder", async () => {
  const worker = await installed();
  const { options } = await pushNotification(worker, {
    tag: "asr-2026-12-09",
    navigate: `${ORIGIN}/werdy/`,
  });
  const steps = [];
  const privacy = {
    url: `${ORIGIN}/werdy/privacy.html`,
    navigate: async () => { steps.push("privacy:navigate"); return privacy; },
    postMessage: () => { steps.push("privacy:post"); },
    focus: async () => { steps.push("privacy:focus"); },
  };
  const app = {
    url: `${ORIGIN}/werdy/`,
    postMessage: (message) => { steps.push(structuredClone(message)); },
    focus: async () => { steps.push("app:focus"); },
  };
  worker.clients.windows = [privacy, app];
  await dispatch(worker, "notificationclick", {
    notification: { data: options.data, close: () => {} },
  });
  assert.deepEqual(steps, [{ type: "OPEN_PRAYER", prayer: "asr" }, "app:focus"]);
});

test("prayer notification click navigates a non app page when no app window is open", async () => {
  const worker = await installed();
  const { options } = await pushNotification(worker, {
    tag: "asr-2026-12-09",
    navigate: `${ORIGIN}/werdy/`,
  });
  const steps = [];
  const privacy = {
    url: `${ORIGIN}/werdy/delete-account.html`,
    navigate: async (url) => { steps.push(`navigate:${url}`); return privacy; },
    postMessage: () => { steps.push("post"); },
    focus: async () => { steps.push("focus"); },
  };
  worker.clients.windows = [privacy];
  await dispatch(worker, "notificationclick", {
    notification: { data: options.data, close: () => {} },
  });
  assert.deepEqual(steps, [`navigate:${ORIGIN}/werdy/?reminder=asr`, "focus"]);
});

test("prayer notification click focuses an open window when postMessage is absent", async () => {
  const worker = await installed();
  const { options } = await pushNotification(worker, {
    tag: "isha-2026-12-09",
    navigate: "/werdy/",
  });
  const steps = [];
  worker.clients.windows = [{
    url: `${ORIGIN}/werdy/`,
    navigate: async () => { steps.push("navigate"); },
    focus: async () => { steps.push("focus"); },
  }];
  await dispatch(worker, "notificationclick", {
    notification: { data: options.data, close: () => {} },
  });
  assert.deepEqual(steps, ["focus"]);
  assert.deepEqual(worker.clients.opened, []);
});

test("nonprayer notification click still navigates before focusing an open window", async () => {
  const worker = await installed();
  const steps = [];
  const target = `${ORIGIN}/werdy/?tab=stats`;
  worker.clients.windows = [{
    url: `${ORIGIN}/werdy/`,
    navigate: async (url) => { steps.push(url); },
    postMessage: () => { steps.push("postMessage"); },
    focus: async () => { steps.push("focus"); },
  }];
  await dispatch(worker, "notificationclick", {
    notification: { data: { url: target, prayer: "sunrise" }, close: () => {} },
  });
  assert.deepEqual(steps, [target, "focus"]);
  assert.deepEqual(worker.clients.opened, []);
});

test("notification click focuses an open window without navigating when url matches or navigate is absent", async () => {
  const worker = await installed();
  const steps = [];
  worker.clients.windows = [{
    url: `${ORIGIN}/werdy/`,
    navigate: async () => { steps.push("navigate"); },
    focus: async () => { steps.push("focus-same"); },
  }];
  await dispatch(worker, "notificationclick", {
    notification: {
      data: { url: "/werdy/" },
      close: () => {},
    },
  });
  assert.deepEqual(steps, ["focus-same"]);

  worker.clients.windows = [{
    url: `${ORIGIN}/werdy/`,
    focus: async () => { steps.push("focus-no-nav"); },
  }];
  await dispatch(worker, "notificationclick", {
    notification: {
      data: { url: "/werdy/?tab=stats" },
      close: () => {},
    },
  });
  assert.deepEqual(steps, ["focus-same", "focus-no-nav"]);
});

test("notification click falls back to app root for cross origin or out of scope urls", async () => {
  const badUrls = [
    "https://evil.test/werdy/",
    "//evil.test/werdy/",
    "javascript:alert(1)",
    "/other/",
    "/werdy-other/",
    "/werdy/../secret",
    "http://[::1",
    "",
    undefined,
  ];
  for (const badUrl of badUrls) {
    const worker = await installed();
    await dispatch(worker, "notificationclick", {
      notification: {
        data: { url: badUrl },
        close: () => {},
      },
    });
    assert.deepEqual(worker.clients.opened, [`${ORIGIN}/werdy/`], `rejected ${String(badUrl)}`);
  }
});

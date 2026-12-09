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
const FONT_CSS = "https://fonts.googleapis.com/css2?family=Plex";

function fakeCaches(stores = new Map(), { rejectPut = false } = {}) {
  const key = (request) => new URL(typeof request === "string" ? request : request.url, ORIGIN).href;
  const open = async (name) => {
    if (!stores.has(name)) stores.set(name, new Map());
    const entries = stores.get(name);
    return {
      match: async (request) => entries.get(key(request))?.clone(),
      put: async (request, response) => {
        if (rejectPut) throw new Error("cache write failed");
        entries.set(key(request), response);
      },
      addAll: async (urls) => {
        for (const url of urls) entries.set(key(url), new Response(`cached ${url}`));
      },
    };
  };
  return {
    stores,
    open,
    keys: async () => [...stores.keys()],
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

function loadWorker(version, stores, cacheOptions) {
  const handlers = {};
  const network = { mode: "online" };
  const caches = fakeCaches(stores, cacheOptions);
  const fetch = (request) => {
    network.requests = (network.requests ?? 0) + 1;
    if (network.mode === "offline") return Promise.reject(new TypeError("Load failed"));
    if (network.mode === "hanging") return new Promise(() => {});
    return Promise.resolve(new Response(`network ${request.url ?? request}`));
  };
  const notifications = [];
  const clientsState = { windows: [], opened: [] };
  const self = {
    location: new URL(ORIGIN),
    addEventListener: (type, handler) => { handlers[type] = handler; },
    registration: {
      showNotification: async (title, options) => { notifications.push({ title, options }); },
    },
  };
  const clients = {
    matchAll: async () => clientsState.windows,
    openWindow: async (url) => {
      clientsState.opened.push(url);
      return { url };
    },
  };
  const source = readFileSync(templatePath, "utf8")
    .replace("__VERSION__", version)
    .replace("__PRECACHE__", JSON.stringify(["/werdy/index.html", "/werdy/assets/app.wasm"]))
    .replace(/NETWORK_TIMEOUT_MS = \d+/, "NETWORK_TIMEOUT_MS = 20");
  vm.runInNewContext(source, {
    self, caches, fetch, URL, Response, Promise, Error, TypeError, setTimeout, clearTimeout,
    clients,
  });
  return { handlers, network, caches, notifications, clients: clientsState };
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

async function installed(version = "one", stores = undefined, cacheOptions) {
  const worker = loadWorker(version, stores, cacheOptions);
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
  for (const path of ["/werdy/", "/werdy/?demo", "/werdy/index.html"]) {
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

test("the font stylesheet seen online is served offline", async () => {
  const worker = await installed();
  assert.equal(await body(worker, FONT_CSS), `network ${FONT_CSS}`);
  worker.network.mode = "offline";
  assert.equal(await body(worker, FONT_CSS), `network ${FONT_CSS}`);
});

test("a failed cache write still serves the font from the network on a cache miss", async () => {
  const worker = await installed("one", undefined, { rejectPut: true });
  assert.equal(await body(worker, FONT_CSS), `network ${FONT_CSS}`);
});

test("cached fonts survive an app update and the old app cache goes", async () => {
  const stores = new Map();
  const first = await installed("one", stores);
  await body(first, FONT_CSS);
  const next = await installed("two", stores);
  next.network.mode = "offline";
  assert.equal(await body(next, FONT_CSS), `network ${FONT_CSS}`);
  assert.ok(!stores.has("werdy-one"));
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
      data: { url: "/werdy/?tab=today" },
    },
  });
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

test("notification click opens the target url when no app window exists", async () => {
  const worker = await installed();
  let closed = false;
  await dispatch(worker, "notificationclick", {
    notification: {
      data: { url: "/werdy/?reminder=fajr" },
      close: () => { closed = true; },
    },
  });
  assert.equal(closed, true);
  assert.deepEqual(worker.clients.opened, [`${ORIGIN}/werdy/?reminder=fajr`]);
});

test("notification click navigates an open window before focusing when urls differ", async () => {
  const worker = await installed();
  const steps = [];
  const client = {
    url: `${ORIGIN}/werdy/`,
    navigate: async (url) => {
      steps.push(`navigate:${url}`);
      return client;
    },
    focus: async () => {
      steps.push("focus");
    },
  };
  worker.clients.windows = [client];
  await dispatch(worker, "notificationclick", {
    notification: {
      data: { url: `${ORIGIN}/werdy/?reminder=asr` },
      close: () => {},
    },
  });
  assert.deepEqual(steps, [`navigate:${ORIGIN}/werdy/?reminder=asr`, "focus"]);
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

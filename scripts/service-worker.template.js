const CACHE_PREFIX = "werdy-";
const CACHE_NAME = CACHE_PREFIX + "__VERSION__";
const APP_ROOT = "/werdy/";
const PRECACHE = __PRECACHE__;
const PRAYER_NAMES = new Set(["fajr", "dhuhr", "asr", "maghrib", "isha"]);
// The app writes the chosen palette here (ui::remember_look_script). The name
// does not start with CACHE_PREFIX, so a new release never purges it.
const LOOK_CACHE = "werdy.look";
const DEFAULT_PALETTE = "gold";
const APP_ICON = APP_ROOT + "icons/icon-192.png";
// A weak signal can keep a request open for a minute. After this long the
// cached app opens instead.
const NETWORK_TIMEOUT_MS = 3000;
// Resets from two tabs must not overlap: a failed one restores old files.
let resetQueue = Promise.resolve();

function precacheRequest(url) {
  // GitHub Pages serves Cache-Control: max-age=600. Bypass the browser HTTP
  // cache so an update never precaches stale HTML into a new release cache.
  return typeof Request === "function" ? new Request(url, { cache: "reload" }) : url;
}

async function purgeOldCaches() {
  const names = await caches.keys();
  await Promise.all(
    names
      .filter((name) => name.startsWith(CACHE_PREFIX) && name !== CACHE_NAME)
      .map((name) => caches.delete(name))
  );
}

async function refillIfMissing() {
  // An older worker that activates after this one installed purges this
  // release's cache. Fill it again, and never let a weak signal block activation.
  try {
    if (await caches.has(CACHE_NAME)) return;
    const cache = await caches.open(CACHE_NAME);
    await cache.addAll(PRECACHE.map(precacheRequest));
  } catch (_error) {
    // The app then loads from the network until the next release installs.
  }
}

async function purgeAndRecache() {
  // Read every body before writing so a dropped signal leaves the offline copy intact.
  const entries = await Promise.all(
    PRECACHE.map(async (url) => {
      const response = await fetch(precacheRequest(url));
      if (!response || !response.ok) {
        throw new Error(`failed to refresh ${url}`);
      }
      const body = await response.arrayBuffer();
      const refreshed = new Response(response.body === null ? null : body, {
        status: response.status,
        statusText: response.statusText,
        headers: response.headers,
      });
      return [url, refreshed];
    })
  );
  await replaceCacheEntries(await caches.open(CACHE_NAME), entries);
}

async function replaceCacheEntries(cache, entries) {
  const previous = await Promise.all(entries.map(async ([url]) => [url, await cache.match(url)]));
  let written = 0;
  try {
    for (const [url, response] of entries) {
      await cache.put(url, response);
      written += 1;
    }
  } catch (error) {
    const restored = await Promise.allSettled(previous.slice(0, written).map(async ([url, response]) => {
      if (response) await cache.put(url, response);
    }));
    const failedRestore = restored.find(({ status }) => status === "rejected");
    if (failedRestore) {
      throw new Error(`${error}. Failed to restore offline files: ${failedRestore.reason}`);
    }
    throw error;
  }
}

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(CACHE_NAME).then((cache) => cache.addAll(PRECACHE.map(precacheRequest)))
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    refillIfMissing().then(purgeOldCaches).then(() => (
      typeof clients?.claim === "function" ? clients.claim() : undefined
    ))
  );
});

self.addEventListener("message", (event) => {
  const type = event.data?.type;
  if (type === "SKIP_WAITING") {
    if (typeof self.skipWaiting === "function") {
      event.waitUntil(self.skipWaiting());
    }
    return;
  }
  if (type === "PURGE_AND_RECACHE") {
    const reply = event.ports?.[0];
    const run = resetQueue.then(purgeAndRecache);
    resetQueue = run.catch(() => {});
    event.waitUntil(
      run
        .then(() => reply?.postMessage({ ok: true }))
        .catch((error) => reply?.postMessage({ ok: false, error: String(error) }))
    );
  }
});

self.addEventListener("fetch", (event) => {
  const request = event.request;
  const url = new URL(request.url);
  if (request.method !== "GET") {
    return;
  }
  if (url.origin !== self.location.origin || !url.pathname.startsWith(APP_ROOT)) {
    return;
  }

  // Open the start page from the same release as the installed bundle.
  // The browser activates the next worker after its full precache succeeds.
  if (request.mode === "navigate" &&
      (url.pathname === APP_ROOT || url.pathname === APP_ROOT + "index.html")) {
    event.respondWith(
      caches.open(CACHE_NAME)
        .then((cache) => cache.match(APP_ROOT + "index.html"))
        .catch(() => undefined)
        .then((cached) => cached || fetch(request))
    );
    return;
  }

  if (request.mode === "navigate") {
    event.respondWith(
      withTimeout(fetch(request), NETWORK_TIMEOUT_MS)
        .catch(() => caches.open(CACHE_NAME).then((cache) => cache.match(APP_ROOT + "index.html")))
        .then((response) => response || fetch(request))
    );
    return;
  }

  event.respondWith(
    caches.open(CACHE_NAME)
      .then((cache) => cache.match(request))
      .catch(() => undefined)
      .then((cached) => cached || fetch(request))
  );
});

function withTimeout(promise, milliseconds) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error("network timeout")), milliseconds);
    promise.then(
      (value) => { clearTimeout(timer); resolve(value); },
      (error) => { clearTimeout(timer); reject(error); }
    );
  });
}

function resolveNotificationUrl(rawUrl, origin = self.location.origin) {
  const fallback = new URL(APP_ROOT, origin).href;
  if (typeof rawUrl !== "string" || !rawUrl) return fallback;
  try {
    const parsed = new URL(rawUrl, origin);
    if (parsed.origin === origin && parsed.pathname.startsWith(APP_ROOT)) {
      return parsed.href;
    }
  } catch (_error) {
    return fallback;
  }
  return fallback;
}

function resolvePushNotificationData(navigate, tag, origin) {
  const appRootUrl = new URL(APP_ROOT, origin).href;
  if ((navigate === APP_ROOT || navigate === appRootUrl) && typeof tag === "string") {
    const prayer = /^([a-z]+)-[A-Za-z0-9_-]+$/.exec(tag)?.[1];
    if (PRAYER_NAMES.has(prayer)) return { url: `${appRootUrl}?reminder=${prayer}`, prayer };
  }
  return { url: resolveNotificationUrl(navigate, origin) };
}

function lookUrl() {
  return new URL("look.json", self.registration?.scope ?? new URL(APP_ROOT, self.location.origin)).href;
}

async function chosenPalette() {
  try {
    const cache = await caches.open(LOOK_CACHE);
    const saved = await (await cache.match(lookUrl()))?.json();
    if (typeof saved?.palette === "string" && /^[a-z]+$/.test(saved.palette)) return saved.palette;
  } catch (_error) {
    // No saved look yet, or an unreadable one: use the default palette.
  }
  return DEFAULT_PALETTE;
}

// Only files this release ships are named, so a palette without pictures, or
// a build without them, falls back to the app icon instead of a broken image.
const shipped = (path) => (PRECACHE.includes(path) ? path : undefined);

// A prayer reminder shows the sky at that hour in the chosen palette; the
// badge is the one colour bead ring, since Android draws only its shape.
async function notificationArt(prayer) {
  const badge = shipped(APP_ROOT + "icons/badge-96.png") ?? APP_ICON;
  if (!PRAYER_NAMES.has(prayer)) return { icon: APP_ICON, badge };
  const palette = await chosenPalette();
  const icon = shipped(`${APP_ROOT}notify/${palette}-${prayer}.png`) ??
    shipped(`${APP_ROOT}notify/${DEFAULT_PALETTE}-${prayer}.png`) ??
    APP_ICON;
  return { icon, badge };
}

self.addEventListener("push", (event) => {
  const showFallback = () => event.waitUntil(
    self.registration.showNotification("werdy", {
      body: "",
      icon: APP_ICON,
      badge: APP_ICON,
    })
  );
  let payload;
  try {
    payload = event.data?.json();
  } catch (_error) {
    showFallback();
    return;
  }
  if (!payload?.notification || typeof payload.notification !== "object") {
    showFallback();
    return;
  }
  const { title, body, navigate, tag } = payload.notification;
  const safeTitle = typeof title === "string" && title.trim().length > 0 ? title : "werdy";
  const safeBody = typeof body === "string" ? body : "";
  const data = resolvePushNotificationData(navigate, tag, self.location.origin);
  const prayer = typeof tag === "string" ? /^([a-z]+)-[A-Za-z0-9_-]+$/.exec(tag)?.[1] : undefined;
  event.waitUntil((async () => {
    const { icon, badge } = await notificationArt(prayer);
    const options = { body: safeBody, silent: false, icon, badge, data };
    if (typeof tag === "string" && tag.length > 0) {
      options.tag = tag;
      options.renotify = true;
    }
    await self.registration.showNotification(safeTitle, options);
  })());
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  const { url, prayer } = event.notification.data ?? {};
  const targetUrl = resolveNotificationUrl(url);
  event.waitUntil((async () => {
    const windows = await clients.matchAll({ type: "window", includeUncontrolled: true });
    const underRoot = (client) => {
      try {
        const url = new URL(client.url);
        return url.origin === self.location.origin && url.pathname.startsWith(APP_ROOT);
      } catch (_error) {
        return false;
      }
    };
    // The app page itself, as opposed to privacy.html or delete-account.html,
    // which share the folder but cannot read an OPEN_PRAYER message.
    const isAppPage = (client) => {
      try {
        const path = new URL(client.url).pathname;
        return path === APP_ROOT || path === APP_ROOT + "index.html";
      } catch (_error) {
        return false;
      }
    };
    const open = windows.find((client) => underRoot(client) && isAppPage(client))
      ?? windows.find(underRoot);
    if (open) {
      // A demo window leaves the demo: a reminder is about real data.
      let inDemo = false;
      try { inDemo = new URL(open.url).searchParams.has("demo"); } catch (_error) { inDemo = false; }
      if (PRAYER_NAMES.has(prayer) && !inDemo && isAppPage(open)) {
        if (typeof open.postMessage === "function") {
          open.postMessage({ type: "OPEN_PRAYER", prayer });
        }
        return open.focus();
      }
      let target = open;
      if (open.url !== targetUrl && typeof open.navigate === "function") {
        try {
          target = (await open.navigate(targetUrl)) || open;
        } catch (_error) {
          target = open;
        }
      }
      return target.focus();
    }
    return clients.openWindow(targetUrl);
  })());
});

self.addEventListener("pushsubscriptionchange", (_event) => {
  // The next app open repairs the subscription with the owner's session.
});

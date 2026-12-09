const CACHE_NAME = "werdy-__VERSION__";
const APP_ROOT = "/werdy/";
const PRECACHE = __PRECACHE__;
// Fonts come from Google, so they cannot be in PRECACHE. They are cached on
// first use, under a name that survives app updates.
const FONT_CACHE = "fonts-v1";
const FONT_ORIGINS = ["https://fonts.googleapis.com", "https://fonts.gstatic.com"];
// A weak signal can keep a request open for a minute. After this long the
// cached app opens instead.
const NETWORK_TIMEOUT_MS = 3000;

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(CACHE_NAME).then((cache) => cache.addAll(PRECACHE))
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches.keys()
      .then((names) => Promise.all(names
        .filter((name) => name.startsWith("werdy-") && name !== CACHE_NAME)
        .map((name) => caches.delete(name))))
  );
});

self.addEventListener("fetch", (event) => {
  const request = event.request;
  const url = new URL(request.url);
  if (request.method !== "GET") {
    return;
  }
  if (FONT_ORIGINS.includes(url.origin)) {
    event.respondWith(fontResponse(request));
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
        .catch(() => caches.match(APP_ROOT + "index.html"))
        .then((response) => response || fetch(request))
    );
    return;
  }

  event.respondWith(
    caches.match(request).then((cached) => cached || fetch(request))
  );
});

// Serves the cached font at once and refreshes it in the background.
async function fontResponse(request) {
  const cache = await caches.open(FONT_CACHE);
  const cached = await cache.match(request);
  const fresh = fetch(request).then(async (response) => {
    if (response.ok || response.type === "opaque") {
      await cache.put(request, response.clone()).catch(() => {});
    }
    return response;
  });
  if (cached) {
    fresh.catch(() => {});
    return cached;
  }
  return fresh;
}

function withTimeout(promise, milliseconds) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error("network timeout")), milliseconds);
    promise.then(
      (value) => { clearTimeout(timer); resolve(value); },
      (error) => { clearTimeout(timer); reject(error); }
    );
  });
}

function resolveNotificationUrl(rawUrl) {
  const fallback = new URL(APP_ROOT, self.location.origin).href;
  if (typeof rawUrl !== "string" || !rawUrl) return fallback;
  try {
    const parsed = new URL(rawUrl, self.location.origin);
    if (parsed.origin === self.location.origin && parsed.pathname.startsWith(APP_ROOT)) {
      return parsed.href;
    }
  } catch (_error) {
    return fallback;
  }
  return fallback;
}

self.addEventListener("push", (event) => {
  const showFallback = () => event.waitUntil(
    self.registration.showNotification("werdy", {
      body: "",
      icon: APP_ROOT + "icons/icon-192.png",
      badge: APP_ROOT + "icons/icon-192.png",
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
  const options = {
    body: safeBody,
    silent: false,
    icon: APP_ROOT + "icons/icon-192.png",
    badge: APP_ROOT + "icons/icon-192.png",
    data: { url: navigate },
  };
  if (typeof tag === "string" && tag.length > 0) {
    options.tag = tag;
    options.renotify = true;
  }
  event.waitUntil(self.registration.showNotification(safeTitle, options));
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  const targetUrl = resolveNotificationUrl(event.notification.data?.url);
  event.waitUntil((async () => {
    const windows = await clients.matchAll({ type: "window", includeUncontrolled: true });
    const open = windows.find((client) => {
      try {
        const url = new URL(client.url);
        return url.origin === self.location.origin && url.pathname.startsWith(APP_ROOT);
      } catch (_error) {
        return false;
      }
    });
    if (open) {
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

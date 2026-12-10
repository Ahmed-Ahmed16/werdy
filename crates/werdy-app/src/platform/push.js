const hasNotification = "Notification" in window;
const supported = "serviceWorker" in navigator && "PushManager" in window && hasNotification;
const ios = /iPhone|iPad|iPod/.test(navigator.userAgent)
    || (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1);
const standalone = matchMedia("(display-mode: standalone)").matches || navigator.standalone === true;
if (operation === "status") {
    const permission = hasNotification ? Notification.permission ?? "default" : "default";
    return { supported, ios, standalone, permission };
}
if (!supported) return operation === "unsubscribe" ? true : null;
if (operation === "subscribe" && await Notification.requestPermission() !== "granted") return null;
if (operation === "resubscribe" && Notification.permission !== "granted") return null;
const subscribing = operation === "subscribe" || operation === "resubscribe";

let timer;
let registration;
let timedOut = false;
let startedSubscribe = false;
const timeoutError = new Error("push operation timed out after 10 seconds");
const keysMatch = (existingKey, expected) => {
    if (!existingKey) return false;
    let bytes;
    if (ArrayBuffer.isView(existingKey)) {
        bytes = new Uint8Array(existingKey.buffer, existingKey.byteOffset, existingKey.byteLength);
    } else if (typeof existingKey.byteLength === "number") {
        bytes = new Uint8Array(existingKey);
    } else {
        return false;
    }
    if (bytes.length !== expected.length) return false;
    for (let index = 0; index < bytes.length; index++) {
        if (bytes[index] !== expected[index]) return false;
    }
    return true;
};
try {
    return await Promise.race([
        (async () => {
            if (subscribing) {
                const base64 = key.replace(/-/g, "+").replace(/_/g, "/");
                const raw = atob(base64.padEnd(Math.ceil(base64.length / 4) * 4, "="));
                const applicationServerKey = Uint8Array.from(raw, character => character.charCodeAt(0));
                registration = await navigator.serviceWorker.ready;
                if (timedOut) return null;
                const existing = await registration.pushManager.getSubscription?.();
                if (timedOut) return null;
                const existingKey = existing?.options?.applicationServerKey;
                let subscription;
                // Reuse existing subscriptions when the browser omits the key so shared features keep their endpoint.
                if (existing && (!existingKey || keysMatch(existingKey, applicationServerKey))) {
                    subscription = existing;
                } else {
                    if (existing) {
                        await existing.unsubscribe();
                        if (timedOut) return null;
                    }
                    startedSubscribe = true;
                    subscription = await registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey });
                    if (timedOut) {
                        await subscription.unsubscribe();
                        return null;
                    }
                }
                const json = subscription.toJSON();
                return { endpoint: json.endpoint, p256dh: json.keys.p256dh, auth: json.keys.auth };
            }
            registration = await navigator.serviceWorker.getRegistration("/werdy/");
            if (!registration) return operation === "unsubscribe" ? true : null;
            const subscription = await registration.pushManager.getSubscription();
            if (operation === "unsubscribe") {
                if (subscription) await subscription.unsubscribe();
                return true;
            }
            if (!subscription) return null;
            const json = subscription.toJSON();
            return { endpoint: json.endpoint, p256dh: json.keys.p256dh, auth: json.keys.auth };
        })(),
        new Promise((_, reject) => {
            timer = setTimeout(() => {
                timedOut = true;
                reject(timeoutError);
            }, 10_000);
        })
    ]);
} catch (error) {
    if (subscribing && startedSubscribe && error === timeoutError && registration) {
        const subscription = await registration.pushManager.getSubscription?.();
        if (subscription) await subscription.unsubscribe();
    }
    throw error;
} finally {
    clearTimeout(timer);
}

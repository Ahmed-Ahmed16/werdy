const UPDATE_THROTTLE_MS = 60_000;
const INSTALL_TIMEOUT_MS = 10_000;
const RESET_TIMEOUT_MS = 15_000;

async function getRegistration() {
    if (!("serviceWorker" in navigator)) return null;
    if (window.werdySwRegistration) {
        try {
            const reg = await window.werdySwRegistration;
            if (reg) return reg;
        } catch (_) {}
    }
    try {
        return (await navigator.serviceWorker.getRegistration("/werdy/")) || null;
    } catch (_) {
        return null;
    }
}

function getState() {
    if (!window.__werdyUpdate) {
        window.__werdyUpdate = {
            attached: false,
            hadController: Boolean(navigator.serviceWorker?.controller),
            reloadRequested: false,
            reloading: false,
            takenOver: false,
            ready: false,
            lastCheckAt: 0,
            registration: null,
        };
    }
    return window.__werdyUpdate;
}

function markReady(state) {
    if (state.ready) return;
    state.ready = true;
    window.werdyUpdateReady = true;
    window.dispatchEvent(new Event("werdyupdate"));
}

function reloadOnce(state) {
    if (state.reloading) return;
    state.reloading = true;
    location.reload();
}

function activateWaiting(state, worker) {
    if (state.reloadRequested || state.reloading) return;
    const hadController = state.hadController;
    state.hadController = true;
    state.reloadRequested = true;
    try {
        worker.postMessage({ type: "SKIP_WAITING" });
    } catch (error) {
        state.hadController = hadController;
        state.reloadRequested = false;
        throw error;
    }
}

function watchWorker(state, worker) {
    if (!worker || worker.__werdyWatched) return;
    worker.__werdyWatched = true;
    const onState = () => {
        if (worker.state === "installed" && navigator.serviceWorker?.controller) {
            markReady(state);
        }
    };
    onState();
    worker.addEventListener("statechange", onState);
}

function maybeCheck(state) {
    if (!state.registration || navigator.onLine === false) return;
    const now = Date.now();
    if (now - state.lastCheckAt < UPDATE_THROTTLE_MS) return;
    state.lastCheckAt = now;
    try {
        Promise.resolve(state.registration.update()).catch(() => {});
    } catch (_) {}
}

function attach(state, registration) {
    state.registration = registration;
    if (state.attached) return;
    state.attached = true;
    if (registration.waiting && navigator.serviceWorker?.controller) {
        markReady(state);
    }
    watchWorker(state, registration.installing);
    registration.addEventListener("updatefound", () => {
        watchWorker(state, registration.installing);
    });
    navigator.serviceWorker.addEventListener("controllerchange", () => {
        if (!state.hadController) {
            state.hadController = true;
            return;
        }
        if (state.reloadRequested) {
            reloadOnce(state);
        } else if (!state.reloading) {
            state.takenOver = true;
            state.ready = false;
            markReady(state);
        }
    });
    document.addEventListener("visibilitychange", () => {
        if (document.visibilityState === "visible") maybeCheck(state);
    });
    window.addEventListener("online", () => maybeCheck(state));
}

function isInstalling(worker) {
    return worker?.state === "parsed" || worker?.state === "installing";
}

async function waitForInstall(registration) {
    const worker = registration.installing;
    if (isInstalling(worker)) {
        await new Promise((resolve) => {
            const finish = () => {
                clearTimeout(timer);
                worker.removeEventListener("statechange", onState);
                resolve();
            };
            const onState = () => {
                if (!isInstalling(worker)) finish();
            };
            const timer = setTimeout(finish, INSTALL_TIMEOUT_MS);
            worker.addEventListener("statechange", onState);
        });
    }
    return isInstalling(registration.installing) ? "installing" : null;
}

function sendWithReply(worker, message) {
    return new Promise((resolve) => {
        if (!worker || typeof MessageChannel !== "function") {
            resolve({ ok: false });
            return;
        }
        const channel = new MessageChannel();
        let settled = false;
        const finish = (reply) => {
            if (settled) return;
            settled = true;
            clearTimeout(timer);
            resolve(reply);
        };
        const timer = setTimeout(() => finish({ ok: false }), RESET_TIMEOUT_MS);
        channel.port1.onmessage = (event) => finish(event.data || { ok: false });
        try {
            worker.postMessage(message, [channel.port2]);
        } catch (_) {
            finish({ ok: false });
        }
    });
}

if (operation === "wait") {
    if (!window.werdyUpdateReady) {
        await new Promise((resolve) => {
            window.addEventListener("werdyupdate", resolve, { once: true });
        });
    }
    window.werdyUpdateReady = false;
    return true;
}

const registration = await getRegistration();
const state = getState();
if (registration) attach(state, registration);

if (operation === "init") {
    return { supported: Boolean(registration), ready: state.ready };
}

if (operation === "apply") {
    if (!registration?.waiting) {
        if (!state.takenOver) return false;
        reloadOnce(state);
        return true;
    }
    activateWaiting(state, registration.waiting);
    return true;
}

if (operation === "check") {
    if (navigator.onLine === false) return "offline";
    if (!registration) return "unsupported";
    try {
        state.lastCheckAt = Date.now();
        await registration.update();
        const installStatus = await waitForInstall(registration);
        if (installStatus) return installStatus;
        if (registration.waiting) {
            markReady(state);
            return "ready";
        }
        return "up-to-date";
    } catch (_) {
        return "error";
    }
}

if (operation === "reset") {
    if (navigator.onLine === false) return "offline";
    if (!registration) return "unsupported";
    try {
        state.lastCheckAt = Date.now();
        await registration.update();
        const installStatus = await waitForInstall(registration);
        if (installStatus) return installStatus;
        if (registration.waiting) {
            activateWaiting(state, registration.waiting);
            return "reloading";
        }
        const active = registration.active || navigator.serviceWorker.controller;
        const reply = await sendWithReply(active, { type: "PURGE_AND_RECACHE" });
        if (!reply?.ok) return "error";
        reloadOnce(state);
        return "reloading";
    } catch (_) {
        return "error";
    }
}

return null;

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

// The script in index.html that fades the start splash (#440).
const index = readFileSync(new URL("../index.html", import.meta.url), "utf8");
const marker = index.indexOf("Fade the splash once the app, or its start error, is on screen");
const script = index.slice(index.lastIndexOf("<script>", marker) + 8, index.indexOf("</script>", marker));

function load({ rootAtStart = false, duration = "0.18s", palette, darkBg = "#101318" } = {}) {
    let root = rootAtStart;
    let fatal = false;
    const html = { dataset: palette ? { palette } : {} };
    let observerCallback = null;
    let disconnected = false;
    const timers = [];
    const splash = {
        removed: false,
        classes: new Set(),
        classList: { add: (name) => splash.classes.add(name) },
        remove() { splash.removed = true; },
    };
    const main = { querySelector: (selector) => (selector === ".werdy-root, .fatal" && (root || fatal) ? {} : null) };
    const context = {
        document: { documentElement: html, getElementById: (id) => ({ "werdy-splash": splash, main }[id] ?? null) },
        getComputedStyle: (element) => element === html
            ? { getPropertyValue: (name) => (name === "--dark-bg" ? darkBg : "") }
            : { transitionDuration: duration },
        setTimeout: (fn, ms) => timers.push({ fn, ms }),
        MutationObserver: class {
            constructor(callback) { observerCallback = callback; }
            observe() {}
            disconnect() { disconnected = true; }
        },
    };
    vm.runInNewContext(script, context);
    return {
        splash,
        timers,
        get disconnected() { return disconnected; },
        html,
        mount() { root = true; observerCallback?.(); },
        fail() { fatal = true; observerCallback?.(); },
        change() { observerCallback?.(); },
    };
}

test("the splash stays while the app has not mounted", () => {
    const page = load();
    page.change();
    assert.equal(page.splash.classes.size, 0);
    assert.equal(page.timers.length, 0);
});

test("the splash fades as soon as the app root appears", () => {
    const page = load();
    page.mount();
    assert.ok(page.splash.classes.has("is-leaving"));
    assert.ok(page.disconnected);
    assert.equal(page.timers.length, 1);
    assert.equal(page.timers[0].ms, 180);
    page.timers[0].fn();
    assert.ok(page.splash.removed);
});

test("an app that is already there removes the splash at once", () => {
    const page = load({ rootAtStart: true });
    assert.ok(page.splash.classes.has("is-leaving"));
});

test("with reduced motion there is no fade to wait for", () => {
    const page = load({ duration: "0s" });
    page.mount();
    assert.equal(page.timers[0].ms, 0);
});

test("a start error also removes the splash, so the error shows", () => {
    const page = load();
    page.fail();
    assert.ok(page.splash.classes.has("is-leaving"));
});

test("an unknown palette falls back to the default palette", () => {
    const page = load({ palette: "future", darkBg: "" });
    assert.equal(page.html.dataset.palette, undefined);
});

test("a known palette stays", () => {
    const page = load({ palette: "sky", darkBg: " #0F1922" });
    assert.equal(page.html.dataset.palette, "sky");
});

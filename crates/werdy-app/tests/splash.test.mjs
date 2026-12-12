import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

// The script in index.html that fades the start splash (#440).
const index = readFileSync(new URL("../index.html", import.meta.url), "utf8");
const marker = index.indexOf("Fade the splash once the app root is on screen");
const script = index.slice(index.lastIndexOf("<script>", marker) + 8, index.indexOf("</script>", marker));

function load({ rootAtStart = false, duration = "0.18s" } = {}) {
    let root = rootAtStart;
    let observerCallback = null;
    let disconnected = false;
    const timers = [];
    const splash = {
        removed: false,
        classes: new Set(),
        classList: { add: (name) => splash.classes.add(name) },
        remove() { splash.removed = true; },
    };
    const main = { querySelector: (selector) => (selector === ".werdy-root" && root ? {} : null) };
    const context = {
        document: { getElementById: (id) => ({ "werdy-splash": splash, main }[id] ?? null) },
        getComputedStyle: () => ({ transitionDuration: duration }),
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
        mount() { root = true; observerCallback?.(); },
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

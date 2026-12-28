import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

// The app runs this script as the body of an async function with `slotId`
// in scope (platform/dom.rs). The tests do the same.
const script = readFileSync(new URL("../src/ui/fold-slot.js", import.meta.url), "utf8");

// A finished section with its rows on a page 800px tall. `frame` runs inside
// every animation frame, before the script's step.
function page({ top = 300, height = 100, reduced = false, atEnd = false, onWait, frame } = {}) {
    const properties = new Map();
    const scrolls = [];
    const rows = {
        getBoundingClientRect: () => ({ top, height }),
        style: {
            setProperty: (name, value) => properties.set(name, value),
            removeProperty: name => properties.delete(name),
        },
    };
    const shown = () => parseFloat(properties.get("--fold-height") ?? `${height}`);
    let scrolled = 0;
    const slot = {
        isConnected: true,
        dataset: { folding: "true" },
        querySelector: () => rows,
        // At the end of the page the browser scrolls back as the rows shrink,
        // so the bottom of the section does not move on the screen.
        getBoundingClientRect: () => ({ bottom: top + (atEnd ? height : shown()) - scrolled }),
    };
    const body = { style: { overflowAnchor: "" } };
    const anchors = [];
    let now = 0;
    const context = vm.createContext({
        document: { getElementById: id => (id === "slot-fajr" ? slot : null), body },
        setTimeout: (callback, delay) => {
            assert.equal(delay, 600);
            onWait?.(slot);
            queueMicrotask(callback);
        },
        requestAnimationFrame: callback => queueMicrotask(() => {
            now += 100;
            frame?.(slot);
            callback(now);
            anchors.push(body.style.overflowAnchor);
        }),
    });
    context.window = context;
    context.window.innerHeight = 800;
    context.window.matchMedia = () => ({ matches: reduced });
    context.window.scrollBy = ({ top: delta, behavior }) => {
        assert.equal(behavior, "instant");
        assert.ok(Number.isInteger(delta), "Safari may drop part of a pixel");
        scrolled += delta;
        scrolls.push(delta);
    };
    const run = slotId => vm.runInContext(`(async slotId => {\n${script}\n})(${JSON.stringify(slotId)})`, context);
    return { run, slot, body, properties, scrolls, anchors };
}

const total = scrolls => scrolls.reduce((sum, delta) => sum + delta, 0);

test("the rows close step by step and the page scrolls with them", async () => {
    const view = page();
    assert.equal(await view.run("slot-fajr"), true);
    assert.equal(view.properties.get("--fold-height"), "0px");
    assert.ok(view.scrolls.length > 1, "a single jump is not gentle");
    // Exactly the height that left, so what is below stays where it was.
    assert.equal(total(view.scrolls), -100);
    assert.ok(view.anchors.slice(0, -1).every(value => value === "none"));
    assert.equal(view.body.style.overflowAnchor, "");
});

test("reduced motion closes the rows at once, still holding the place", async () => {
    const view = page({ reduced: true });
    assert.equal(await view.run("slot-fajr"), true);
    assert.equal(view.scrolls.length, 1);
    assert.equal(total(view.scrolls), -100);
});

test("at the end of the page the browser has scrolled already", async () => {
    for (const reduced of [false, true]) {
        const view = page({ atEnd: true, reduced });
        assert.equal(await view.run("slot-fajr"), true);
        assert.equal(total(view.scrolls), 0);
    }
});

test("rows below the screen close without moving the page", async () => {
    const view = page({ top: 900 });
    assert.equal(await view.run("slot-fajr"), true);
    assert.equal(view.scrolls.length, 0);
});

test("a section opened again during the wait does not fold", async () => {
    const view = page({ onWait: slot => { slot.dataset.folding = "false"; } });
    assert.equal(await view.run("slot-fajr"), false);
    assert.equal(view.properties.size, 0);
    assert.equal(view.scrolls.length, 0);
});

test("a section opened again while closing keeps its rows", async () => {
    let frames = 0;
    const view = page({ frame: slot => { if (++frames === 2) slot.dataset.folding = "false"; } });
    assert.equal(await view.run("slot-fajr"), false);
    assert.equal(view.properties.size, 0);
    assert.equal(view.body.style.overflowAnchor, "");
});

test("a newer run of the same section takes over", async () => {
    const view = page();
    const first = view.run("slot-fajr");
    const second = view.run("slot-fajr");
    assert.equal(await first, false);
    assert.equal(await second, true);
    assert.equal(total(view.scrolls), -100);
});

test("a section that has left the page is already folded", async () => {
    assert.equal(await page().run("slot-asr"), true);
});

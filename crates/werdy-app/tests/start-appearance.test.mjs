import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

// The script in the head of index.html that picks the start colours before
// the app loads (#444).
const index = readFileSync(new URL("../index.html", import.meta.url), "utf8");
const marker = index.indexOf('const demo = new URLSearchParams(location.search).has("demo");');
const script = index.slice(index.lastIndexOf("<script>", marker) + 8, index.indexOf("</script>", marker));

// The text platform::appearance_json writes; a Rust test checks the same text.
const appearance = (theme, palette, language) => JSON.stringify({ theme, palette, language });

const records = (settings) => JSON.stringify({ deeds: [], marks: [], settings });

function start(saved, { search = "" } = {}) {
    const read = [];
    const dataset = {};
    vm.runInNewContext(script, {
        URLSearchParams,
        location: { search },
        localStorage: {
            getItem(key) {
                read.push(key);
                return Object.hasOwn(saved, key) ? saved[key] : null;
            },
        },
        document: { documentElement: { dataset } },
    });
    return { read, dataset };
}

test("the tiny appearance key sets the start colours and language", () => {
    const page = start({ "werdy.appearance": appearance("dark", "sky", "en") });
    assert.deepEqual(page.dataset, { theme: "dark", palette: "sky", startLang: "en" });
});

test("with the tiny key the records are never read", () => {
    const page = start({
        "werdy.appearance": appearance("light", "green", "ar"),
        "werdy.records": records({ theme: "dark", palette: "sky", language: "en" }),
    });
    assert.deepEqual(page.read, ["werdy.appearance"]);
    assert.deepEqual(page.dataset, { theme: "light", palette: "green", startLang: "ar" });
});

test("a save from before the tiny key still starts in its colours", () => {
    const page = start({ "werdy.records": records({ theme: "dark", palette: "cream", language: "en" }) });
    assert.deepEqual(page.read, ["werdy.appearance", "werdy.records"]);
    assert.deepEqual(page.dataset, { theme: "dark", palette: "cream", startLang: "en" });
});

test("the demo reads its own keys", () => {
    const saved = {
        "werdy.appearance": appearance("light", "gray", "ar"),
        "werdy.demo.appearance": appearance("dark", "fajr", "en"),
    };
    const page = start(saved, { search: "?demo" });
    assert.deepEqual(page.read, ["werdy.demo.appearance"]);
    assert.deepEqual(page.dataset, { theme: "dark", palette: "fajr", startLang: "en" });

    const old = start({ "werdy.demo.records": records({ theme: "light" }) }, { search: "?demo" });
    assert.deepEqual(old.read, ["werdy.demo.appearance", "werdy.demo.records"]);
    assert.deepEqual(old.dataset, { theme: "light" });
});

test("the system theme and an empty device follow the system", () => {
    assert.deepEqual(start({ "werdy.appearance": appearance("system", "gold", "ar") }).dataset, {
        palette: "gold",
        startLang: "ar",
    });
    assert.deepEqual(start({}).dataset, {});
});

test("odd values never reach the page", () => {
    const page = start({ "werdy.appearance": appearance("purple", "Sky!", "e n") });
    assert.deepEqual(page.dataset, {});
    assert.deepEqual(start({ "werdy.appearance": "{not json" }).dataset, {});
});

test("storage that throws leaves the start to the system", () => {
    const dataset = {};
    vm.runInNewContext(script, {
        URLSearchParams,
        location: { search: "" },
        localStorage: { getItem() { throw new Error("blocked"); } },
        document: { documentElement: { dataset } },
    });
    assert.deepEqual(dataset, {});
});

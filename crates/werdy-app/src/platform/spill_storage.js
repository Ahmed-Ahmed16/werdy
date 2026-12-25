// Spill storage (#542). The records and the sync checkpoint live in
// localStorage, which browsers cap at about 5 MB. When a write of one of these
// keys no longer fits, the value moves to IndexedDB, which has far more room,
// and a small marker key in localStorage says so. Nothing changes for anyone
// whose data still fits: those keys keep living in localStorage as before.
//
// The Rust side reads and writes through `globalThis.werdySpill`, which keeps
// the same synchronous get, set and remove as localStorage. A spilled value is
// held in memory, loaded once by `ready()` before the app starts, and written
// to IndexedDB in the background, in order.
//
// Safety rules:
// * The localStorage copy is only removed after IndexedDB has stored the new
//   value, so a tab that closes halfway leaves the older complete copy.
// * A spilled key whose value is not loaded yet never reads as empty: get and
//   set throw, so the app can not start fresh over saved data.
// * If a background write fails, the next set of that key throws, so the app
//   shows that the change could not be saved, and tries again.
(() => {
    const ROUTED = new Set(["werdy.records", "werdy.demo.records", "werdy.sync"]);
    const MARKER = ".spilled";
    const LOAD_LIMIT_MS = 10000;

    const markerOf = (key) => key + MARKER;

    const isQuota = (error) =>
        !!error &&
        (error.name === "QuotaExceededError" ||
            error.name === "NS_ERROR_DOM_QUOTA_REACHED" ||
            error.code === 22 ||
            error.code === 1014);

    // A key value store on IndexedDB with promise based get, put and delete.
    function indexedStore(indexed, name = "werdy", table = "spill") {
        let opened;
        const open = () =>
            (opened ??= new Promise((resolve, reject) => {
                const request = indexed.open(name, 1);
                request.onupgradeneeded = () => request.result.createObjectStore(table);
                request.onsuccess = () => resolve(request.result);
                request.onerror = () => reject(request.error);
                request.onblocked = () => reject(new Error("IndexedDB is blocked"));
            }));
        const run = (mode, work) =>
            open().then(
                (db) =>
                    new Promise((resolve, reject) => {
                        const transaction = db.transaction(table, mode);
                        const request = work(transaction.objectStore(table));
                        transaction.oncomplete = () => resolve(request.result);
                        transaction.onerror = () => reject(transaction.error);
                        transaction.onabort = () =>
                            reject(transaction.error ?? new Error("IndexedDB write was stopped"));
                    }),
            );
        return {
            get: (key) => run("readonly", (store) => store.get(key)),
            put: (key, value) => run("readwrite", (store) => store.put(value, key)),
            del: (key) => run("readwrite", (store) => store.delete(key)),
        };
    }

    // `local` is localStorage, `kv` an IndexedDB store or null where there is
    // none, `changed(key)` tells the app another tab changed a spilled key.
    function createSpill(local, kv, changed = () => {}, now = () => Date.now()) {
        const mirror = new Map();
        const latest = new Map();
        const chains = new Map();
        const failed = new Set();
        let counter = 0;

        // Grows within a tab and roughly with time across tabs.
        const nextSeq = () => now() * 1000 + (counter++ % 1000);
        const spilled = (key) => local.getItem(markerOf(key)) !== null;
        const loading = (key) => new Error(`werdy storage is still loading ${key}`);

        function get(key) {
            if (!ROUTED.has(key)) return local.getItem(key);
            if (mirror.has(key)) return mirror.get(key);
            if (spilled(key)) throw loading(key);
            return local.getItem(key);
        }

        // The value is back in localStorage: drop the marker and the copy.
        function unspill(key) {
            mirror.delete(key);
            local.removeItem(markerOf(key));
            queue(key, () => kv?.del(key)).catch(() => {
                // The marker is gone, so an old copy left behind is never read.
            });
            failed.delete(key);
        }

        function queue(key, job) {
            const next = (chains.get(key) ?? Promise.resolve()).catch(() => {}).then(job);
            chains.set(key, next);
            return next;
        }

        function spill(key, value) {
            const seq = nextSeq();
            latest.set(key, seq);
            mirror.set(key, value);
            queue(key, () => kv.put(key, { seq, value }))
                .then(() => {
                    if (latest.get(key) !== seq) return;
                    failed.delete(key);
                    const marker = markerOf(key);
                    try {
                        local.setItem(marker, String(seq));
                    } catch (error) {
                        if (!isQuota(error)) throw error;
                        // Make room for the marker with the old copy, which
                        // IndexedDB now holds in a newer form. Both steps run
                        // in one turn of the page, which a closing tab waits for.
                        local.removeItem(key);
                        local.setItem(marker, String(seq));
                    }
                    local.removeItem(key);
                })
                .catch(() => {
                    if (latest.get(key) === seq) failed.add(key);
                });
        }

        function set(key, value) {
            if (!ROUTED.has(key)) {
                local.setItem(key, value);
                return;
            }
            const wasSpilled = mirror.has(key) || spilled(key);
            if (wasSpilled && !mirror.has(key)) throw loading(key);
            const hadFailed = failed.has(key);
            try {
                local.setItem(key, value);
                latest.set(key, nextSeq());
                if (wasSpilled) unspill(key);
                failed.delete(key);
                return;
            } catch (error) {
                if (!isQuota(error) || !kv) throw error;
            }
            spill(key, value);
            if (hadFailed) {
                throw new Error(`the last save of ${key} did not reach IndexedDB`);
            }
        }

        function remove(key) {
            if (!ROUTED.has(key)) {
                local.removeItem(key);
                return;
            }
            latest.set(key, nextSeq());
            mirror.delete(key);
            failed.delete(key);
            local.removeItem(key);
            local.removeItem(markerOf(key));
            if (kv) queue(key, () => kv.del(key)).catch(() => {});
        }

        async function load(key) {
            const entry = await kv.get(key);
            if (entry && typeof entry.value === "string") {
                mirror.set(key, entry.value);
                latest.set(key, entry.seq);
                return true;
            }
            return false;
        }

        // Loads every spilled key before the app reads any. IndexedDB is only
        // opened when a marker says a key lives there, so a person whose data
        // fits in localStorage starts exactly as before. A key that can not be
        // loaded stays unloaded, so reading it throws.
        async function ready() {
            const keys = [...ROUTED].filter(spilled);
            if (!kv || keys.length === 0) return;
            const work = keys.map(async (key) => {
                try {
                    if (!(await load(key))) {
                        // The marker says IndexedDB holds it, but it does not.
                        const kept = local.getItem(key);
                        if (kept !== null) mirror.set(key, kept);
                    }
                } catch {
                    // Left unloaded on purpose.
                }
            });
            let timer;
            const limit = new Promise((resolve) => {
                timer = setTimeout(resolve, LOAD_LIMIT_MS);
            });
            await Promise.race([Promise.all(work), limit]);
            clearTimeout(timer);
        }

        // Another tab spilled, wrote or brought back a key.
        async function storageEvent(eventKey, newValue) {
            if (!eventKey || !eventKey.endsWith(MARKER)) return;
            const key = eventKey.slice(0, -MARKER.length);
            if (!ROUTED.has(key)) return;
            if (newValue === null) {
                mirror.delete(key);
                changed(key);
                return;
            }
            const seq = Number(newValue);
            if ((latest.get(key) ?? 0) > seq) return;
            try {
                if (kv && (await load(key))) changed(key);
            } catch {
                mirror.delete(key);
                changed(key);
            }
        }

        return { get, set, remove, ready, storageEvent, settled: () => Promise.all(chains.values()) };
    }

    const scope = globalThis;
    scope.werdySpillCreate = createSpill;
    scope.werdySpillIndexedStore = indexedStore;
    if (!scope.werdySpill && scope.localStorage) {
        let kv = null;
        try {
            if (scope.indexedDB) kv = indexedStore(scope.indexedDB);
        } catch {
            kv = null;
        }
        const changed = (key) =>
            scope.dispatchEvent?.(new CustomEvent("werdy-storage", { detail: { key } }));
        const spill = createSpill(scope.localStorage, kv, changed);
        scope.addEventListener?.("storage", (event) => {
            spill.storageEvent(event.key, event.newValue);
        });
        scope.werdySpill = spill;
    }
})();

// Spill storage (#542). The records and the sync checkpoint live in
// localStorage, which browsers cap at about 5 MB. When a write of one of these
// keys no longer fits, the value moves to IndexedDB, which has far more room,
// and a small marker key in localStorage says so. Nothing changes for anyone
// whose data still fits: those keys keep living in localStorage as before,
// and IndexedDB is never opened for them.
//
// The Rust side reads and writes through `globalThis.werdySpill`, which keeps
// the same synchronous get, set and remove as localStorage. A spilled value is
// held in memory, loaded once by `ready()` before the app starts, and written
// to IndexedDB in the background, in order.
//
// Safety rules:
// * A key that has spilled stays spilled until it is removed, so a value near
//   the limit does not move back and forth.
// * The localStorage copy is only removed after IndexedDB has stored the new
//   value, and only if no other tab wrote that copy in the meantime.
// * IndexedDB keeps the newest write of all tabs: a write older than the
//   stored one is refused, and the tab that made it is told.
// * A spilled key whose value is not loaded never reads as empty: it reads as
//   the copy this tab last saw, or throws, so the app can not start fresh
//   over saved data.
// * If a background write fails, times out or loses to another tab, the next
//   set of that key throws, so the app shows that the change was not saved.
(() => {
    const ROUTED = new Set(["werdy.records", "werdy.demo.records", "werdy.sync"]);
    const MARKER = ".spilled";

    const markerOf = (key) => key + MARKER;

    const isQuota = (error) =>
        !!error &&
        (error.name === "QuotaExceededError" ||
            error.name === "NS_ERROR_DOM_QUOTA_REACHED" ||
            error.code === 22 ||
            error.code === 1014);

    // A key value store on IndexedDB. `putIfNewer` stores a `{ seq, value }`
    // row only when no newer row is there, in one transaction, so two tabs can
    // not overwrite a newer write with an older one. A closed or failed
    // connection is opened again on the next call.
    function indexedStore(indexed, name = "werdy", table = "spill") {
        let opened;
        const open = () =>
            (opened ??= new Promise((resolve, reject) => {
                const request = indexed.open(name, 1);
                request.onupgradeneeded = () => request.result.createObjectStore(table);
                request.onsuccess = () => {
                    const db = request.result;
                    db.onclose = () => {
                        opened = undefined;
                    };
                    db.onversionchange = () => {
                        opened = undefined;
                        db.close();
                    };
                    resolve(db);
                };
                request.onerror = () => reject(request.error);
                request.onblocked = () => reject(new Error("IndexedDB is blocked"));
            }).catch((error) => {
                opened = undefined;
                throw error;
            }));
        const run = (mode, work) =>
            open().then(
                (db) =>
                    new Promise((resolve, reject) => {
                        let transaction;
                        try {
                            transaction = db.transaction(table, mode, { durability: "strict" });
                        } catch (error) {
                            // The connection closed under us: open again next time.
                            opened = undefined;
                            reject(error);
                            return;
                        }
                        let result;
                        work(transaction.objectStore(table), (value) => {
                            result = value;
                        });
                        transaction.oncomplete = () => resolve(result);
                        transaction.onerror = () => reject(transaction.error);
                        transaction.onabort = () =>
                            reject(transaction.error ?? new Error("IndexedDB write was stopped"));
                    }),
            );
        return {
            get: (key) =>
                run("readonly", (store, done) => {
                    const request = store.get(key);
                    request.onsuccess = () => done(request.result);
                }),
            putIfNewer: (key, row) =>
                run("readwrite", (store, done) => {
                    const request = store.get(key);
                    request.onsuccess = () => {
                        const stored = request.result;
                        if (stored && stored.seq >= row.seq) {
                            done(false);
                        } else {
                            store.put(row, key);
                            done(true);
                        }
                    };
                }),
            del: (key) => run("readwrite", (store) => store.delete(key)),
        };
    }

    // `local` is localStorage, `kv` an IndexedDB store or null where there is
    // none, `changed(key)` tells the app that a key changed under it.
    function createSpill(local, kv, changed = () => {}, now = () => Date.now(), limits = {}) {
        const loadLimitMs = limits.load ?? 10000;
        const writeLimitMs = limits.write ?? 15000;
        const mirror = new Map();
        const lastLocal = new Map();
        const latest = new Map();
        const chains = new Map();
        const loads = new Map();
        // The localStorage copy a first move started from, until the marker
        // is written.
        const moveBase = new Map();
        const failed = new Set();
        let counter = 0;

        // Grows within a tab and roughly with time across tabs.
        const nextSeq = () => now() * 1000 + (counter++ % 1000);
        const spilled = (key) => local.getItem(markerOf(key)) !== null;
        const loading = (key) => new Error(`werdy storage is still loading ${key}`);

        function withLimit(promise, ms) {
            let timer;
            const limit = new Promise((_, reject) => {
                timer = setTimeout(() => reject(new Error("IndexedDB took too long")), ms);
            });
            return Promise.race([promise, limit]).finally(() => clearTimeout(timer));
        }

        function queue(key, job) {
            const next = (chains.get(key) ?? Promise.resolve()).catch(() => {}).then(job);
            chains.set(key, next);
            return next;
        }

        // Loads a spilled key into memory, unless this tab wrote it since.
        async function load(key) {
            const startedAt = latest.get(key) ?? 0;
            const entry = await withLimit(kv.get(key), loadLimitMs);
            if (!entry || typeof entry.value !== "string") return false;
            if ((latest.get(key) ?? 0) !== startedAt && (latest.get(key) ?? 0) > entry.seq) {
                return true;
            }
            mirror.set(key, entry.value);
            latest.set(key, entry.seq);
            return true;
        }

        // One load per key at a time. With `announce`, a load that this call
        // starts tells the app when it is done.
        function startLoad(key, announce = false) {
            if (!kv) return Promise.resolve(false);
            if (!loads.has(key)) {
                const work = load(key)
                    .catch(() => false)
                    .finally(() => loads.delete(key));
                loads.set(key, work);
                if (announce) {
                    work.then((loaded) => {
                        if (loaded) changed(key);
                    });
                }
            }
            return loads.get(key);
        }

        function get(key) {
            if (!ROUTED.has(key)) return local.getItem(key);
            if (mirror.has(key)) return mirror.get(key);
            if (spilled(key)) {
                startLoad(key, true);
                // Another tab moved it while this tab was open: the copy this
                // tab last saw is complete, just older, until the load is done.
                if (lastLocal.has(key) && lastLocal.get(key) !== null) return lastLocal.get(key);
                throw loading(key);
            }
            const value = local.getItem(key);
            lastLocal.set(key, value);
            return value;
        }

        // First move of a key: writes the marker, then drops the old copy.
        // If the old copy has to go first to make room and the marker still
        // does not fit, the old copy is put back.
        function writeMarker(key, seq) {
            const marker = markerOf(key);
            try {
                local.setItem(marker, String(seq));
            } catch (error) {
                if (!isQuota(error)) throw error;
                const old = local.getItem(key);
                local.removeItem(key);
                try {
                    local.setItem(marker, String(seq));
                } catch (again) {
                    if (old !== null) local.setItem(key, old);
                    throw again;
                }
            }
            local.removeItem(key);
        }

        function spill(key, value, before) {
            const seq = nextSeq();
            latest.set(key, seq);
            mirror.set(key, value);
            queue(key, () => withLimit(kv.putIfNewer(key, { seq, value }), writeLimitMs))
                .then((stored) => {
                    if (!stored) {
                        // Another tab wrote a newer value: take that one.
                        failed.add(key);
                        return startLoad(key).then(() => changed(key));
                    }
                    if (latest.get(key) !== seq) return;
                    if (spilled(key)) {
                        local.setItem(markerOf(key), String(seq));
                    } else if (local.getItem(key) !== before) {
                        // Another tab saved a copy that fits while this one
                        // was moving: keep theirs, and tell this tab.
                        mirror.delete(key);
                        moveBase.delete(key);
                        failed.add(key);
                        changed(key);
                        return;
                    } else {
                        writeMarker(key, seq);
                        moveBase.delete(key);
                    }
                    failed.delete(key);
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
            const hadFailed = failed.has(key);
            if (mirror.has(key) || spilled(key)) {
                if (!mirror.has(key)) {
                    startLoad(key);
                    throw loading(key);
                }
                spill(key, value, moveBase.get(key) ?? null);
            } else {
                try {
                    local.setItem(key, value);
                    lastLocal.set(key, value);
                    latest.set(key, nextSeq());
                    failed.delete(key);
                } catch (error) {
                    if (!isQuota(error) || !kv) throw error;
                    // A refused write leaves the old copy as it was.
                    const before = local.getItem(key);
                    moveBase.set(key, before);
                    spill(key, value, before);
                }
            }
            if (hadFailed) {
                throw new Error(`the last save of ${key} did not reach IndexedDB`);
            }
        }

        function remove(key) {
            if (!ROUTED.has(key)) {
                local.removeItem(key);
                return;
            }
            const wasSpilled = mirror.has(key) || spilled(key);
            latest.set(key, nextSeq());
            mirror.delete(key);
            lastLocal.delete(key);
            moveBase.delete(key);
            failed.delete(key);
            local.removeItem(key);
            local.removeItem(markerOf(key));
            if (kv && wasSpilled) queue(key, () => withLimit(kv.del(key), writeLimitMs)).catch(() => {});
        }

        // Loads every spilled key before the app reads any. IndexedDB is only
        // opened when a marker says a key lives there, so a person whose data
        // fits in localStorage starts exactly as before. A key that can not be
        // loaded stays unloaded, so reading it throws.
        async function ready() {
            const keys = [...ROUTED].filter(spilled);
            if (!kv || keys.length === 0) return;
            const work = keys.map(async (key) => {
                if (!(await startLoad(key))) {
                    // The marker says IndexedDB holds it, but it does not.
                    const kept = local.getItem(key);
                    if (kept !== null) mirror.set(key, kept);
                }
            });
            await Promise.all(work);
        }

        // Another tab moved, wrote or removed a key.
        async function storageEvent(eventKey, newValue) {
            if (!eventKey || !eventKey.endsWith(MARKER)) return;
            const key = eventKey.slice(0, -MARKER.length);
            if (!ROUTED.has(key)) return;
            if (newValue === null) {
                mirror.delete(key);
                lastLocal.delete(key);
                changed(key);
                return;
            }
            if ((latest.get(key) ?? 0) >= Number(newValue)) return;
            if (await startLoad(key)) changed(key);
        }

        return {
            get,
            set,
            remove,
            ready,
            storageEvent,
            settled: () => Promise.all([...chains.values(), ...loads.values()].map((job) => job.catch(() => {}))),
        };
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

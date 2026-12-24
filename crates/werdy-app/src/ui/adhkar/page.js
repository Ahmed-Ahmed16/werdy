// What the adhkar screen needs from the page while it is open (issue #528):
// the screen stays on, and a count saved by another tab redraws it. The app
// sends the storage key first, and a second message when the screen closes.
const key = await dioxus.recv();
let open = true;
let lock = null;
const wake = async () => {
    if (document.visibilityState !== "visible") return;
    try {
        const next = await navigator.wakeLock?.request("screen");
        if (open) lock = next;
        else await next?.release();
    } catch {
        // A refused lock changes nothing: the counts are saved.
    }
};
const stored = event => {
    if (event.key === key) dioxus.send(true);
};
// The browser drops the lock when the page is hidden, so ask again.
document.addEventListener("visibilitychange", wake);
window.addEventListener("storage", stored);
wake();
await dioxus.recv();
open = false;
document.removeEventListener("visibilitychange", wake);
window.removeEventListener("storage", stored);
try {
    await lock?.release();
} catch {
    // The browser had already let it go.
}

// Run one light check at a time while the app is visible and online.
let timer;
let pending = false;
let last = -Infinity;
const check = () => {
    if (document.hidden || !navigator.onLine || pending) return;
    last = performance.now();
    pending = true;
    dioxus.send(null);
};
const wake = () => {
    clearInterval(timer);
    if (document.hidden || !navigator.onLine) return;
    if (performance.now() - last >= 5000) check();
    timer = setInterval(check, 15000);
};
document.addEventListener("visibilitychange", wake);
window.addEventListener("pageshow", wake);
window.addEventListener("online", wake);
window.addEventListener("offline", wake);
try {
    wake();
    while (await dioxus.recv() === "ready") pending = false;
} finally {
    clearInterval(timer);
    document.removeEventListener("visibilitychange", wake);
    window.removeEventListener("pageshow", wake);
    window.removeEventListener("online", wake);
    window.removeEventListener("offline", wake);
}

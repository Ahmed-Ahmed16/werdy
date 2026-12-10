const worker = navigator.serviceWorker;
if (!worker) return;

const openPrayer = ({ data }) => {
    if (data && typeof data === "object" && !Array.isArray(data)
        && data.type === "OPEN_PRAYER" && typeof data.prayer === "string") {
        dioxus.send(data.prayer);
    }
};
worker.addEventListener("message", openPrayer);
try {
    await dioxus.recv();
} finally {
    worker.removeEventListener("message", openPrayer);
}

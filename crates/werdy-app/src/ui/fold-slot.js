// Folds a finished section gently (decision 0082). The sheet keeps the rows
// drawn, marks the section with data-folding, runs this, and drops the rows
// once it answers true. It waits a moment so the tap is seen, then closes the
// rows while the page scrolls with them, so what is below stays where it was.
const slot = document.getElementById(slotId);
const rows = slot?.querySelector(".slot-rows");
if (!rows) return true;

// A newer run of the same section takes over from this one.
const run = (slot.werdyFold ?? 0) + 1;
slot.werdyFold = run;
const wanted = () => slot.isConnected && slot.werdyFold === run && slot.dataset.folding === "true";
rows.style.removeProperty("--fold-height");

await new Promise(resolve => setTimeout(resolve, 600));
if (!wanted()) return false;

const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
const { top, height } = rows.getBoundingClientRect();
const onScreen = top < window.innerHeight;
// The browser's own scroll anchoring would move the page a second time. It is
// switched off on the body: Chrome ignores it on the root element.
document.body.style.overflowAnchor = "none";

return await new Promise(resolve => {
    let start;
    let scrolled = 0;
    const end = folded => {
        document.body.style.overflowAnchor = "";
        if (!folded) rows.style.removeProperty("--fold-height");
        resolve(folded);
    };
    const step = now => {
        if (!wanted()) return end(false);
        start ??= now;
        const share = still ? 1 : Math.min(1, (now - start) / 240);
        const gone = height * (1 - (1 - share) ** 3);
        rows.style.setProperty("--fold-height", `${height - gone}px`);
        if (onScreen) {
            window.scrollBy({ top: scrolled - Math.round(gone), behavior: "instant" });
            scrolled = Math.round(gone);
        }
        if (share < 1) requestAnimationFrame(step);
        else end(true);
    };
    requestAnimationFrame(step);
});

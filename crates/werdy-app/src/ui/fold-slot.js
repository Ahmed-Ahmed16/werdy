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
// switched off on the body: Chrome ignores it on the root element. Two sections
// can close at once, so the last one to end turns it back on.
window.werdyFolds = (window.werdyFolds ?? 0) + 1;
document.body.style.overflowAnchor = "none";

return await new Promise(resolve => {
    let start;
    let owed = 0;
    const end = folded => {
        window.werdyFolds -= 1;
        if (window.werdyFolds === 0) document.body.style.overflowAnchor = "";
        if (!folded) rows.style.removeProperty("--fold-height");
        resolve(folded);
    };
    const step = now => {
        if (!wanted()) return end(false);
        start ??= now;
        const share = still ? 1 : Math.min(1, (now - start) / 240);
        const gone = height * (1 - (1 - share) ** 3);
        // Measured, not assumed: at the end of the page the browser has already
        // scrolled back by itself, and then there is nothing left to add.
        const before = slot.getBoundingClientRect().bottom;
        rows.style.setProperty("--fold-height", `${height - gone}px`);
        owed += slot.getBoundingClientRect().bottom - before;
        // Safari may scroll by whole pixels only, so the rest waits for the
        // next step instead of being lost.
        const whole = Math.round(owed);
        if (onScreen && whole) {
            window.scrollBy({ top: whole, behavior: "instant" });
            owed -= whole;
        }
        if (share < 1) requestAnimationFrame(step);
        else end(true);
    };
    requestAnimationFrame(step);
});

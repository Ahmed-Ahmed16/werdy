// Layout check in WebKit, the engine of Safari on iPhone (#305, #307).
//
// Serves a built web app on localhost, opens the demo at phone size, and
// checks the Reports prayer grid: in the 3 days and Week periods every mark
// must sit inside the grid card and stay square. iPhone Safari once drew four
// of the five rows outside the card (#305), while Chrome was fine.
//
// Run after `dx build --platform web` (debug is enough):
//   node scripts/tests/webkit-layout.cjs target/dx/werdy-app/debug/web/public
// ENGINES=webkit,chromium picks the engines (default: webkit). Playwright
// must be installed where `require` finds it, for example with NODE_PATH set
// to `npm root -g` after `npm i -g playwright`.
//
// WebKit on Linux does not show iPhone safe areas, so the home indicator gap
// (#306) is checked by `crates/werdy-app/tests/safe_area.rs` instead.

"use strict";

const { createServer } = require("node:http");
const { readFileSync, statSync } = require("node:fs");
const { extname, join, normalize, resolve, sep } = require("node:path");
const playwright = require("playwright");

const publicDir = resolve(process.argv[2] ?? "target/dx/werdy-app/debug/web/public");
const engines = (process.env.ENGINES ?? "webkit").split(",").map((name) => name.trim());
const RUN_LIMIT_MS = 4 * 60 * 1000;
const TYPES = {
  ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css",
  ".wasm": "application/wasm", ".json": "application/json", ".webmanifest": "application/manifest+json",
  ".png": "image/png", ".svg": "image/svg+xml", ".woff2": "font/woff2",
};

// The app shows the period chips in this order (`PERIODS` in reports.rs).
const PERIODS = [
  { index: 0, name: "3 days", days: 3 },
  { index: 1, name: "Week", days: 7 },
];

function isFile(file) {
  try {
    return statSync(file).isFile();
  } catch {
    return false;
  }
}

function serve() {
  const server = createServer((request, response) => {
    try {
      const path = decodeURIComponent(new URL(request.url, "http://localhost").pathname);
      let file = normalize(join(publicDir, path));
      if (!file.startsWith(publicDir + sep) || !isFile(file)) {
        file = join(publicDir, "index.html");
      }
      const body = readFileSync(file);
      response.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" });
      response.end(body);
    } catch {
      response.writeHead(400);
      response.end();
    }
  });
  return new Promise((done) => server.listen(0, "127.0.0.1", () => done(server)));
}

// Every mark of the grid, measured against the grid card.
async function gridProblems(page) {
  return page.evaluate(() => {
    const grid = document.querySelector(".report-prayer-grid");
    if (!grid) return ["no prayer grid on the page"];
    const box = grid.getBoundingClientRect();
    const dots = [...grid.querySelectorAll(".report-dot")];
    if (dots.length === 0) return ["the prayer grid has no marks"];
    const problems = [];
    dots.forEach((dot, index) => {
      const mark = dot.getBoundingClientRect();
      if (mark.top < box.top - 1 || mark.bottom > box.bottom + 1) {
        problems.push(`mark ${index} spans ${Math.round(mark.top)} to ${Math.round(mark.bottom)}, outside the card at ${Math.round(box.top)} to ${Math.round(box.bottom)}`);
      }
      if (Math.abs(mark.width - mark.height) > 2) {
        problems.push(`mark ${index} is ${Math.round(mark.width)} by ${Math.round(mark.height)}, not square`);
      }
    });
    return problems;
  });
}

async function check(engine, base) {
  const browser = await playwright[engine].launch();
  const failures = [];
  try {
    const page = await browser.newPage({ viewport: { width: 390, height: 844 } });
    await page.goto(`${base}/?demo`);
    // The second bottom bar button is Reports, in every language.
    await page.locator(".bottom-nav button").nth(1).click();
    await page.locator(".period-chip").first().waitFor();
    for (const period of PERIODS) {
      await page.locator(".period-chip").nth(period.index).click();
      await page.waitForFunction(
        (index) => document.querySelectorAll(".period-chip")[index]?.getAttribute("aria-pressed") === "true",
        period.index,
      );
      // Wait for this period's grid, then one frame, so layout is done.
      await page.waitForFunction(
        (days) => document.querySelector(".report-prayer-grid")?.style.getPropertyValue("--days").trim() === String(days),
        period.days,
      );
      await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => done())));
      for (const problem of await gridProblems(page)) {
        failures.push(`${engine}, ${period.name}: ${problem}`);
      }
    }
  } finally {
    await browser.close();
  }
  return failures;
}

async function main() {
  const watchdog = setTimeout(() => {
    console.error("webkit layout check: stopped after the time limit");
    process.exit(1);
  }, RUN_LIMIT_MS);
  const server = await serve();
  const base = `http://127.0.0.1:${server.address().port}`;
  const failures = [];
  try {
    for (const engine of engines) failures.push(...(await check(engine, base)));
  } finally {
    server.close();
    clearTimeout(watchdog);
  }
  if (failures.length > 0) {
    console.error(`webkit layout check failed:\n${failures.slice(0, 20).join("\n")}`);
    process.exit(1);
  }
  console.log(`webkit layout check passed in ${engines.join(", ")}`);
}

main().catch((error) => {
  console.error(`webkit layout check failed: ${error.stack ?? error}`);
  process.exit(1);
});

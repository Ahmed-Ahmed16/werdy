// Layout check in WebKit, the engine of Safari on iPhone (#305, #307).
//
// Serves a built web app on localhost, opens the demo at phone size, and
// checks the Reports prayer grid: in the 3 days and Week periods every mark
// must sit inside the grid card and stay square. iPhone Safari once drew four
// of the five rows outside the card (#305). Then the test saves a mark with
// the server hanging and reads it back after the server stops.
//
// Run on a release build prepared by scripts/prepare-pages.ps1:
//   node scripts/tests/webkit-layout.cjs target/dx/werdy-app/release/web/public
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

const publicDir = resolve(process.argv[2] ?? "target/dx/werdy-app/release/web/public");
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

function serve(network) {
  const server = createServer(async (request, response) => {
    if (network.unavailable) {
      response.writeHead(503).end("Service unavailable");
      return;
    }
    if (network.hanging) return;
    try {
      const path = decodeURIComponent(new URL(request.url, "http://localhost").pathname);
      const relative = path.slice("/werdy/".length);
      const file = normalize(join(publicDir, relative || "index.html"));
      if (!path.startsWith("/werdy/") || !file.startsWith(publicDir + sep) || !isFile(file)) {
        response.writeHead(404).end();
        return;
      }
      if (extname(file) === ".wasm") await network.bundleGate;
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
async function gridProblems(page, days) {
  return page.evaluate((days) => {
    const grid = document.querySelector(".report-prayer-grid");
    if (!grid) return ["no prayer grid on the page"];
    const box = grid.getBoundingClientRect();
    const dots = [...grid.querySelectorAll(".report-dot")];
    if (dots.length !== days * 5) return [`expected ${days * 5} prayer marks, saw ${dots.length}`];
    const problems = [];
    const dates = [...grid.querySelectorAll(".report-grid-date")];
    if (dates.length !== days) return [`expected ${days} date headings, saw ${dates.length}`];
    const dateBottom = Math.max(...dates.map((date) => date.getBoundingClientRect().bottom));
    dots.forEach((dot, index) => {
      const mark = dot.getBoundingClientRect();
      if (mark.width <= 0 || mark.height <= 0) problems.push(`mark ${index} is empty`);
      const priorBottom = index < days ? dateBottom : dots[index - days].getBoundingClientRect().bottom;
      if (mark.top < priorBottom - 1) problems.push(`mark ${index} overlaps the row above it`);
      if (mark.left < box.left - 1 || mark.right > box.right + 1) problems.push(`mark ${index} overflows horizontally`);
      if (mark.top < box.top - 1 || mark.bottom > box.bottom + 1) {
        problems.push(`mark ${index} spans ${Math.round(mark.top)} to ${Math.round(mark.bottom)}, outside the card at ${Math.round(box.top)} to ${Math.round(box.bottom)}`);
      }
      if (Math.abs(mark.width - mark.height) > 2) {
        problems.push(`mark ${index} is ${Math.round(mark.width)} by ${Math.round(mark.height)}, not square`);
      }
    });
    return problems;
  }, days);
}

async function checkReportRows(page, section) {
  const block = page.locator(section);
  const buttons = block.locator(".report-slot-button");
  const expanded = block.locator('.report-slot-button[aria-expanded="true"]');
  // The long lists start folded, and stay open once opened (decision 0083).
  const closed = block.locator('.report-fold[aria-expanded="false"]');
  await block.locator(".report-fold").waitFor();
  if (await closed.count()) await closed.tap();
  await buttons.first().waitFor();
  if (await buttons.evaluateAll(rows => rows.some(row => {
    const box = row.getBoundingClientRect();
    return box.height < 44 || box.left < 0 || box.right > document.documentElement.clientWidth;
  }))) {
    throw new Error(`A row in ${section} is too small or outside the phone width`);
  }
  if (await expanded.count()) {
    throw new Error(`A row in ${section} stayed open when the period changed`);
  }
  await buttons.first().tap();
  await expanded.waitFor();
  await block.locator(".report-slot-deeds li").first().waitFor();
}

async function checkHabitRows(browser, device, base) {
  // Use a separate demo sheet so selecting a set only changes this check.
  const page = await browser.newPage(playwright.devices[device]);
  try {
    await page.clock.setFixedTime(new Date("2026-12-08T12:00:00Z"));
    await page.goto(`${base}/?demo`);
    await addRawatibToDemo(page);
    // Reports cover finished days. Open the same sheet the following day.
    await page.clock.setFixedTime(new Date("2026-12-09T12:00:00Z"));
    await page.reload();
    await page.locator(".bottom-nav button").nth(1).click();
    for (const period of PERIODS) {
      const chip = page.locator(".period-chip").nth(period.index);
      await chip.click();
      await page.locator('.period-chip[aria-pressed="true"]').and(chip).waitFor();
      await checkReportRows(page, ".report-habits");
      const prayers = page.locator(".report-habits .report-slot-deeds li");
      const names = ["الفجر", "الظهر", "المغرب", "العشاء"];
      const rows = await prayers.allTextContents();
      if (rows.length !== names.length || rows.some((row, i) => !row.includes(names[i]))) {
        throw new Error("Expected rawatib rows for Fajr, Dhuhr, Maghrib and Isha in order");
      }
    }
  } finally {
    await page.close();
  }
}

async function addRawatibToDemo(page) {
  await page.locator(".bottom-nav button").nth(2).click();
  await page.locator(".ready-set-entry").click();
  const card = page.locator(".set-card").filter({
    has: page.getByRole("heading", { name: "السنن الرواتب", exact: true }),
  });
  await card.locator(".set-toggle").tap();
  await card.locator('.set-toggle[aria-pressed="true"]').waitFor();
}

async function checkFirstAppFrame(page) {
  await page.locator(".werdy-root").waitFor();
  if (!(await page.evaluate(() => window.firstAppFrameStyled))) {
    throw new Error("The first frame containing app controls was unstyled");
  }
}

// A saved palette is independent of the device mode. Keep the dedicated demo
// store and go through the same settings controls as a reader.
async function checkPalette(page) {
  await page.locator(".bottom-nav button").last().click();
  await page.getByRole("button", { name: /اللغة والمظهر/ }).click();
  await page.locator('input[name="settings-palette"][value="cream"]').check();
  const root = page.locator(".werdy-root");
  const checkCanvas = (expected) => page.waitForFunction(color =>
    [document.body, document.querySelector(".werdy-root")].every(el => el && getComputedStyle(el).backgroundColor === color), expected);

  await checkCanvas("rgb(27, 23, 19)");
  await page.locator('input[name="settings-theme"]').nth(1).check();
  await checkCanvas("rgb(248, 243, 233)");
  await page.waitForFunction(() => {
    const settings = JSON.parse(localStorage.getItem("werdy.demo.records"))?.settings;
    return settings?.palette === "cream" && settings.theme === "light";
  });
  await page.reload();
  await root.waitFor();
  await checkCanvas("rgb(248, 243, 233)");
  const start = await page.evaluate(() => ({ ...document.documentElement.dataset }));
  if (start.theme !== "light" || start.palette !== "cream") throw new Error("Startup did not read the saved appearance");
}

async function checkNavigation(page) {
  // The physical Android Back button and gesture traverse browser history.
  // A top level tab must have its own entry even without a nested page.
  const tabs = page.locator(".bottom-nav button");
  await tabs.nth(2).click();
  await tabs.last().click();
  await page.goBack();
  await page.locator(".deeds-screen").waitFor();
  await page.goBack();
  await page.locator(".reports").waitFor();
  await page.goForward();
  await page.locator(".deeds-screen").waitFor();
  await page.goBack();
  await page.locator(".reports").waitFor();
  await page.reload();
  await page.locator(".sheet").waitFor();
  await tabs.nth(1).click();
  await page.goBack();
  await page.locator(".sheet").waitFor();
  await page.goForward();
  await page.locator(".reports").waitFor();

  // An existing reader can traverse entries from the older Settings navigator.
  await page.evaluate(() => history.pushState({werdySettings: "Account"}, ""));
  await page.goBack();
  await page.goForward();
  await page.locator(".settings-page-header h1").waitFor();
  await page.goBack();
  await page.locator(".reports").waitFor();
  for (const target of ["report-prayer-section", "report-overview", "report-deed-section"]) {
    await page.locator(`.report-contents button[aria-controls="${target}"]`).click();
    await page.waitForFunction(id => document.activeElement.id === id, target);
  }
  await page.locator(".bottom-nav button").nth(2).click();
  const field = page.locator('.deed-search input');
  const rows = page.locator(".deeds-group .deed-name");
  const firstName = await rows.first().innerText();
  const initialCount = await rows.count();
  await field.fill(firstName);
  await page.waitForFunction(expected =>
    [...document.querySelectorAll(".deeds-group .deed-name")]
      .some(name => name.textContent === expected), firstName);
  await field.fill("no-matching-demo-deed");
  await page.locator(".deeds-screen [role=status]").waitFor();
  if (await rows.count()) throw new Error("Active deeds still visible for an unmatched search");
  await field.fill("");
  await page.waitForFunction(count =>
    document.querySelectorAll(".deeds-group .deed-name").length === count, initialCount);
}

async function checkCohortNavigation(page) {
  await page.locator(".bottom-nav button").nth(3).click();
  const follow = page.locator(".support-tab").nth(1);
  await follow.click();
  await page.locator(".settings-list button.settings-link").first().click();
  const cohorts = page.locator(".cohort-header [role=tab]");
  await cohorts.nth(1).click();
  const period = page.locator(".cohort-prayers [role=tab]").nth(1);
  await period.click();
  const student = page.locator("button.cohort-student").first();
  const name = await student.locator(".cohort-student-name").innerText();
  await student.click();
  const title = page.locator(".cohort-student-head h1");
  if (await title.innerText() !== name) throw new Error("Wrong student opened");
  const tabs = page.locator(".cohort-header [role=tab]");
  await tabs.nth(1).click();
  await page.locator(".cohort-screen .reports .report-header").waitFor();
  await tabs.nth(2).click();
  await page.locator("#support-notes-title").waitFor();
  await page.goBack();
  await student.waitFor();
  if (await cohorts.nth(1).getAttribute("aria-selected") !== "true") {
    throw new Error("Back changed the selected cohort");
  }
  if (await period.getAttribute("aria-selected") !== "true") throw new Error("Back reset the dashboard period");
  await page.goBack();
  await follow.waitFor();
  await page.goForward();
  await student.waitFor();
  await page.goForward();
  if (await title.innerText() !== name) throw new Error("Forward lost the selected student");
  await page.locator(".cohort-student-head button").click();
  await student.waitFor();
  await page.locator(".settings-page-header button").click();
  await follow.waitFor();
  // A bottom bar destination and its own history still work after leaving Support.
  await page.locator(".bottom-nav button").last().click();
  const setting = page.locator(".settings-list button.settings-link").first();
  await setting.click();
  const heading = page.locator(".settings-page-header h1");
  const expected = await heading.innerText();
  await page.goBack();
  await setting.waitFor();
  await page.goForward();
  if (await heading.innerText() !== expected) throw new Error("Forward lost the Settings page");

}

async function checkLocation(page) {
  await page.locator(".bottom-nav button").last().click();
  await page.locator(".settings-link").nth(2).click();
  const manage = page.locator(".settings-location");
  await manage.click();
  const city = page.locator("#city-choice");
  const method = page.locator("#prayer-method");
  await city.selectOption("riyadh");
  await method.selectOption("muslim_world_league");
  await page.locator(".first-run-footer .primary-button").click();
  await manage.click();
  if (await city.inputValue() !== "riyadh" || await method.inputValue() !== "muslim_world_league") {
    throw new Error("Location controls did not reopen with the saved city and prayer method");
  }
}

async function checkOffline(page, network, server) {
  // The first visit installs the worker. A fresh navigation gives it control.
  await page.evaluate(() => navigator.serviceWorker.ready.then(() => true));
  await page.reload({ waitUntil: "domcontentloaded" });
  await page.waitForFunction(() => Boolean(navigator.serviceWorker.controller));
  await checkFirstAppFrame(page);
  network.unavailable = true;
  const response = await page.reload({ waitUntil: "domcontentloaded" });
  if (response.status() !== 200) throw new Error("Cached launch returned HTTP " + response.status());
  await page.locator(".werdy-root").waitFor();
  network.unavailable = false;
  network.hanging = true;
  await page.reload({ waitUntil: "domcontentloaded", timeout: 20000 });
  await page.locator(".bottom-nav button").first().waitFor();
  const mark = page.locator('button[data-kind="done"][aria-pressed="false"]').first();
  const foldedSlot = page.locator('.slot-toggle[aria-expanded="false"]').first();
  while (!(await mark.count()) && await foldedSlot.count()) {
    await foldedSlot.click();
  }
  const records = () => localStorage.getItem("werdy.demo.records");
  const { slotId, rowLabel } = await mark.evaluate((button) => ({
    slotId: button.closest(".slot").id,
    rowLabel: button.closest(".deed-row").getAttribute("aria-labelledby"),
  }));
  const before = await page.evaluate(records);
  await mark.click();
  await page.waitForFunction((before) => {
    const saved = localStorage.getItem("werdy.demo.records");
    return saved && saved !== before;
  }, before);
  const saved = await page.evaluate(records);
  server.close();
  server.closeAllConnections();
  await page.reload({ waitUntil: "domcontentloaded" });
  await page.locator(".bottom-nav button").first().waitFor();
  const slot = page.locator(`[id="${slotId}"]`);
  const folded = slot.locator('.slot-toggle[aria-expanded="false"]');
  if (await folded.count()) await folded.click();
  await slot.locator(`[aria-labelledby="${rowLabel}"] button[data-kind="done"][aria-pressed="true"]`).waitFor();
  if (await page.evaluate(records) !== saved) throw new Error("offline mark lost on reload");
}

// The adhkar list and counter on the smallest phone: a tap on the counting
// area counts, and nothing runs off the screen (#528).
async function checkAdhkar(browser, device, base) {
  const page = await browser.newPage({ ...playwright.devices[device], viewport: { width: 320, height: 568 } });
  try {
    await page.goto(`${base}/?demo`);
    const fits = async (where) => {
      const wide = await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth);
      if (wide) throw new Error(`The adhkar ${where} runs off a 320px screen`);
    };
    await page.locator("#adhkar-card-morning").click();
    await page.locator(".adhkar-screen").waitFor();
    await fits("list");
    // The first dhikr said more than once, so one tap stays on it.
    const counted = page.locator(".adhkar-row").filter({ has: page.locator(".adhkar-circle span") }).first();
    await counted.locator(".adhkar-line").click();
    const ring = page.locator(".adhkar-ring");
    await ring.waitFor();
    const before = await ring.getAttribute("aria-label");
    await page.locator(".adhkar-dhikr").tap();
    await page.waitForFunction(
      (label) => document.querySelector(".adhkar-ring")?.getAttribute("aria-label") !== label,
      before,
    );
    await fits("counter");
  } finally {
    await page.close();
  }
}

// Check the static icon Safari can discover before the app starts.
async function checkHomeIcon(page) {
  await page.evaluate(async () => {
    const link = document.querySelector('link[rel~="apple-touch-icon"][sizes="180x180"]');
    if (!link) throw new Error("Missing 180px Home Screen icon");
    const icon = new Image();
    icon.src = link.href;
    await icon.decode();
    if (icon.naturalWidth !== 180 || icon.naturalHeight !== 180) {
      throw new Error("Home Screen icon has the wrong dimensions");
    }
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 180;
    const ctx = canvas.getContext("2d");
    ctx.drawImage(icon, 0, 0);
    // The top bead and bend of the check in dark ink, on the golden tile of the default palette.
    for (const [x, y, expected] of [[90, 53, [23, 19, 8, 255]], [87, 101, [23, 19, 8, 255]], [0, 0, [223, 189, 114, 255]]]) {
      const pixel = ctx.getImageData(x, y, 1, 1).data;
      if (expected.some((channel, i) => Math.abs(pixel[i] - channel) > 2)) {
        throw new Error("Home Screen icon does not show the Werdy mark");
      }
    }
  });
}

async function check(engine) {
  const network = { hanging: false };
  const server = await serve(network);
  const base = `http://localhost:${server.address().port}/werdy`;
  let browser;
  const failures = [];
  try {
    browser = await playwright[engine].launch();
    const device = engine === "webkit" ? "iPhone 13" : "Pixel 7";
    const page = await browser.newPage({ ...playwright.devices[device], colorScheme: "dark" });
    await page.addInitScript(() => {
      window.firstAppFrameStyled = new Promise(resolve => {
        function sample() {
          const root = document.querySelector(".werdy-root");
          if (!root) return requestAnimationFrame(sample);
          const style = getComputedStyle(root);
          resolve(style.display === "flex" && style.backgroundColor !== "rgba(0, 0, 0, 0)");
        }
        requestAnimationFrame(sample);
      });
    });
    // The update toast is a fixed bar above the bottom navigation. When it
    // shows up it can sit on top of a control and make a click time out (it
    // did once in CI). Dismiss it like a reader would, and say so in the log,
    // so a toast that appears on a first visit is noticed and not hidden.
    await page.addLocatorHandler(page.locator("#update-toast"), async (toast) => {
      console.warn(`${engine}: the update toast appeared during the run, dismissing it`);
      await toast.getByRole("button", { name: /تنبيه التحديث|Dismiss update notice/ }).click();
    });
    // Hold the app bundle so a fast runner can inspect the initial document.
    let resumeBundle;
    network.bundleGate = new Promise((resolve) => { resumeBundle = resolve; });
    await page.goto(`${base}/?demo`, { waitUntil: "commit" });
    try {
      await page.waitForSelector("#main", { state: "attached" });
      await checkHomeIcon(page);
      const initial = await page.evaluate(() => ({
        background: getComputedStyle(document.documentElement).backgroundColor,
        styles: [...document.querySelectorAll('head link[rel="stylesheet"]')].map(link => link.href),
      }));
      if (initial.background !== "rgb(16, 19, 24)" ||
          !["tokens", "app"].every(name => initial.styles.some(url => new URL(url).pathname.includes("/" + name + "-")))) {
        throw new Error("The initial dark document must have its background and both stylesheets before WASM starts");
      }
    } finally {
      resumeBundle();
    }
    await checkFirstAppFrame(page);
    const viewport = await page.evaluate(() => ({
      ios: CSS.supports("-webkit-touch-callout", "none"),
      cover: document.querySelector('meta[name="viewport"]').content.includes("viewport-fit=cover"),
    }));
    if (viewport.ios !== viewport.cover) failures.push(`${engine}: unexpected viewport fit`);
    await checkPalette(page);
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
      for (const problem of await gridProblems(page, period.days)) {
        failures.push(`${engine}, ${period.name}: ${problem}`);
      }
      await checkReportRows(page, ".report-slots");
    }
    await checkNavigation(page);
    await checkCohortNavigation(page);
    await checkLocation(page);
    await checkHabitRows(browser, device, base);
    await checkAdhkar(browser, device, base);
    await checkOffline(page, network, server);
  } catch (error) {
    failures.push(`${engine}: ${error.stack ?? error}`);
  } finally {
    server.close();
    server.closeAllConnections();
    await browser?.close();
  }
  return failures;
}

async function main() {
  const watchdog = setTimeout(() => {
    console.error("browser smoke: stopped after the time limit");
    process.exit(1);
  }, RUN_LIMIT_MS);
  const failures = [];
  try {
    const results = await Promise.allSettled(engines.map(check));
    for (const [index, result] of results.entries()) {
      if (result.status === "fulfilled") failures.push(...result.value);
      else failures.push(`${engines[index]}: ${result.reason?.stack ?? result.reason}`);
    }
  } finally {
    clearTimeout(watchdog);
  }
  if (failures.length > 0) {
    console.error(`browser smoke failed:\n${failures.join("\n")}`);
    process.exit(1);
  }
  console.log(`browser smoke passed in ${engines.join(", ")}`);
}

main().catch((error) => {
  console.error(`browser smoke failed: ${error.stack ?? error}`);
  process.exit(1);
});

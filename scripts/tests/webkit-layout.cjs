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

async function checkWeights(browser, device, base) {
  const languages = [
    {
      appearance: "اللغة والمظهر", deed: "صلاة الفجر في وقتها", weight: "الوزن", digits: "١٢٣٤٥",
      note: "كل عمل يُحسب بحسب وزنه.",
      reportNote: "يُحسب كل عمل بالوزن الساري في يومه، بما فيه الوزن الذي يحدّده المشرف.",
    },
    {
      appearance: "Language and theme", deed: "Fajr on time", weight: "Weight", digits: "12345",
      note: "Each deed counts by its weight.",
      reportNote: "Each deed counts by its weight on that day, including any weight set by a mentor.",
    },
  ];
  const phone = playwright.devices[device];
  for (const [index, language] of languages.entries()) {
    const page = await browser.newPage({ ...phone, viewport: { ...phone.viewport, width: 320 } });
    try {
      await page.clock.setFixedTime(new Date("2026-12-08T12:00:00Z"));
      await page.goto(`${base}/?demo`);
      const tabs = page.locator(".bottom-nav button");
      await tabs.last().click();
      await page.getByRole("button", { name: /اللغة والمظهر/ }).click();
      await page.locator('input[name="settings-language"]').nth(index).check();
      await page.locator('input[name="settings-digits"]').nth(1 - index).check();
      await page.getByRole("heading", { name: language.appearance, exact: true }).waitFor();

      const today = page.locator(".today-card");
      const dayScore = today.locator(".today-score");
      const todayNote = today.getByText(language.note, { exact: true });
      const reportNote = page.locator(".report-headline").getByText(language.reportNote, { exact: true });
      const todayButton = today.locator('.week-ribbon-day[data-today="true"]');
      const yesterday = today.locator('.week-ribbon-day[data-today="false"]').last();
      await tabs.first().tap();
      await yesterday.tap();
      const priorScore = await dayScore.innerText();
      await todayNote.waitFor({ state: "hidden" });

      await tabs.nth(2).tap();
      const deed = page.locator(".deeds-row-main").filter({ hasText: language.deed });
      await deed.tap();
      const field = page.getByRole("group", { name: language.weight, exact: true });
      const chips = field.getByRole("button");
      await chips.first().waitFor();
      const digits = [...language.digits];
      const labels = await chips.allTextContents();
      if (labels.length !== digits.length || labels.some((label, i) => label !== digits[i])) {
        throw new Error(`Unexpected ${language.weight} choices: ${labels}`);
      }
      const option = digit => field.getByRole("button", {
        name: new RegExp(`^${language.weight} \\u2068?${digit}\\u2069?$`),
      });
      const selected = field.getByRole("button", { pressed: true });
      await selected.and(option(digits[0])).waitFor();

      for (const colorScheme of ["light", "dark"]) {
        await page.emulateMedia({ colorScheme });
        const { normalRows, enlargedRows } = await chips.evaluateAll(buttons => {
          const countRows = () => {
            const rows = new Set();
            for (const button of buttons) {
              const box = button.getBoundingClientRect();
              if (box.width < 48 || box.height < 48 || box.left < 0 ||
                  box.right > document.documentElement.clientWidth ||
                  getComputedStyle(button).touchAction !== "manipulation") {
                throw new Error("A weight choice is too small or outside the phone");
              }
              rows.add(Math.round(box.top));
            }
            return rows.size;
          };
          const normalRows = countRows();
          // Enlarge the labels to exercise wrapping without changing target size.
          for (const button of buttons) button.style.fontSize = "250%";
          const enlargedRows = countRows();
          for (const button of buttons) button.style.removeProperty("font-size");
          return { normalRows, enlargedRows };
        });
        if (normalRows !== 1 || enlargedRows < 2) {
          throw new Error(`${language.weight} ${colorScheme}: expected one row at normal size and wrapping with enlarged text`);
        }
      }

      for (const digit of digits.slice(1)) {
        const choice = option(digit);
        await choice.tap();
        await selected.and(choice).waitFor();
        if (await selected.count() !== 1) throw new Error("Several weights are selected");
      }
      await page.locator(".editor-header .primary-button").tap();
      await deed.tap();
      await selected.and(option(digits[4])).waitFor();

      await tabs.first().tap();
      const current = today.locator('[aria-current="date"]');
      await todayButton.tap();
      await current.and(todayButton).waitFor();
      await todayNote.waitFor({ state: "hidden" });
      await yesterday.tap();
      await current.and(yesterday).waitFor();
      if (await dayScore.innerText() !== priorScore) throw new Error("Weight edit changed yesterday's score");
      await todayNote.waitFor({ state: "hidden" });
      await tabs.nth(1).tap();
      await page.locator(".report-headline .report-score").waitFor();
      await reportNote.waitFor({ state: "hidden" });

      // A deed's new weight first appears in finished scores on the next day.
      await page.clock.setFixedTime(new Date("2026-12-09T12:00:00Z"));
      await page.reload();
      await yesterday.tap();
      await todayNote.waitFor();
      await tabs.nth(1).tap();
      await reportNote.waitFor();
    } finally {
      await page.close();
    }
  }
}

async function openDeedRow(page, slot, name) {
  const section = page.locator(`#slot-${slot}`);
  const toggle = section.locator(".slot-toggle");
  if (await toggle.getAttribute("aria-expanded") === "false") await toggle.tap();
  const row = section.getByRole("group", { name, exact: true });
  await row.waitFor();
  return row;
}

async function checkCatchUpLayout(page, row, language, caughtUp) {
  const themes = language === "ar" ? ["light", "dark"] : ["dark", "light"];
  for (const colorScheme of themes) {
    await page.emulateMedia({ colorScheme });
    const problem = await row.evaluate((element, caughtUp) => {
      const marks = [...element.querySelectorAll(".deed-controls .mark-button")];
      const extra = [...element.querySelectorAll(".deed-note-button, .sheet-catch-up")];
      const badges = [...element.querySelectorAll(".sheet-caught-up, .late-sign")];
      if (marks.length !== 3) return "missing mark controls";
      const targets = [...marks, ...extra].map(item => item.getBoundingClientRect());
      const [missed, partial, done] = targets;
      if (missed.left >= partial.left || partial.left >= done.left) return "mark order changed";
      if (targets.some(box => box.width < 44 || box.height < 44)) return "a tap target is too small";
      const boxes = [...targets, ...badges.map(item => item.getBoundingClientRect())];
      const width = document.documentElement.clientWidth;
      if (boxes.some(box => box.width <= 0 || box.height <= 0 || box.left < 0 || box.right > width)) {
        return "a control or badge is outside the phone";
      }
      for (const [index, box] of boxes.entries()) {
        if (boxes.slice(index + 1).some(other =>
          box.left < other.right && other.left < box.right &&
          box.top < other.bottom && other.top < box.bottom
        )) return "controls or badges overlap";
      }
      const action = element.querySelector(".sheet-catch-up");
      if (!caughtUp && (!action || getComputedStyle(action).touchAction !== "manipulation")) {
        return "catch up touch action changed";
      }
      return null;
    }, caughtUp);
    if (problem) throw new Error(`${language} ${colorScheme}, caught up ${caughtUp}: ${problem}`);
  }
}

function catchUpScore(text) {
  const digits = text.replace(/[٠-٩]/g, digit => String(digit.charCodeAt(0) - "٠".charCodeAt(0)));
  return Number(digits.match(/[0-9]+/)?.[0]);
}

async function checkCatchUp(browser, device, base) {
  const languages = [
    {
      code: "ar", fajr: "صلاة الفجر في وقتها", dhuhr: "صلاة الظهر في وقتها", asr: "صلاة العصر في وقتها",
      allow: "السماح بتدارك أمس", action: "تدارك صلاة الفجر في وقتها من أمس", status: "تم تداركه اليوم", late: "أضيف لاحقًا",
    },
    {
      code: "en", fajr: "Fajr on time", dhuhr: "Dhuhr on time", asr: "Asr on time",
      allow: "Allow catching up yesterday", action: "Catch up Fajr on time from yesterday", status: "Caught up today", late: "Added later",
    },
  ];
  const phone = playwright.devices[device];
  for (const language of languages) {
    const page = await browser.newPage({ ...phone, viewport: { ...phone.viewport, width: 320 } });
    try {
      await page.clock.setFixedTime(new Date("2026-12-08T12:00:00Z"));
      await page.goto(`${base}/?demo`);
      const tabs = page.locator(".bottom-nav button");
      if (language.code === "en") {
        await tabs.last().tap();
        await page.getByRole("button", { name: /اللغة والمظهر/ }).tap();
        await page.locator('input[name="settings-language"]').nth(1).check();
      }
      await page.locator(`.werdy-root[lang="${language.code}"]`).waitFor();
      await tabs.nth(2).tap();
      const editAsr = page.locator(".deeds-row-main").filter({ hasText: language.asr });
      const allow = page.getByRole("checkbox", { name: language.allow, exact: true });
      await editAsr.tap();
      await allow.waitFor();
      if (!(await allow.isChecked())) throw new Error(`${language.code}: catch up starts off`);
      await allow.uncheck();
      await page.locator(".editor-header .primary-button").tap();
      await editAsr.tap();
      await allow.waitFor();
      if (await allow.isChecked()) throw new Error(`${language.code}: catch up switch did not stay off`);

      await tabs.first().tap();
      const deeds = [["fajr", "missed"], ["dhuhr", "done"], ["asr", "partial"]];
      for (const [slot, kind] of deeds) {
        const row = await openDeedRow(page, slot, language[slot]);
        await row.locator(`button[data-kind="${kind}"]`).tap();
      }
      await page.locator(".sheet-catch-up").first().waitFor({ state: "hidden" });

      // Move through Fajr and select yesterday's finished sheet.
      await page.clock.setFixedTime(new Date("2026-12-09T12:00:00Z"));
      await page.reload();
      const pastDays = page.locator('.week-ribbon-day[data-today="false"]');
      const current = page.locator('.week-ribbon-day[aria-current="date"]');
      const yesterday = pastDays.last();
      await yesterday.tap();
      await current.and(yesterday).waitFor();
      for (const [slot, kind] of deeds.slice(1)) {
        const row = await openDeedRow(page, slot, language[slot]);
        await row.locator(`button[data-kind="${kind}"][aria-pressed="true"]`).waitFor();
        if (await row.locator(".sheet-catch-up").count()) {
          throw new Error(`${language.code}: catch up offered for ${slot}`);
        }
      }

      const row = await openDeedRow(page, "fajr", language.fajr);
      const partialRow = await openDeedRow(page, "asr", language.asr);
      const rowTint = deed => deed.evaluate(element => getComputedStyle(element).borderInlineStartColor);
      const missedMark = row.locator('button[data-kind="missed"][aria-pressed="true"]');
      await missedMark.waitFor();
      const score = page.locator(".today-score");
      const before = catchUpScore(await score.innerText());
      const action = row.getByRole("button").and(row.locator(".sheet-catch-up"));
      await action.waitFor();
      const label = await action.getAttribute("aria-label");
      if (label?.replace(/[\u2068\u2069]/g, "") !== language.action) {
        throw new Error(`${language.code}: unexpected catch up label: ${label}`);
      }
      await checkCatchUpLayout(page, row, language.code, false);
      if (await rowTint(row) === await rowTint(partialRow)) {
        throw new Error(`${language.code}: missed and partial rows have the same color before catch up`);
      }
      const status = row.locator(".sheet-caught-up");
      const late = row.locator(".late-sign");
      await action.tap();
      if (await status.innerText() !== language.status || await late.innerText() !== language.late) {
        throw new Error(`${language.code}: catch up status or added later sign is wrong`);
      }
      await action.waitFor({ state: "hidden" });
      await missedMark.waitFor();
      await checkCatchUpLayout(page, row, language.code, true);
      if (await rowTint(row) !== await rowTint(partialRow)) {
        throw new Error(`${language.code}: catch up should color the missed row as partial`);
      }
      const raisedScore = await score.innerText();
      if (!(catchUpScore(raisedScore) > before)) {
        throw new Error(`${language.code}: catch up did not raise yesterday's score`);
      }

      await page.clock.setFixedTime(new Date("2026-12-10T12:00:00Z"));
      await page.reload();
      const older = pastDays.nth(-2);
      await older.tap();
      await current.and(older).waitFor();
      await openDeedRow(page, "fajr", language.fajr);
      await openDeedRow(page, "asr", language.asr);
      await late.waitFor();
      await action.waitFor({ state: "hidden" });
      await status.waitFor({ state: "hidden" });
      if (await score.innerText() !== raisedScore) throw new Error(`${language.code}: catch up score lost on reload`);
      if (await rowTint(row) !== await rowTint(partialRow)) throw new Error(`${language.code}: catch up color lost on reload`);
    } finally {
      await page.close();
    }
  }
}

async function checkTuningLayout(section, selector, language) {
  const problem = await section.evaluate((element, selector) => {
    const bounds = element.getBoundingClientRect();
    const width = document.documentElement.clientWidth;
    for (const control of element.querySelectorAll(selector)) {
      const box = control.getBoundingClientRect();
      const style = getComputedStyle(control);
      if (box.width <= 0 || box.height <= 0 ||
          box.left < Math.max(0, bounds.left) - 1 || box.right > Math.min(width, bounds.right) + 1 ||
          control.scrollWidth > control.clientWidth + 1) {
        return `outside the available width: ${control.textContent}`;
      }
      if (control.matches("button, summary") && !control.matches(":disabled") &&
          (box.width < 44 || box.height < 44 || style.touchAction !== "manipulation")) {
        return `too small for touch: ${control.textContent}`;
      }
      if (control.matches('button[aria-pressed="true"]:disabled') && Number(style.opacity) < 1) {
        return "the selected locked weight is dimmed";
      }
    }
    return null;
  }, selector);
  if (problem) throw new Error(`${language} tuning layout: ${problem}`);
}

async function checkStudentPins(page, language) {
  // No account signs in for demo mode. Supply the same stored history a pull writes.
  await page.evaluate(() => {
    const key = "werdy.demo.records";
    const records = JSON.parse(localStorage.getItem(key));
    records.owner_deeds = {};
    records.pin_events = {};
    // Quran reading is a locked Support deed in the demo.
    for (const starter of ["fajr_on_time", "quran_reading"]) {
      const { deed_id } = records.starter_keys.find(({ key }) => key === starter);
      records.owner_deeds[deed_id] = records.deeds.find(({ id }) => id === deed_id);
      records.pin_events[deed_id] = [{
        from_day: Math.floor(Date.UTC(2026, 11, 8) / 86_400_000),
        weight: { set: 5 },
        catch_up: { set: false },
        by: "demo-support",
        at: Date.UTC(2026, 11, 8, 11, 30),
      }];
    }
    localStorage.setItem(key, JSON.stringify(records));
  });
  await page.reload();
  await page.locator(".bottom-nav button").nth(2).tap();
  const lockedPins = page.locator(".deeds-pin-notes");
  await lockedPins.locator(".editor-pin-note").nth(1).waitFor();
  await checkTuningLayout(lockedPins, ".editor-pin-note", language.code);
  await page.locator(".deeds-row-main").filter({ hasText: language.deed }).tap();
  const weight = page.locator(".weight-field");
  const selected = weight.getByRole("button", { pressed: true });
  const catchUp = page.locator(".editor-catch-up-field");
  const toggle = catchUp.getByRole("checkbox");
  await weight.locator(".editor-pin-note").waitFor();
  await catchUp.locator(".editor-pin-note").waitFor();
  if (!(await selected.isDisabled()) || !(await toggle.isDisabled()) ||
      (await selected.innerText()) !== language.five || await toggle.isChecked()) {
    throw new Error(`${language.code}: pinned editor fields lost their read only values`);
  }
  await checkTuningLayout(weight, ".weight-chip, .editor-pin-note", language.code);
  await checkTuningLayout(catchUp, ".editor-pin-note", language.code);
}

async function checkMentorTuning(page, language) {
  await page.locator(".bottom-nav button").nth(3).tap();
  await page.locator(".support-tab").nth(1).tap();
  await page.locator(".settings-list button.settings-link").first().tap();
  await page.locator("button.cohort-student").first().tap();
  const tuning = page.locator(".cohort-tuning");
  await tuning.locator(":scope > summary").tap();
  const deed = tuning.locator(".cohort-tune-deed").first();
  await deed.locator(":scope > summary").tap();
  const weight = deed.locator(".weight-chip").last();
  const toggle = deed.getByRole("switch");
  const initial = await toggle.getAttribute("aria-checked");
  await weight.tap();
  await weight.and(deed.getByRole("button", { pressed: true })).waitFor();
  await toggle.tap();
  await toggle.and(deed.locator(`[aria-checked="${initial === "true" ? "false" : "true"}"]`)).waitFor();

  const release = deed.locator(".cohort-tune-release");
  await release.nth(1).waitFor();
  await checkTuningLayout(tuning, "summary", language.code);
  await checkTuningLayout(deed, "button", language.code);
  await release.first().tap();
  await release.nth(1).waitFor({ state: "hidden" });
  await release.first().tap();
  await toggle.and(deed.locator(`[aria-checked="${initial}"]`)).waitFor();
}

async function checkMentorPins(browser, device, base) {
  const phone = playwright.devices[device];
  const languages = [
    { code: "ar", deed: "صلاة الفجر في وقتها", five: "٥", colorScheme: "light" },
    { code: "en", deed: "Fajr on time", five: "5", colorScheme: "dark" },
  ];
  for (const language of languages) {
    const page = await browser.newPage({
      ...phone, viewport: { ...phone.viewport, width: 320 }, colorScheme: language.colorScheme,
    });
    try {
      await page.clock.setFixedTime(new Date("2026-12-08T12:00:00Z"));
      await page.goto(`${base}/?demo`);
      await page.locator(".bottom-nav button").last().tap();
      await page.getByRole("button", { name: /اللغة والمظهر/ }).tap();
      if (language.code === "en") await page.locator('input[name="settings-language"]').nth(1).check();
      await page.locator('input[name="settings-digits"]').nth(language.code === "ar" ? 1 : 0).check();
      await page.locator(`.werdy-root[lang="${language.code}"]`).waitFor();
      await checkStudentPins(page, language);
      await checkMentorTuning(page, language);
    } finally {
      await page.close();
    }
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
    // The top bead, bend of the check, and solid green corner of the brand mark.
    for (const [x, y, expected] of [[90, 53, [255, 255, 255, 255]], [87, 101, [255, 255, 255, 255]], [0, 0, [15, 92, 69, 255]]]) {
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
    await checkWeights(browser, device, base);
    await checkCatchUp(browser, device, base);
    await checkMentorPins(browser, device, base);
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

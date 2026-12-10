import assert from "node:assert/strict";
import { test } from "node:test";

import { parseSha256, pickStableApk, releasesPageUrl, resolveStableApk } from "./release.mjs";

const SUM_A = "a".repeat(64);
const SUM_B = "b".repeat(64);

function notes(sum) {
  const checksum = sum === null ? "" : `\nSHA-256: \`${sum}\`\n`;
  return `## English\n\nDownload the file.\n${checksum}`;
}

function release(version, over = {}) {
  // Pass null for sum or size to leave it out (a default would replace undefined).
  const { apk = true, sum = SUM_A, size = 41_234_567, ...rest } = over;
  return {
    tag_name: `v${version}`,
    html_url: `https://github.com/Ahmed-Ahmed16/werdy/releases/tag/v${version}`,
    draft: false,
    prerelease: false,
    published_at: "2026-12-01T10:00:00Z",
    body: notes(sum),
    assets: apk
      ? [
          {
            name: `werdy-${version}.apk`,
            state: "uploaded",
            ...(size === null ? {} : { size }),
            browser_download_url: `https://github.com/Ahmed-Ahmed16/werdy/releases/download/v${version}/werdy-${version}.apk`,
          },
        ]
      : [],
    ...rest,
  };
}

function okFetch(body) {
  return async () => ({ ok: true, status: 200, json: async () => body });
}

test("no releases gives none", async () => {
  assert.deepEqual(await resolveStableApk({ fetch: okFetch([]) }), { status: "none" });
});

test("only pre releases gives none (v0.1.2 marked pre release)", async () => {
  const result = await resolveStableApk({
    fetch: okFetch([release("0.1.2", { prerelease: true }), release("0.1.1", { prerelease: true })]),
  });
  assert.deepEqual(result, { status: "none" });
});

test("a newer draft is ignored", async () => {
  const result = await resolveStableApk({
    fetch: okFetch([
      release("0.2.0", { draft: true, published_at: null, created_at: "2026-12-09T00:00:00Z" }),
      release("0.1.0"),
    ]),
  });
  assert.equal(result.status, "stable");
  assert.equal(result.version, "0.1.0");
});

test("a newer pre release is ignored in favour of an older stable one", () => {
  const result = pickStableApk([
    release("0.3.0", { prerelease: true, published_at: "2026-12-09T00:00:00Z" }),
    release("0.2.0", { published_at: "2026-12-01T00:00:00Z" }),
  ]);
  assert.equal(result.version, "0.2.0");
});

test("with two stable releases the newest wins, whatever the list order", () => {
  const older = release("0.1.0", { published_at: "2026-11-01T00:00:00Z", sum: SUM_A });
  const newer = release("0.2.0", { published_at: "2026-12-01T00:00:00Z", sum: SUM_B });
  for (const list of [[older, newer], [newer, older]]) {
    const result = pickStableApk(list);
    assert.equal(result.version, "0.2.0");
    assert.equal(result.sha256, SUM_B);
  }
});

test("a stable release without an APK is skipped", () => {
  const result = pickStableApk([
    release("0.2.0", { apk: false, published_at: "2026-12-05T00:00:00Z" }),
    release("0.1.0", { published_at: "2026-11-01T00:00:00Z" }),
  ]);
  assert.equal(result.version, "0.1.0");
});

test("a stable release without an APK alone gives none", () => {
  assert.deepEqual(pickStableApk([release("0.2.0", { apk: false })]), { status: "none" });
});

test("an asset that is not werdy-<version>.apk does not count", () => {
  const odd = release("0.2.0");
  odd.assets[0].name = "other-0.2.0.apk";
  assert.deepEqual(pickStableApk([odd]), { status: "none" });
  const aab = release("0.2.0");
  aab.assets[0].name = "werdy-0.2.0.aab";
  assert.deepEqual(pickStableApk([aab]), { status: "none" });
});

test("a stable release gives version, date, url, size and checksum", () => {
  const result = pickStableApk([release("0.1.2", { published_at: "2026-12-10T08:30:00Z" })]);
  assert.deepEqual(result, {
    status: "stable",
    version: "0.1.2",
    tag: "v0.1.2",
    publishedAt: "2026-12-10T08:30:00Z",
    downloadUrl: "https://github.com/Ahmed-Ahmed16/werdy/releases/download/v0.1.2/werdy-0.1.2.apk",
    sizeBytes: 41_234_567,
    sha256: SUM_A,
    releaseUrl: "https://github.com/Ahmed-Ahmed16/werdy/releases/tag/v0.1.2",
  });
});

test("notes without a checksum give no checksum", () => {
  const result = pickStableApk([release("0.1.2", { sum: null })]);
  assert.equal(result.status, "stable");
  assert.equal(result.sha256, null);
});

test("a body that is missing gives no checksum", () => {
  const result = pickStableApk([release("0.1.2", { body: null })]);
  assert.equal(result.sha256, null);
});

test("parseSha256 never returns a wrong or partial checksum", () => {
  assert.equal(parseSha256("SHA-256: `{sha256}`"), null);
  assert.equal(parseSha256(`SHA-256: \`${"a".repeat(63)}\``), null);
  assert.equal(parseSha256(`SHA-256: \`${"a".repeat(65)}\``), null);
  assert.equal(parseSha256(`SHA-256: \`${"g".repeat(64)}\``), null);
  assert.equal(parseSha256(`The old SHA-256: \`${SUM_A}\` is gone`), null);
  assert.equal(parseSha256(""), null);
  assert.equal(parseSha256(undefined), null);
});

test("parseSha256 reads the workflow line and lowercases it", () => {
  assert.equal(parseSha256(`text\nSHA-256: \`${SUM_A}\`\n`), SUM_A);
  assert.equal(parseSha256(`SHA-256: ${SUM_A}`), SUM_A);
  assert.equal(parseSha256(`SHA-256: \`${"AB".repeat(32)}\``), "ab".repeat(32));
  assert.equal(parseSha256(`a\r\nSHA-256: \`${SUM_A}\`\r\n`), SUM_A);
});

test("a missing or bad size gives null, not a wrong number", () => {
  assert.equal(pickStableApk([release("0.1.2", { size: null })]).sizeBytes, null);
  assert.equal(pickStableApk([release("0.1.2", { size: 0 })]).sizeBytes, null);
  assert.equal(pickStableApk([release("0.1.2", { size: "big" })]).sizeBytes, null);
});

test("a download url that is not on github.com is not offered", () => {
  const bad = release("0.1.2");
  bad.assets[0].browser_download_url = "https://evil.example/werdy-0.1.2.apk";
  assert.deepEqual(pickStableApk([bad]), { status: "none" });
});

test("an asset that is not fully uploaded is skipped", () => {
  const partial = release("0.1.2");
  partial.assets[0].state = "starter";
  assert.deepEqual(pickStableApk([partial]), { status: "none" });
});

test("an API error status gives unknown with the releases page", async () => {
  const result = await resolveStableApk({ fetch: async () => ({ ok: false, status: 403, json: async () => ({}) }) });
  assert.deepEqual(result, { status: "unknown", fallbackUrl: releasesPageUrl() });
});

test("a network error gives unknown and does not throw", async () => {
  const result = await resolveStableApk({
    fetch: async () => {
      throw new TypeError("fetch failed");
    },
  });
  assert.equal(result.status, "unknown");
  assert.equal(result.fallbackUrl, "https://github.com/Ahmed-Ahmed16/werdy/releases");
});

test("a body that is not a list gives unknown", async () => {
  const result = await resolveStableApk({ fetch: okFetch({ message: "Not Found" }) });
  assert.equal(result.status, "unknown");
});

test("a body that is not JSON gives unknown", async () => {
  const result = await resolveStableApk({
    fetch: async () => ({
      ok: true,
      status: 200,
      json: async () => {
        throw new SyntaxError("Unexpected token");
      },
    }),
  });
  assert.equal(result.status, "unknown");
});

test("junk entries in the list do not crash the resolver", () => {
  const result = pickStableApk([null, 42, "x", {}, { assets: "none" }, release("0.1.0")]);
  assert.equal(result.version, "0.1.0");
});

test("the token goes in an Authorization header only when given", async () => {
  const seen = [];
  const spy = async (url, init) => {
    seen.push({ url, headers: init.headers });
    return { ok: true, status: 200, json: async () => [] };
  };
  await resolveStableApk({ fetch: spy });
  await resolveStableApk({ fetch: spy, token: "tok" });
  assert.equal(seen[0].headers.Authorization, undefined);
  assert.equal(seen[1].headers.Authorization, "Bearer tok");
  assert.equal(seen[0].url, "https://api.github.com/repos/Ahmed-Ahmed16/werdy/releases?per_page=100&page=1");
});

function pagedFetch(pages) {
  const asked = [];
  const fetchPage = async (url) => {
    asked.push(url);
    const page = Number(new URL(url).searchParams.get("page"));
    const body = pages[page - 1];
    if (body === "error") return { ok: false, status: 500, json: async () => ({}) };
    return { ok: true, status: 200, json: async () => body ?? [] };
  };
  return { fetchPage, asked };
}

const preReleases = (count) =>
  Array.from({ length: count }, (_, i) => release(`0.9.${i}`, { prerelease: true }));

test("a stable APK on page two is found behind a full page of pre releases", async () => {
  const { fetchPage, asked } = pagedFetch([preReleases(100), [release("0.1.0")]]);
  const result = await resolveStableApk({ fetch: fetchPage });
  assert.equal(result.version, "0.1.0");
  assert.equal(asked.length, 2);
});

test("a short page ends the search without asking for more", async () => {
  const { fetchPage, asked } = pagedFetch([preReleases(3)]);
  assert.deepEqual(await resolveStableApk({ fetch: fetchPage }), { status: "none" });
  assert.equal(asked.length, 1);
});

test("a later page that fails gives unknown, not none", async () => {
  const { fetchPage } = pagedFetch([preReleases(100), "error"]);
  assert.equal((await resolveStableApk({ fetch: fetchPage })).status, "unknown");
});

test("the search stops after a few pages", async () => {
  const { fetchPage, asked } = pagedFetch(Array.from({ length: 9 }, () => preReleases(100)));
  assert.deepEqual(await resolveStableApk({ fetch: fetchPage }), { status: "none" });
  assert.equal(asked.length, 5);
});

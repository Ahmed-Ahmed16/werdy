// Release resolver for the Get werdy page (spec #382, decision 0065).
//
// It asks the GitHub REST API for the repo's releases and answers one
// question: which stable Android build may the site offer? It never throws.
// A network or API error gives "unknown", so a GitHub hiccup cannot break
// the site build.
//
// Result shapes:
//   { status: "stable", version, tag, publishedAt, downloadUrl, sizeBytes,
//     sha256, releaseUrl }   sha256 and sizeBytes are null when not known.
//   { status: "none" }       no stable release has an APK yet.
//   { status: "unknown", fallbackUrl }   GitHub did not answer.

export const REPO = "Ahmed-Ahmed16/werdy";

const API_ROOT = "https://api.github.com";
const REQUEST_TIMEOUT_MS = 10_000;
const PAGE_SIZE = 100;
const MAX_PAGES = 5;

// The release workflow names the file werdy-<version>.apk, for example
// werdy-0.1.2.apk. The version part is a plain semver.
const APK_NAME = /^werdy-(\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?)\.apk$/;

// The workflow writes: SHA-256: `<64 hex digits>`
const SHA_LINE = /^SHA-256:[ \t]*`?([0-9a-fA-F]{64})(?![0-9a-fA-F])`?[ \t]*$/m;

export function releasesPageUrl(repo = REPO) {
  return `https://github.com/${repo}/releases`;
}

/**
 * Read the SHA-256 from release notes. Returns the lowercase hex string, or
 * null when the notes have no checksum line or the line is not a real
 * checksum (for example an unfilled placeholder). Never returns a guess.
 */
export function parseSha256(notes) {
  if (typeof notes !== "string") return null;
  const match = SHA_LINE.exec(notes);
  return match ? match[1].toLowerCase() : null;
}

function publishTime(release) {
  const time = Date.parse(release.published_at ?? release.created_at ?? "");
  return Number.isNaN(time) ? Number.NEGATIVE_INFINITY : time;
}

function findApk(release) {
  if (!Array.isArray(release.assets)) return null;
  for (const asset of release.assets) {
    if (!asset || typeof asset.name !== "string") continue;
    if (asset.state !== undefined && asset.state !== "uploaded") continue;
    const match = APK_NAME.exec(asset.name);
    if (!match) continue;
    const url = asset.browser_download_url;
    if (typeof url !== "string" || !url.startsWith("https://github.com/")) continue;
    return { asset, version: match[1], url };
  }
  return null;
}

/**
 * Pick the newest stable release that has a werdy-<version>.apk asset from a
 * list of GitHub release objects. Drafts and pre releases are ignored.
 * Returns a "stable" result or { status: "none" }.
 */
export function pickStableApk(releases) {
  const candidates = [];
  for (const release of releases) {
    if (!release || typeof release !== "object") continue;
    if (release.draft === true || release.prerelease === true) continue;
    const apk = findApk(release);
    if (apk) candidates.push({ release, apk });
  }
  if (candidates.length === 0) return { status: "none" };

  candidates.sort((a, b) => publishTime(b.release) - publishTime(a.release));
  const { release, apk } = candidates[0];
  const size = apk.asset.size;
  return {
    status: "stable",
    version: apk.version,
    tag: typeof release.tag_name === "string" ? release.tag_name : null,
    publishedAt: release.published_at ?? release.created_at ?? null,
    downloadUrl: apk.url,
    sizeBytes: Number.isSafeInteger(size) && size > 0 ? size : null,
    sha256: parseSha256(release.body),
    releaseUrl: typeof release.html_url === "string" ? release.html_url : null,
  };
}

/**
 * Ask GitHub for the releases and resolve the stable APK.
 *
 * @param {object} [options]
 * @param {string} [options.repo]   "owner/name", default the werdy repo.
 * @param {Function} [options.fetch] A fetch function; tests inject fixtures.
 * @param {string} [options.token]  Optional token, only raises the rate limit.
 */
export async function resolveStableApk({ repo = REPO, fetch: fetchFn = globalThis.fetch, token } = {}) {
  const unknown = { status: "unknown", fallbackUrl: releasesPageUrl(repo) };
  const timeout = new AbortController();
  const timer = setTimeout(() => timeout.abort(), REQUEST_TIMEOUT_MS);
  try {
    const headers = {
      Accept: "application/vnd.github+json",
      "X-GitHub-Api-Version": "2022-11-28",
    };
    if (token) headers.Authorization = `Bearer ${token}`;
    // Newest first. Keep reading pages until a stable APK turns up or the
    // list ends, so many newer pre releases cannot hide a stable one.
    for (let page = 1; page <= MAX_PAGES; page += 1) {
      const url = `${API_ROOT}/repos/${repo}/releases?per_page=${PAGE_SIZE}&page=${page}`;
      const response = await fetchFn(url, { headers, signal: timeout.signal });
      if (!response || !response.ok) return unknown;
      const releases = await response.json();
      if (!Array.isArray(releases)) return unknown;
      const found = pickStableApk(releases);
      if (found.status === "stable" || releases.length < PAGE_SIZE) return found;
    }
    return { status: "none" };
  } catch {
    return unknown;
  } finally {
    clearTimeout(timer);
  }
}

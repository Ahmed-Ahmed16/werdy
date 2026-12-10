// The stable APK the Get werdy page offers, resolved once per build and shared
// by both language pages. An optional GITHUB_TOKEN in the build environment
// only raises GitHub's rate limit; the site works without it.
import https from "node:https";

import { resolveStableApk } from "./release.mjs";

// A minimal fetch on node:https, with a fresh socket per request. Node's own
// fetch keeps a connection pool, and on Windows that made `astro build` crash
// at exit with a libuv assertion (exit code 127), even though the build
// itself had finished.
function httpsFetch(url, { headers, signal }) {
  return new Promise((resolve, reject) => {
    const request = https.get(url, { headers: { "User-Agent": "werdy-landing-build", ...headers }, agent: false, signal }, (response) => {
      const chunks = [];
      response.on("data", (chunk) => chunks.push(chunk));
      response.on("error", reject);
      response.on("end", () => {
        const body = Buffer.concat(chunks).toString("utf8");
        const status = response.statusCode ?? 0;
        resolve({ ok: status >= 200 && status < 300, status, json: async () => JSON.parse(body) });
      });
    });
    request.on("error", reject);
  });
}

export const stableApk = resolveStableApk({
  fetch: httpsFetch,
  token: process.env.GITHUB_TOKEN || undefined,
});

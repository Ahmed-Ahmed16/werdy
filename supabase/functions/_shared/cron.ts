// Helpers shared by the cron Edge Functions (flag-scan and push-send).
// This file has no Deno calls, so the Node tests can import it too.

/// pg_cron calls each function every minute and waits at most 55 seconds.
/// A run stops starting new work after this budget, so runs do not overlap.
export const RUN_BUDGET_MS = 50_000;
/// No single database call or push delivery may wait longer than this.
export const CALL_TIMEOUT_MS = 10_000;

export type RpcTarget = { url: string; key: string };

/// Checks the cron request: POST only, and the bearer token must equal the
/// shared secret. Returns the response to send back, or null when the request
/// may go on. The secret is compared in constant time.
export async function requireCronAuth(
  request: Request,
  secret: string | undefined,
  unavailable: string,
): Promise<Response | null> {
  if (request.method !== "POST") return new Response("Method not allowed", { status: 405 });
  if (!secret) return new Response(unavailable, { status: 500 });
  if (!await sameText(request.headers.get("Authorization") ?? "", `Bearer ${secret}`)) {
    return new Response("Unauthorized", { status: 401 });
  }
  return null;
}

/// Compares two strings in time that depends on neither of them. Both sides
/// are hashed first, so the length of the secret does not show either.
export async function sameText(given: string, expected: string): Promise<boolean> {
  const encoder = new TextEncoder();
  const [a, b] = await Promise.all([
    crypto.subtle.digest("SHA-256", encoder.encode(given)),
    crypto.subtle.digest("SHA-256", encoder.encode(expected)),
  ]);
  const left = new Uint8Array(a);
  const right = new Uint8Array(b);
  let difference = 0;
  for (let index = 0; index < left.length; index++) difference |= left[index] ^ right[index];
  return difference === 0;
}

/// Time left for a call, never more than CALL_TIMEOUT_MS and never below zero.
export function callTimeout(deadlineMs: number, nowMs: number): number {
  return Math.max(0, Math.min(CALL_TIMEOUT_MS, deadlineMs - nowMs));
}

/// Calls a database function through PostgREST with the service key. The call
/// is aborted after timeoutMs. A reply that is not 2xx throws.
export async function rpc(
  target: RpcTarget,
  name: string,
  body: object,
  timeoutMs: number = CALL_TIMEOUT_MS,
  fetcher: typeof fetch = fetch,
): Promise<Response> {
  const response = await fetcher(`${target.url}/rest/v1/rpc/${name}`, {
    method: "POST",
    headers: {
      apikey: target.key,
      Authorization: `Bearer ${target.key}`,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(timeoutMs),
  });
  if (!response.ok) throw new Error(`${name} failed with ${response.status}`);
  return response;
}

/// The message of an error, for logs. Never the error's data.
export function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "unknown error";
}

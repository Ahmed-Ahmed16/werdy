import init, { FlagScan } from "./generated/worker.js";
import { wasmBase64 } from "./generated/embedded.js";
import { scanBatch } from "./work.mjs";

let ready: ReturnType<typeof init> | undefined;

Deno.serve(async (request) => {
  if (request.method !== "POST") return new Response("Method not allowed", { status: 405 });
  const secret = Deno.env.get("PUSH_CRON_SECRET");
  if (!secret) return new Response("Flag scanner unavailable", { status: 500 });
  if (request.headers.get("Authorization") !== `Bearer ${secret}`) {
    return new Response("Unauthorized", { status: 401 });
  }

  try {
    const url = Deno.env.get("SUPABASE_URL");
    const key = Deno.env.get("SUPABASE_SERVICE_ROLE_KEY");
    if (!url || !key) throw new Error("Flag scanner credentials missing");
    ready ??= init({ module_or_path: Uint8Array.from(atob(wasmBase64), (char) => char.charCodeAt(0)) });
    await ready;
    const outcome = await scanBatch(async (name: string, body: object) => {
      const response = await fetch(`${url}/rest/v1/rpc/${name}`, {
        method: "POST",
        headers: { apikey: key, Authorization: `Bearer ${key}`, "Content-Type": "application/json" },
        body: JSON.stringify(body),
        signal: AbortSignal.timeout(10_000),
      });
      if (!response.ok) throw new Error(`${name} failed with ${response.status}`);
      return await response.text();
    }, { resume: (saved: string, input: string, planHash: string) => FlagScan.resume(saved, input, planHash) });
    return Response.json(outcome, { status: outcome.failed > 0 ? 500 : 200 });
  } catch {
    return new Response("Flag scanner failed", { status: 500 });
  }
});

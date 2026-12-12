import init, { FlagScan } from "./generated/worker.js";
import { wasmBase64 } from "./generated/embedded.js";
import { scanBatch } from "./work.mjs";
import { callTimeout, errorMessage, requireCronAuth, rpc, RUN_BUDGET_MS } from "../_shared/cron.ts";

let ready: ReturnType<typeof init> | undefined;

Deno.serve(async (request) => {
  const denied = await requireCronAuth(request, Deno.env.get("PUSH_CRON_SECRET"), "Flag scanner unavailable");
  if (denied) return denied;

  try {
    const deadline = Date.now() + RUN_BUDGET_MS;
    const url = Deno.env.get("SUPABASE_URL");
    const key = Deno.env.get("SUPABASE_SERVICE_ROLE_KEY");
    if (!url || !key) throw new Error("Flag scanner credentials missing");
    ready ??= init({ module_or_path: Uint8Array.from(atob(wasmBase64), (char) => char.charCodeAt(0)) });
    await ready;
    const outcome = await scanBatch(async (name: string, body: object) => {
      const response = await rpc({ url, key }, name, body, callTimeout(deadline, Date.now()));
      return await response.text();
    }, { resume: (saved: string, input: string) => FlagScan.resume(saved, input) });
    return Response.json(outcome, { status: outcome.failed > 0 ? 500 : 200 });
  } catch (error) {
    console.error("Flag scanner failed", errorMessage(error));
    return new Response("Flag scanner failed", { status: 500 });
  }
});

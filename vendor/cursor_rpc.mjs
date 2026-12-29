#!/usr/bin/env node
/**
 * MoonFall Cursor RPC helper — login status, models, and one-shot planner turns
 * via @cursor/sdk (compatible with Grok Build Auto / auto-smart).
 *
 * Usage:
 *   node cursor_rpc.mjs status
 *   node cursor_rpc.mjs models
 *   node cursor_rpc.mjs plan --model auto-smart --prompt "..." [--cwd PATH]
 */
import { Cursor, Agent } from "@cursor/sdk";
import { plannerMessage } from "./planner_message.mjs";
import { readFileSync, existsSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

function loadApiKey() {
  if (process.env.CURSOR_API_KEY) return process.env.CURSOR_API_KEY;
  const path = join(homedir(), ".cursor", "sdk", "auth.json");
  if (!existsSync(path)) return null;
  try {
    const raw = JSON.parse(readFileSync(path, "utf8"));
    return raw.apiKey || raw.api_key || raw.token || null;
  } catch {
    return null;
  }
}

function arg(name, fallback = null) {
  const i = process.argv.indexOf(name);
  if (i >= 0 && process.argv[i + 1]) return process.argv[i + 1];
  return fallback;
}

const cmd = process.argv[2] || "status";

if (cmd === "status") {
  const status = await Cursor.auth.status();
  const key = loadApiKey();
  console.log(JSON.stringify({ ...status, hasKey: Boolean(key) }));
  process.exit(0);
}

if (cmd === "logout") {
  await Cursor.auth.logout();
  console.log(JSON.stringify({ ok: true }));
  process.exit(0);
}

const apiKey = loadApiKey();
if (!apiKey) {
  console.error(JSON.stringify({ error: "not_logged_in" }));
  process.exit(2);
}

if (cmd === "me") {
  const me = await Cursor.me({ apiKey });
  console.log(JSON.stringify(me));
  process.exit(0);
}

if (cmd === "models") {
  const models = await Cursor.models.list({ apiKey });
  const ids = (models || []).map((m) => ({
    id: m.id,
    displayName: m.displayName || m.name || m.id,
  }));
  console.log(JSON.stringify({ models: ids }));
  process.exit(0);
}

if (cmd === "plan") {
  const requestedModel = arg("--model", "default");
  // Older MoonFall installs stored aliases removed from recent Cursor SDKs.
  const modelId = ["auto-smart", "auto", "demo"].includes(requestedModel) ? "default" : requestedModel;
  const prompt = arg("--prompt", "");
  const cwd = arg("--cwd", process.cwd());
  if (!prompt) {
    console.error(JSON.stringify({ error: "missing_prompt" }));
    process.exit(2);
  }

  const params = [];

  const agent = await Agent.create({
    apiKey,
    tools: [],
    model: { id: modelId, params },
    local: { cwd },
  });

  const imagePath = arg("--image", "");
  const message = plannerMessage(prompt, imagePath);
  const run = await agent.send(message);
  let text = "";
  for await (const event of run.stream()) {
    if (event.type === "assistant") {
      for (const block of event.message.content) {
        if (block.type === "text") text += block.text;
      }
    }
  }
  const result = await run.wait();
  console.log(
    JSON.stringify({
      status: result.status,
      text,
      result: result.result ?? null,
    }),
  );
  agent.close();
  process.exit(result.status === "error" ? 1 : 0);
}

console.error(JSON.stringify({ error: "unknown_cmd", cmd }));
process.exit(2);

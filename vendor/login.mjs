#!/usr/bin/env node
/**
 * MoonFall — Cursor / Grok Build browser login.
 * Prints OPEN_LOGIN_URL so the native host can open the browser (more reliable
 * than Node opening from a background spawn). Persists to ~/.cursor/sdk/auth.json.
 */
import { Cursor } from "@cursor/sdk";

const args = new Set(process.argv.slice(2));

if (args.has("status")) {
  const s = await Cursor.auth.status();
  console.log(JSON.stringify(s));
  process.exit(s.status === "logged-in" ? 0 : 2);
}

try {
  const result = await Cursor.auth.login({
    apiKeyName: "MoonFall",
    // Host opens the URL via mocida::open_url — Node often can't raise a browser
    // when spawned without a TTY / from a GUI tick.
    openBrowser: false,
    onLoginUrl: (url) => {
      console.log("OPEN_LOGIN_URL " + url);
      console.error("MoonFall: abra este link se o browser nao abriu:\n" + url);
    },
  });

  console.log(
    JSON.stringify({
      ok: true,
      email: result.email ?? null,
      apiKeyExpiresAtMs: result.apiKeyExpiresAtMs ?? null,
      authPath: process.env.HOME
        ? `${process.env.HOME}/.cursor/sdk/auth.json`
        : "~/.cursor/sdk/auth.json",
    }),
  );
} catch (err) {
  const message = err?.message || String(err);
  console.log(JSON.stringify({ ok: false, error: message }));
  console.error(message);
  process.exit(1);
}

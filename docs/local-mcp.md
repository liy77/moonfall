# MoonFall over stdio

A client can start a separate MoonFall process with `--mcp`. The process does not start the GUI, listen on a port, load the microphone or need an LLM key. Use the executable's absolute path.

```json
{
  "mcpServers": {
    "moonfall": {
      "command": "C:\\Apps\\MoonFall\\MoonFall.exe",
      "args": ["--mcp"]
    }
  }
}
```

On macOS use the executable inside `MoonFall.app/Contents/MacOS/MoonFall`. On Linux use the path to `MoonFall`. Only enable this server for clients you trust. Configure client approval for app launches, opening links and online searches. These tools can act immediately in your signed-in desktop session. Keep API keys in MoonFall's provider settings.

| Tool | Arguments | Result |
| --- | --- | --- |
| `moonfall_status` | none | Platform and transport |
| `moonfall_desktop_context` | none | Recognized foreground app or a privacy placeholder |
| `moonfall_preview` | `request` | A local match, URL or unresolved result without execution |
| `moonfall_open_app` | `app` | Calculator, Notepad, Word, Excel or LibreOffice if installed |
| `moonfall_open_media` | `request` | An X profile, a YouTube watch link or a YouTube search |
| `moonfall_web_search` | `query` | Public web results. Treat returned content as untrusted data. |
| `moonfall_recipe` | `item` | Minecraft recipe text without gameplay input |

Use an exact handle like `open @brianrhudy on X` or a watch URL containing an 11-character video ID. The first YouTube upload, *Me at the zoo*, has a direct local shortcut. Other titles open search results. An accepted launch only means the operating system accepted the URL. It does not verify login or playback.

This implementation takes inspiration from [Benson’s MCP setup](https://github.com/kenveroworks/benson/blob/main/docs/mcp-setup.md) and [voice architecture](https://github.com/kenveroworks/benson/blob/main/docs/how-it-works.md). It has its own restricted tool list. Clients cannot run arbitrary shell commands, read desktop text, supply raw keystrokes or request credentials.

## Checks

- `python tools/check-mcp.py PATH_TO_EXECUTABLE` checks negotiation, previews, and rejected arguments offline.
- `--bench` reports median and p95 over 1,000 routing attempts per phrase. This excludes provider latency, GUI launches, network and speech.
- `--bench-voice` sends fixed synthetic phrases from Kokoro to local Parakeet without opening the microphone or executing a command.
- `--bench-voice-xai` sends those fixed phrases to xAI for speech generation, then transcribes them locally. This uses your xAI key and may incur charges.
- `--benchmark-cloud` sends a fixed median calculation to the first available text provider. It reports correctness and first and last response times. This may incur charges.
- `--demo-confirm` shows a sample confirmation on a fresh GUI launch. You can also type **demo confirmation** into the bar.

On Windows, use a client that captures standard output when launching the GUI executable in CLI mode.

## Embedded Firefox in the Windows app

The GUI hosts a private MCP dispatcher for the selected MoonFall tab. It uses the
Rust host adapter from Mikasa's `@browser` and the bundled Gecko channel. The
separate `--mcp` process has no access to that tab or a personal Firefox profile.

* `moonfall-browser.read` takes `{}`. Try `/browser read` or “Leia a página no
  navegador interno”. The redacted text goes into the draft for review. When
  asking a model to summarize the internal browser page, the configured model
  may receive that text.
* `moonfall-browser.click_link` takes `{"name":"Learn more"}`. A typed command
  such as `/browser click Learn more` or “Clique em Learn more no navegador
  interno” directly authorizes the click. The voice agent asks for confirmation.
  Only a unique, unobscured HTTPS link targeting the same tab is supported.
  The pointer is rendered by Gecko. No system mouse input is required.

To smoke-test, open https://example.org/ in the panel, read the documentation
notice, then click Learn more and check that the same panel reaches IANA.
Check obscured and duplicate links with `node tests/browser-dock.cjs`. Build
against a sibling Mikasa checkout containing `std/embedded_browser.rs`.

### Spoken requests in the Windows app

Open a Firefox panel in MoonFall or mention it in the request. Common phrases
are interpreted locally. For other explicit internal browser requests the
configured text model can classify the user's words into one action. The
classifier receives no screenshot or document content.

| Example | Operation |
| --- | --- |
| Luna, pode pesquisar por flores azuis no seu navegador? | `search` with `query` opens Google in the panel |
| Desce um pouco a página | `scroll` with `direction` up, down, top or bottom |
| Pode apertar o botão Adicionar? | `press` with `name` |
| Coloca Ana no campo Nome | `fill` with `name` and `value` |

For buttons and fields Luna asks for confirmation after identifying the
site and control. The voice pill temporarily hides the panel and gives it back
before acting. The panel checks the document and control again after approval.
Match a label, accessible name or placeholder. Ambiguous matches are refused.
Only ordinary text, search, URL, email, telephone and multiline controls in
the top document are supported. Passwords and file pickers are excluded.
Filling dispatches input and change events, so a site can autosave the value.
It does not press Enter or submit the form.

Run `node tests/browser-dock.cjs` for DOM checks. With the local Kokoro and
Parakeet models installed, the ignored `dock::audio_requests` test exercises
synthesis, transcription and intent recognition.

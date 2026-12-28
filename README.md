<div align="center">

<img src="./brand-ref/moonfall-logo-clean.png" alt="MoonFall logo" width="170" />

# MoonFall

**Talk to your PC. Luna listens, looks at the screen and does it.**

A voice and desktop AI assistant in a floating liquid-glass bar.

<p>
  <img src="https://img.shields.io/badge/Windows-ready-0b84ff?style=for-the-badge" alt="Windows: ready" />
  <img src="https://img.shields.io/badge/Linux-ready-0b84ff?style=for-the-badge" alt="Linux: ready" />
  <img src="https://img.shields.io/badge/macOS-experimental-64748b?style=for-the-badge" alt="macOS: experimental" />
  <img src="https://img.shields.io/badge/UI-MocidaUI-6c5ce7?style=for-the-badge" alt="UI: MocidaUI" />
  <img src="https://img.shields.io/badge/Code-Mikasa-e11d48?style=for-the-badge" alt="Code: Mikasa" />
  <img src="https://img.shields.io/badge/License-MIT%20%2B%20No%20Claude-16a34a?style=for-the-badge" alt="License" />
</p>

https://github.com/user-attachments/assets/fa306d90-b0bc-48ad-8379-8b35c5525d70

<sub>▶ <a href="https://liy77.github.io/moonfall/media/moonfall.mp4">Open the film with sound</a> · MoonFall performs the actions on demo pages and a game built for the film.</sub>

### [🌙 Website](https://liy77.github.io/moonfall/) · [⬇️ Download](https://github.com/liy77/moonfall/releases/latest)

[Features](#-features) · [Meet Luna](#-meet-luna) · [Screens](#-screens) · [Build](#-build) · [Privacy](#-privacy-and-safety)

</div>

---

## ✨ Features

<table>
<tr>
<td width="50%" valign="top">

### 🎙️ Voice first
Wake word, continuous conversation and interruption: speak over Luna and she stops to listen. Offline transcription with **NVIDIA Parakeet**, or your own cloud key. Replies with **xAI** or offline **Kokoro** voices.

</td>
<td width="50%" valign="top">

### 🖱️ Acts on your desktop
Opens apps and sites, clicks and types, reads whole pages, switches tabs and works with files. **"Click Save"** takes a fraction of a second: the button is found by its name, without asking a model.

</td>
</tr>
<tr>
<td width="50%" valign="top">

### ⚡ Instant fast path
Try **“open VS Code”**, **“abre o Excel”** or **“open YouTube”**. The **Local ↵** button appears for recognized launch requests. Press Enter or click it to run. The catalog loads in the background and refreshes after a minute of use. On Windows, Luna can bring a known running app forward. App launches use local Kokoro for spoken feedback when enabled and ready. Otherwise the bar shows the result silently.

Media, volume, math and time also work locally. Multi-step requests still use the planner and its confirmation checks.

</td>
<td width="50%" valign="top">

### 🧠 Memory and history
Takes notes on its own, shows them under the bar and lets you edit them. Finds "that site I opened about…" in your browser history.

</td>
</tr>
<tr>
<td width="50%" valign="top">

### 🔌 Bring your model
**Grok**, **ChatGPT**, **Claude Code**, **Gemini**, **Anthropic**, **OpenAI**, **OpenRouter**, **DeepSeek**, **Groq**, **Kimi**, **Fireworks**, **Ollama**, **LM Studio** or any OpenAI-compatible address, plus **MCP** servers and skills.

</td>
<td width="50%" valign="top">

### 🪟 Liquid glass
A floating bar with live desktop refraction, sound waves, activity log and text that adapts its color to what is behind it.

</td>
</tr>
<tr>
<td width="50%" valign="top">

### 🤝 Between apps
Finds the file you name and drags it into a chat, an e-mail or another window, holds and drags cards, sliders and drawings, messages a person in WhatsApp, Telegram, Discord, Slack or Teams (always asking first), and takes the result of one thing to another place.

</td>
<td width="50%" valign="top">

### 🎵 Plays rhythm games
Circles, sliders and spinners, or falling lanes: she watches the screen and plays in time, on Windows and Linux. Online rankings forbid bots, so play offline.

</td>
</tr>
</table>

## 🌙 Meet Luna

<div align="center">

| Idle | Listening | Thinking | Acting | Done |
| :---: | :---: | :---: | :---: | :---: |
| <img src="./media/luna-idle.webp" alt="Luna idle" width="110" /> | <img src="./media/luna-listening.webp" alt="Luna listening" width="110" /> | <img src="./media/luna-thinking.webp" alt="Luna thinking" width="110" /> | <img src="./media/luna-acting.webp" alt="Luna acting" width="110" /> | <img src="./media/luna-done.webp" alt="Luna done" width="110" /> |

<img src="./media/luna-gaze.webp" alt="Luna looking around, following the mouse pointer" width="150" />

She shows what she is doing, and while idle she follows your mouse with her eyes.

</div>

## 🖼️ Screens

| Voice | Memory |
| :---: | :---: |
| <img src="./media/settings-voice.png" alt="Voice settings" width="420" /> | <img src="./media/settings-memory.png" alt="Memory settings" width="420" /> |

## 🗣️ Try saying

> "Open YouTube in my browser"
> "Scroll the feed until I tell you to stop"
> "Open the last site about Rust I visited"
> "Drag the contract PDF into WhatsApp"
> "Drag the 'Buy milk' card to Done"
> "Tell João on Discord I'll be 10 minutes late"
> "Sum up this page and save it to a file"
> "Remember that my favorite browser is Firefox"

The default shortcut is <kbd>Alt</kbd> + <kbd>Space</kbd>, and you can change it in **Settings → Shortcut**.

### While Luna is working

| To | Say or do |
| --- | --- |
| Stop a running task | Press **Esc twice** within 550 ms, or say **“stop”** or **“pare”** while listening. |
| Pause before the next action | Move your mouse. Luna waits until the pointer has been still for about a second. |
| Undo recent typing | Click **Desfazer** or say **“undo that”** or **“desfazer”** within 20 seconds in the same window. |
| End the conversation | Say **“sleep”** or **“durma”**. |

Undo sends the app’s normal undo shortcut once. It depends on the editor’s undo history. It cannot take back a sent message, a purchase or a deleted file. Use it before making another edit.

### Local MCP server

Start the executable with `--mcp` from a trusted MCP client. [Setup, available tools and performance checks](docs/local-mcp.md).

## 🔧 Build

**Requirements (Windows):** Rust, Visual Studio Build Tools with the Windows SDK, CMake and PowerShell.

MoonFall is written in [Mikasa](https://github.com/liy77/mikasa) and drawn with [MocidaUI](https://github.com/liy77/mocida). Use the primary checkouts under `Projects`. The build scripts resolve paths relative to the repository, so the parent directory can be anywhere.

```text
<home>/
├── Projects/
│   ├── mikasa/
│   └── mocida/
├── Documents/mocida.webview2/   # extracted Microsoft SDK on Windows
└── moonfall/
```

Build the shared Windows SDK once. Run these commands from the MoonFall root, with the Microsoft WebView2 NuGet package extracted at the path shown above or set `MOCIDA_WEBVIEW2_NUGET_DIR` to an existing installation.

```powershell
$env:MOCIDA_NATIVE_WEBVIEW = "1"
$env:MOCIDA_WEBVIEW2_NUGET_DIR = (Resolve-Path ../Documents/mocida.webview2).Path
../Projects/mocida/build.ps1 all
```

The floating bar uses `native::try_run_layered` to keep the Win32 canvas from covering the overlay and `desktop_glass::paint_composed`
to refract the desktop beneath the highlights already drawn by MocidaUI.

The scripts use the local Mikasa release binary or the installed CLI. Set `$env:MIKASA` to override the compiler.

```powershell
powershell tools/build-app.ps1 -Check   # type-check the app and tests without linking
powershell tools/build-app.ps1 -Release # build dist\MoonFall.exe with native LTO
cd dist/rust; cargo test --profile native
```

The full Windows app compiles the plans with direct Mikasa AOT and builds the host with Precise and native LTO. For the separate direct AOT package, its supported features and how to run the tests, see the [native guide](native/README.md).

Close MoonFall before replacing a changed Windows executable. An unchanged build can run while the app stays open. The standalone renderer needs whole-program optimization to discard references to unused backends.

### Linux

Clone the three repositories in the same places as above, then:

```bash
tools/build-linux.sh --packages     # the packages for Debian/Ubuntu, Fedora and Arch
tools/build-linux.sh --install      # builds dist/MoonFall and adds it to your applications menu
```

- Luna reads the buttons and fields of other apps through the desktop's accessibility service (AT-SPI), which she turns on when she starts. Open your browser after her, and start Chromium browsers with `--force-renderer-accessibility` so that they also show what is inside the pages.
- **X11:** everything works without further permissions.
- **Wayland:** the desktop asks once whether to share the screen. Turn on **Allow Remote Interaction** and keep **Remember This Selection** checked, or Luna can see but not click, type or drag. Tested on GNOME. Desktops whose portal has no remote control (Sway and other wlroots compositors) let her answer and read, but not act; use an X11 session there.

### macOS · experimental

With the same checkout layout, install Xcode command line tools, Rust, CMake and Ninja, then run `bash tools/build-macos.sh`. This builds a local Metal app, signs it ad hoc and runs the offline routing benchmark. Open `dist/MoonFall.app` and grant only the permissions needed for the features you use under **System Settings → Privacy & Security**. Voice needs Microphone. Desktop actions use Accessibility and Automation. Visual tasks use Screen Recording. The bundle is for local testing and has no notarization. The manual macOS workflow checks packaging and MCP without granting desktop access.

## 🗂️ Project layout

| Folder | What lives there |
| :--- | :--- |
| `app/` | Entry point, UI loader and embedded assets |
| `host/` | Agent, planner, voice, speech, tools, safety, MCP and tray |
| `ui/` | `.mui` screens, tabs, assets and translations |
| `tools/` | Build, icon and preview scripts |
| `brand-ref/`, `media/` | Logo, banners, GIFs and screenshots |

## 🔒 Privacy and safety

- Risky actions ask before running. Payments, purchases and permanent deletions always need a click.
- Passwords and secrets are redacted, and are never saved to memory.
- Offline transcription and offline voice are available. A cloud model only receives what a request needs: your words, memory and, when required, the screen.

## 🤝 Credits

Created by [**liy77**](https://github.com/liy77). MoonFall began as a fork of [Versailles](https://github.com/graseeel/Versailles) by graseeel.

Licensed under **MIT + No Claude**. See [LICENSE](./LICENSE).

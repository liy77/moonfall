<div align="center">
  <img src="./brand-ref/moonfall-logo.png" alt="Moonfall Logo" width="128" />
  <h1>Moonfall</h1>
  <p><strong>Cross-platform voice &amp; desktop AI assistant powered by a single MocidaUI + Mikasa codebase.</strong></p>

  <p>
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20macOS%20%7C%20Linux-0b84ff?style=for-the-badge" alt="Platforms" />
    <img src="https://img.shields.io/badge/UI-MocidaUI%20Liquid%20Glass-6c5ce7?style=for-the-badge" alt="MocidaUI" />
    <img src="https://img.shields.io/badge/Core-Mikasa-e11d48?style=for-the-badge" alt="Mikasa" />
    <img src="https://img.shields.io/badge/License-MIT%20%2B%20No%20Claude-16a34a?style=for-the-badge" alt="License" />
  </p>

  <br />
  <img src="./brand-ref/moonfall-demo.svg" alt="Moonfall Liquid Glass Demo" width="820" />
</div>

---

> **Origin:** Moonfall began as a fork of the original [Versailles](https://github.com/graseeel/Versailles) project and evolved into a unified single-codebase desktop companion built on [MocidaUI](https://github.com/liy77/mocida) for **Windows**, **macOS**, and **Linux**.

<div align="center">
  <img src="./brand-ref/moonfall-hero.png" alt="Moonfall Hero" width="760" />
</div>

## Demo

<div align="center">
  <img src="./media/luna.gif" alt="Luna, the Moonfall mascot, cycling through her moods" width="192" />
  <img src="./media/luna-gaze.gif" alt="Luna following the mouse pointer with her eyes" width="192" />
  <br />
  <img src="./media/pill-listening.gif" alt="Moonfall command bar listening with Luna" width="520" />
</div>

- **Luna** cycles through her moods and, while idle, follows the mouse pointer with her eyes (`luna-gaze.gif`).
- The command bar in listening mode: [`pill-listening.mp4`](./media/pill-listening.mp4) (full-quality video).

## Features

| Area | Capabilities |
| :--- | :--- |
| **Liquid Glass UI** | Single-row floating command bar (`460 × 60`) with live desktop refraction, speech balloons with pointer arrows, reaction transitions, and a continuous active-monitor screen border. |
| **Voice-First** | Local offline speech-to-text with **Parakeet (ONNX Runtime)**, wake-word detection, echo cancellation, personal vocabulary, continuous voice conversation, and natural replies via **xAI TTS** (matching app language) or offline **Kokoro TTS**. |
| **Instant FastPath** | Sub-15 ms local execution for opening/closing apps, opening sites in your default browser (`"abre o X no meu navegador"`), media & volume controls, quick math, time/date, and system settings—zero cloud latency. |
| **Safety & Privacy** | Built-in safety gate for risky actions, secret/password redaction, redacted local failure reports, and read-only local browser history lookup. |
| **Providers & Ecosystem** | Supports **Grok Build**, **TypeSafe Jev**, **Gemini**, **OpenCode**, **QuebraGalho**, **OpenAI**, local models (**Qwen3 4B**, **ShowUI 2B**), **MCP** servers, and **Slack / Discord / Email / Teams / WhatsApp** connections. |
| **Internationalization** | Full 7-language i18n (`pt-BR`, `pt-PT`, `en`, `de`, `fr`, `ru`, `ja`, `zh-CN`) synced between UI and spoken replies. |

## Repository Structure

```text
moonfall/
├── app/          # Mikasa entry point (main.mika), UI loader and embedded assets
├── host/         # Mikasa host modules (agent, fastpath, voice, speech, safety, MCP, i18n)
├── ui/           # Unified MocidaUI (.mui) interface, assets, and i18n tables
├── core/         # Shared Mikasa core modules
├── tools/        # Build, icon generation, and preview scripts
├── brand-ref/    # Moonfall brand logos, hero banner, and animated demo
└── .github/      # Multi-OS CI workflow (Windows, Linux, macOS)
```

## Building & Testing

All app code is [Mikasa](https://github.com/liy77/mikasa) (`.mika`, precise syntax) and builds with `mikasa build`, which reads `properties.kson` (dependencies, features, profile, Windows resource) and links [MocidaUI](https://github.com/liy77/mocida) (`mocida_native`):

```bash
# Build dist/MoonFall.exe (icon, embedded assets, Mikasa build)
powershell tools/build-app.ps1

# Or directly
mikasa build .

# Run unit tests on the translated build
cd dist/rust && cargo test --profile native
```

Existing Rust can be brought over losslessly with `mikasa port-rust FILE|DIR`, which checks that the port translates back to the same syntax tree.

## License

Licensed under **MIT + No Claude** — see [LICENSE](./LICENSE) for full terms.

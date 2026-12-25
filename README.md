<div align="center">
  <img src="./brand-ref/moonfall-logo.png" alt="Moonfall Logo" width="128" />
  <h1>Moonfall</h1>
  <p><strong>Cross-platform voice &amp; desktop AI assistant powered by a single MocidaUI + Rust codebase.</strong></p>

  <p>
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20macOS%20%7C%20Linux-0b84ff?style=for-the-badge" alt="Platforms" />
    <img src="https://img.shields.io/badge/UI-MocidaUI%20Liquid%20Glass-6c5ce7?style=for-the-badge" alt="MocidaUI" />
    <img src="https://img.shields.io/badge/Core-Rust-dea584?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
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
├── app/          # Native binary entry point and embedded UI/assets
├── host/         # Cross-platform Rust host (agent, fastpath, voice, speech, safety, MCP, i18n)
├── ui/           # Unified MocidaUI (.mui) interface, assets, and i18n tables
├── core/         # Shared Mikasa core modules
├── tools/        # Build, icon generation, and preview scripts
├── brand-ref/    # Moonfall brand logos, hero banner, and animated demo
└── .github/      # Multi-OS CI workflow (Windows, Linux, macOS)
```

## Building & Testing

Moonfall compiles against [MocidaUI](https://github.com/liy77/mocida) (`mocida_native` + `mui-dev`):

```bash
# Run unit tests
cargo test --profile native -p mui-dev --bin versailles \
  --features standalone-native,versailles-asr,versailles-agent

# Build optimized native binary
cargo build --profile native -p mui-dev --bin versailles \
  --features standalone-native,versailles-asr,versailles-agent
```

## License

Licensed under **MIT + No Claude** — see [LICENSE](./LICENSE) for full terms.

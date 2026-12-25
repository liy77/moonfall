# Moonfall

A cross-platform desktop & voice AI assistant built with a single unified **MocidaUI + Rust** codebase for **Windows**, **macOS**, and **Linux**.

> **Origin:** Moonfall began as a fork of the original [Versailles](https://github.com/graseeel/Versailles) project, unified into a single cross-platform MocidaUI codebase with native desktop integration, local speech recognition, natural voice replies, and multi-provider AI orchestration.

## Highlights

- **Single Cross-Platform Codebase:** One UI (`ui/versailles.mui`) and one Rust host (`host/`) targeting Windows (Win32), macOS (AppKit), and Linux (GTK3) via [MocidaUI](https://github.com/liy77/mocida).
- **Liquid Glass Interface:** Floating single-row command bar (`460 × 60`) with live desktop refraction, speech balloons with pointer arrows, reaction transitions, and a continuous screen-edge activity border.
- **Voice-First Interaction:**
  - Local offline speech-to-text powered by **Parakeet (ONNX Runtime)** with wake-word detection, echo cancellation, and personal vocabulary.
  - Natural spoken replies via **xAI TTS** (matching the active app language) or offline **Kokoro TTS**.
  - Continuous voice conversation mode with automatic turn-taking.
- **FastPath Execution:** Instant local handling for opening/closing apps, opening sites in the default browser, media & volume controls, quick calculations, time/date, and system settings—without waiting for a cloud round-trip.
- **Safety & Privacy by Design:** Built-in safety gate for risky actions, password/secret redaction, redacted failure reports, and local-only browser history lookup.
- **Multi-Provider & Extensible:** Supports Grok Build, TypeSafe Jev, Gemini, OpenCode, QuebraGalho, OpenAI, local models (Qwen3 4B, ShowUI 2B), **MCP** servers, and Slack / Discord / Email / Teams / WhatsApp connections.
- **7-Language i18n:** `pt-BR`, `pt-PT`, `en`, `de`, `fr`, `ru`, `ja`, `zh-CN`.

## Repository Layout

```text
.
├── app/          # Native binary entry point and embedded UI/assets
├── host/         # Cross-platform Rust host (agent, fastpath, voice, speech, safety, MCP, i18n)
├── ui/           # Unified MocidaUI (.mui) interface, assets, and i18n tables
├── core/         # Shared Mikasa core modules
├── tools/        # Build, icon generation, and preview scripts
├── brand-ref/    # Original Moonfall brand and logo reference assets
└── .github/      # Multi-OS CI workflow (Windows, Linux, macOS)
```

## Building & Testing

Moonfall compiles against [MocidaUI](https://github.com/liy77/mocida) (`mocida_native` + `mui-dev`):

```bash
# Run unit tests
cargo test --profile native -p mui-dev --bin versailles \
  --features standalone-native,versailles-asr,versailles-agent

# Build native binary
cargo build --profile native -p mui-dev --bin versailles \
  --features standalone-native,versailles-asr,versailles-agent
```

## License

This project is licensed under **MIT + No Claude** — see [LICENSE](./LICENSE) for details.

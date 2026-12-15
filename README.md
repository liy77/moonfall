# MoonFall

Alternativa ao [Freefall](https://github.com/walidboulanouar/freefall) em **Mikasa + MocidaUI**, com login **Cursor / Grok Build** (modelos `auto-smart`, `auto`, Composer) e modos **dry-run · guide · drive** no **macOS e Windows**.

## O que é

Você digita (ou cola) o que quer na tela. O brain pede um plano ao Cursor Agent SDK; cada linha é um comando estilo Freefall (`click`, `type`, `press`, …). Em **dry-run** / **guide** só há overlay; em **drive** o nativo injeta mouse/teclado.

```
UI (MoonFall.mui)  --TCP/WS-->  brain (Mikasa)
                                    |
                              Cursor.auth + Agent
                              (vendor/login.mjs, cursor_rpc.mjs)
```

## Requisitos

- macOS 14+ ou Windows 10+
- [Mikasa](https://github.com/liy77/mikasa) (`mikasa` no PATH)
- Node.js 20+ (login Cursor + planner)
- Conta Cursor / Grok Build
- (UI nativa) Rust + [mocida](https://github.com/liy77/mocida) ao lado de `copper-lang` em `~/Projects` (mesmo layout do Astra GUI)

## Início rápido

```bash
cd moonfall
./scripts/doctor.sh
./scripts/run.sh          # macOS / Linux — UI + tray; brain sobe sozinho
# Windows:  .\scripts\run.ps1
```

1. Setup estilo Freefall: login Cursor → permissões → dry-run de teste → tray.
2. Ícone na barra de menu: **Abrir**, **Esconder**, **Reiniciar brain**, **Sair**.
3. Brain WS em processo separado (`moonfall-brain`); log em `~/Library/Logs/MoonFall/brain.log`.
4. Fique em **dry-run**; só depois mude para **Drive**. Esc pausa.

### Só o brain

```bash
cd brain
CARGO_TARGET_DIR=./target cargo run --release
# escuta 127.0.0.1:8766 — a UI detecta e não sobe outro

# Fontes Mikasa (grammar / safety / planner) também passam em:
mikasa check commands.mika safety.mika planner.mika auth.mika
```

### Só o login / modelos

```bash
cd vendor && npm install
node login.mjs
node cursor_rpc.mjs status
node cursor_rpc.mjs models
```

### Bridge opcional

```bash
./scripts/fetch-bridge.sh   # vendor/sdk-bridge/
```

O planner atual usa `@cursor/sdk` via `vendor/cursor_rpc.mjs` (compatível com Auto Router / `auto-smart`). O binário bridge fica disponível para adapters Connect futuros.

## Layout

```
app/           MocidaUI + host Rust (MoonFall.mui, backend.mika)
brain/         sessão, commands, safety, planner, act/capture (Mikasa + rust)
vendor/        login.mjs, cursor_rpc.mjs
scripts/       run, doctor, fetch-bridge
```

## Segurança

- Default **dry-run** — não clica.
- **Guide** só `point` / ink / `say`.
- **Drive** executa; Esc pausa o overlay; ações suspeitas pedem confirmação.
- Brain escuta só em `127.0.0.1`.

## Licença

MIT — inspirado no protocolo e na grammar do Freefall (MIT).

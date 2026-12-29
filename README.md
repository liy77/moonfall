# MoonFall

Alternativa ao [Freefall](https://github.com/walidboulanouar/freefall) em **Mikasa + MocidaUI**, com login **Cursor / Grok Build** (modelos `default` e Composer) e modos **dry-run · guide · drive** no **macOS e Windows**.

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
- Node.js 22.13+ (login Cursor + planner)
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

O planner atual usa `@cursor/sdk` via `vendor/cursor_rpc.mjs` (com o modelo `default` do SDK). O binário bridge fica disponível para adapters Connect futuros.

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

### Visão e voz no Windows

O brain captura a tela principal e anexa o JPEG ao pedido enviado ao Cursor; o arquivo temporário é removido após o planejamento. É necessária uma conta Cursor conectada e um modelo com suporte a imagens. Não é uma transmissão contínua de vídeo.

O botão de microfone inicia a escuta contínua; clique novamente para parar. O áudio é transcrito em português por um servidor whisper.cpp local, usando o modelo multilíngue base quando disponível. Transcrições parciais são solicitadas a cada segundo; quando uma frase é seguida por mais fala, ela pode ser enviada ao motor antes da pausa. Os trechos restantes são enviados na pausa, no modo selecionado: **drive executa ações**, enquanto dry-run mostra a prévia. Se a transcrição corrigir uma frase já encaminhada, o restante fica no campo para revisão, evitando repetir ações. Trechos com mais de 30 segundos são divididos. Execute `scripts/setup-voice.ps1` para instalar o modelo local e tenha FFmpeg no PATH. Por padrão é usado o primeiro microfone DirectShow; defina `MOONFALL_MIC_DEVICE` com o nome exato do dispositivo para escolher outro.

As respostas a pedidos por voz usam o modelo neural local Piper pt-BR Faber, instalado pelo script de voz; se ele não estiver disponível, o aplicativo usa uma voz pt-BR do Windows. Para selecionar uma voz SAPI específica, defina `MOONFALL_TTS_VOICE` antes de iniciar, por exemplo `Microsoft Daniel` ou `Microsoft Maria Desktop`. Durante a resposta falada o microfone é ignorado para evitar que a voz do aplicativo seja interpretada como um novo comando. O reconhecimento pode demorar alguns segundos conforme o computador. Defina `MOONFALL_STT_MODEL=tiny` para usar o modelo mais rápido quando instalado, com menor precisão. Escolha o dispositivo em Configurações; a troca durante uma escuta passa a valer na próxima sessão.

O instalador da voz neural requer Python 3 e instala [Piper](https://github.com/OHF-Voice/piper1-gpl) em um ambiente local do projeto; o mecanismo é distribuído sob GPL-3.0. O modelo de voz tem seus próprios termos, descritos no [cartão do modelo Faber](https://huggingface.co/rhasspy/piper-voices/tree/main/pt/pt_BR/faber/medium).

Enquanto o MoonFall estiver em execução, inclusive na bandeja, uma borda animada marca a tela principal. Ela não captura cliques e é removida quando o aplicativo encerra.

O MoonFall usa um cursor animado temporário no Windows enquanto estiver aberto; a aparência configurada do sistema é restaurada ao sair, inclusive após uma falha do processo. Para manter o cursor padrão, defina `MOONFALL_SYSTEM_CURSOR=0` antes de iniciar.

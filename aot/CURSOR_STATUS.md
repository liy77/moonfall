# Cursor status

The managed AOT compiler in `../mikasa/crates/mikasa-managed` compiles
and runs the modules in `aot/src` against Mikasa's documented standard library.

- Build it with `cargo build --release -p mikasa-managed` in that checkout.
- `node aot/tools/aot.js` compiles every module to x64 and runs its tests.
- `aot/tools/build.ps1` packages the AOT app in `dist/aot-app`.

Voice stack written by Cursor: audio, kokoro, piper, speech, asr, voice, wake, approval, turn.
`bridge.mika` is done and `rhythm.mika` now runs its per-pixel work in `aot/native`.

The agent is fully ported in `agent.mika`, `agent_state.mika`, `agent_turn.mika`, `agent_run.mika`
and `agent_apps.mika`. `mikasa run|build|test --backend managed` drives the managed compiler.

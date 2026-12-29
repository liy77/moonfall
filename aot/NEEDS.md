# AOT needs

## Managed runtime dependencies

The local managed compiler draft already uses the managed parser and exposes OS architecture. Until that crate is published, `tools/managed-runtime.patch` records those two edits for a fresh copy of the same draft. It requires Mikasa with `parse_managed_program` and scoped imports. Do not apply twice.
The draft bridge stores values in memory. Connect it to live window signals before enabling the managed settings panels.

- `word_signals` uses named signals from `@uikit`. Provide the live window when constructing its bridge.
- `report` requires `os::arch() -> str` for the target architecture alongside `os::platform()`.

## Windows x64 generator

The local compiler draft includes the changes recorded in `tools/managed-entry.patch`. Apply it only to a matching clean draft after `managed-runtime.patch`. The patch depends on the unpublished managed crate. It is not a standalone compiler distribution.

Build from the Mikasa checkout with `cargo build -p mikasa-managed --features scalar`. Run `./aot/tools/test-managed.ps1 -Compiler <path-to-mikasa-managed.exe>` from MoonFall. This compiles each suite to a separate executable and checks the test count, process return value, preconditions and postconditions.

The scalar generator handles free functions. The default generator still needs class bodies, global initialization and closure lowering. Both profiles share `cc/entry.rs` for main and tests. Keep entry emission before the function loop since tests register additional functions.

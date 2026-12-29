# AOT needs

## Managed runtime dependencies

The local managed compiler draft already uses the managed parser and exposes OS architecture. Until that crate is published, `tools/managed-runtime.patch` records those two edits for a fresh copy of the same draft. It requires Mikasa with `parse_managed_program` and scoped imports. Do not apply twice.
The draft bridge stores values in memory. Connect it to live window signals before enabling the managed settings panels.

- `word_signals` uses named signals from `@uikit`. Provide the live window when constructing its bridge.
- `report` requires `os::arch() -> str` for the target architecture alongside `os::platform()`.

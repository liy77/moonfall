# AOT needs

## Managed runtime dependencies

- `word_signals` uses named signals from `@uikit`. Provide the live window when constructing its bridge.
- `report` requires `os::arch() -> str` for the target architecture alongside `os::platform()`.

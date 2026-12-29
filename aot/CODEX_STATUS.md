# AOT conversion status

- Ported storage, safeguards and i18n. Runtime tests and live UI integration are pending.
- Run `node aot/tools/check-managed.js` for Windows x64 preprocessing, parsing and import checks. Set `MIKASA_ROOT` to the syntax checkout and `MIKASA_MANAGED_ROOT` to the checkout containing the managed compiler. This check does not generate machine code or run Mikasa tests.

- `words` converted with both host tests. The managed editor uses `@ui`. The standalone `word_signals` adapter targets `@uikit`. Managed execution is pending.
- `safety` converted with all nine host tests. Passed the standalone checker. Managed execution is pending.
- `policy` converted with desktop parity and edge cases. Standalone syntax passed. Managed execution pending. Run `tools/test-native-policy.ps1` for the existing native reference.
- `mascot_frame`, `updates`, `report` and `word_signals` passed standalone syntax checks. Managed execution is pending.
- The Windows preview runs Luna and providers as standalone x64 executables. Appearance and voice samples still require the service runtime.

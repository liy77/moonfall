# AOT conversion status

- `words` converted with both host tests. The named signal adapter uses `@uikit` and passes the standalone checker. Managed execution is pending.
- `safety` converted with all nine host tests. Passed the standalone checker. Managed execution is pending.
- `policy` converted with desktop parity and edge cases. Standalone syntax passed. Managed execution pending. Run `tools/test-native-policy.ps1` for the existing native reference.
- `mascot_frame`, `updates`, `report` and `word_signals` passed standalone syntax checks. Managed execution is pending.
- The Windows preview runs Luna and providers as standalone x64 executables. Appearance and voice samples still require the service runtime.

# AOT conversion status

- `words` converted with both host tests. The checker reported the documented `@ui` gap. Managed execution is pending.
- `safety` converted with all nine host tests. Passed the standalone checker. Managed execution is pending.
- `policy` converted with desktop parity and edge cases. Standalone syntax passed. Managed execution pending. Run `tools/test-native-policy.ps1` for the existing native reference.

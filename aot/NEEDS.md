# AOT needs

The modules in `aot/src` use documented Mikasa and its bundled libraries. `node aot/tools/check.js` runs their named tests on the Astra VM.

## Native build

- The modules still need a native build. They use classes, enums with payloads, `Option`, `Result`, `json` and `Vec<string>` together, and the host services of `@fs`, `@system`, `@path`, `@http`, `@buffer`, `@uikit` and `@c`.
- `tools/check-managed.js`, `tools/test-managed.ps1` and the `tools/managed-*.patch` files belong to the earlier managed compiler draft. That draft is being moved to the documented standard library; use `tools/check.js` until it is ready.

## Live window

- `Signals` in `word_signals.mika` wraps a live `@uikit` `Window`. The host must create that window and pass `Signals::new(window)` to `WordsHost`, `SafeguardHost` and `LanguageHost`.

## Library gaps covered in MoonFall

- No string-keyed map: `i18n.mika` keeps sorted parallel vectors.
- No Unicode letter predicate: `text.is_letter` covers the common scripts.
- No type query on a `json` value: `json_read.mika` inspects its encoding.
- `Buffer.to_string()` stops at 64 KiB: `updates.mika` decodes larger bodies in pieces.

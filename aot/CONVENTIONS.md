# MoonFall AOT conventions

The original app in `../host` and `../app` stays untouched. The AOT version lives in `aot/src/<module>.mika`, one file per original module, with the same module names and the same public function, class, method and field names.

Write documented Mikasa. The reference is the Mikasa documentation (`docs/en` in the Mikasa checkout, `stdlib-reference.md` for library signatures). Do not invent library functions or Rust-style methods. When a capability is missing, write it in Mikasa on top of documented APIs, or add it to Mikasa.

## Language

- Functions: `pub func int name(a: int, b: string) { return a }`. `func void name()` returns nothing.
- Bindings: `x = 1`, `mut y = 2`, `z: Vec<string> = []`, `mut total: int = 0`.
- Types: `int`, `float`, `bool`, `string`, `json`, `Vec<T>`, `Option<T>` or `T?`, `Result<T, E>`, `(A, B)`, class and enum names.
- Interpolation: `"hello ${name}"`. `$name` also interpolates, so keep a literal `$` away from a following identifier.
- Control flow: `if`, `else if`, `if let Some(x) = value`, `while`, `loop`, `for x in xs`, `for i in 0..n`, `repeat n { }`, `match`, `guard c else { return }`, `guard let Some(x) = value else { return }`, `defer { }`, `c ? a : b`, `a ?? b`, `a?.b`.
- `match` supports literals, ranges, `a | b`, guards, tuples, `Some(x)`, `None`, `Ok(x)`, `Err(e)`, `Enum::Variant(x)`.
- Read tuple fields with `t.0`, `t.1`.
- Casts: `x as f64`, `x as int`.
- Contracts `requires`, `ensures`, `ghost` on functions; `#[needs(...)]` for effects.
- Constants: `const NAME: int = 3`. Numeric module state: `static mut COUNT: int = 0`. Other module state: a top-level `mut CACHE: Option<T> = None`.
- Tests: `test "name" { assert a == b }`, optionally `assert condition, "message"`.

## Classes and enums

```mika
pub class Progress {
    round: int
    feedback: string

    Progress(round: int) {
        self.round = round
        self.feedback = ""
    }

    pub json archive() {
        return json { "round": self.round, "feedback": self.feedback }
    }

    pub static Progress zero() {
        return Progress { round: 0, feedback: "" }
    }

    pub void bump(mut self) {
        self.round += 1
    }
}
```

- `Progress::new(...)` calls the constructor. A constructor initializes every field, and a literal `Progress { ... }` lists every field.
- A method that changes `self` takes `mut self`, and the caller's binding is `mut`.
- Static methods are called as `Progress::zero()`.
- The managed backend shares classes and vectors by reference. Writing a changed copy back to where it is stored keeps the code valid on every backend.
- Enums: `pub enum Next { Again, Achieved(string), Hold(string, int) }`. Construct `Next::Again`, `Next::Achieved("x")`.

## Modules

- `import safety from "./safety.mika"` then `safety.fold(x)`.
- `import { fold, Guards } from "./safety.mika"` brings names in directly.
- Libraries use `@`: `import { read_text_bounded } from @fs` or `import fs from @fs` then `fs.exists(path)`.
- `json` is a keyword, so alias that library as `import js from @json`.
- Module members use `.`. `::` is for class statics (`Path::join`) and enum variants (`Risk::High`).

## JSON

- `json { "key": value, "list": [1, 2], "nested": { "a": 1 } }`.
- Read `doc["key"]` and `doc["list"][0]`, or `js.at(doc, "a.b.0")`.
- A `Vec<json>` becomes a JSON array inside a literal: `doc = json { "items": rows }`, then `doc["items"]`.
- `@json`: `parse` (null on failure), `stringify`, `stringify_pretty`, `object`, `array`, `null`, `from_int`, `from_float`, `from_bool`, `from_str`, `at`, `at_str`, `at_int`, `at_float`, `at_bool`, `has_path`, `len_at`, `keys_of`, `is_object`, `is_array`, `is_null`, `is_valid`.
- `at_str` and the other readers coerce. Use `json_read.mika` when the type matters, or the checked `decode`, `lookup`, `kind`, `as_string`, `as_int` API.

## Text and collections

- `@std`: `trim`, `split`, `join`, `split_once`, `split_words`, `strip_prefix`, `strip_suffix`, `to_int`, `to_float`.
- Text methods: `len` (characters), `byte_len`, `byte_at`, `is_empty`, `find` (byte offset or -1), `slice(a, b)` (byte offsets), `chars`, `lines`, `contains`, `starts_with`, `ends_with`, `replace`, `to_lowercase`, `trim_end`.
- Characters are one-character strings. `@ascii` and `@char` classify their scalar value; `@text_data` converts UTF-8. Shared helpers are in `text.mika`.
- `Vec`: `push`, `pop`, `len`, `is_empty`, indexing, `map`, `filter`, `sorted`. Use a `for` loop for other searches.
- `@cmp`: `min`, `max`, `clamp`. `@iter`: `all_equal`, `any_equal`. `@array`: `array_repeat_bool`.
- There is no string-keyed map in the documented collections. Keep parallel sorted vectors and search them with `compare_bytes` from `@str`, as `i18n.mika` does.
- Consume `Option` and `Result` with `match`, `if let`, `guard let`, `??` or `.unwrap()`. `.is_none()` tests an `Option`. Use `guard let` instead of the postfix `?`.

## Libraries

- `@fs`: `read_text_bounded(path, max_bytes)`, `write_text_atomic(path, text)`, `list_sorted(path, max_entries)`, `join_path(base, relative, style)` return `Result`. `Fs::stat(path).is_file()`, `Fs::exists`, `Fs::mkdir(path, recursive)`, `Fs::remove_file`, `Fs::rename`, `Fs::copy` return status codes.
- `@path`: `Path::join`, `parent`, `file_name`, `stem`, `extension`, `normalize`, `is_absolute`.
- `@system`: `System::current_directory()`, `temp_directory()`, `executable_path()`, `platform()`, `architecture()`, `process_id()`, `is_windows()`, `wall_millis()`, `monotonic_millis()`.
- `@std`: `env(name)` ("" when missing), `args()`, `exit(code)`, `proc_spawn(program, args, cwd)`.
- `@process`: `Command::new(program).arg(value).output(timeout_ms)` for bounded child processes.
- `@time`: `now_ms()`, `mono_ms()`, `sleep_ms(ms)`, `iso8601(secs)`.
- `@http`: `HttpRequest::get(url)` with `header`, `timeout`, `limit`, `send`; read the body into a `@buffer` `Buffer` with `reply.read_into(buffer)`. `Buffer.to_string()` decodes at most 64 KiB of valid UTF-8.
- `@c`: declare operating-system functions with `#[link(name = "kernel32")] extern "system" { func u16 GetUserDefaultUILanguage(); }`. For a library file, use `CLibrary::open_trusted(path).bind(symbol, "i32(ptr)")`.
- `@uikit`: `UiHost::open(path, hidden)` renders a `.mui` document inside the process. The renderer is linked into the executable built by `mui-managed`. `next()` waits for the next tick. `word_signals.mika` wraps its signals in `Signals` (`get_i32`, `get`, `set_i32`, `set`, `animate`).
- `@sync`: `spawn_with(value, function)` and `join(handle)`. Module state is shared by all threads, and one managed thread runs at a time. Long background loops should `sleep_ms` between short slices. Prefer `work.later(kind, args)` for UI background jobs and handle the kind in `dispatch.mika`.
- `#[kernel]` functions compile numeric work on pixels and audio to unboxed code, reading and writing memory with the `@c` `load_*` and `store_*` functions. See `rhythm.mika`, `vision.mika` and `paint.mika`.
- `obj.mika` reads JSON fields (`obj.fields`, `obj.parsed`) and builds encoded objects (`obj.pair`, `obj.wrap_object`, `obj.quote`).
- `util.mika`, `text.mika`, `web.mika`, `win32.mika`, `storage.mika`, `live.mika` and `work.mika` hold shared helpers.
- `@crypto`: `sha256`, `base64_encode`, `hex_encode`. `@url`: `encode`, `decode`.

## Running

- `node aot/tools/aot.js [module ...]` compiles modules to x64 with `mikasa-managed` and runs their named tests.
- `node aot/tests/dock.js` checks the page script of the integrated browser.
- `aot/tools/test-nemotron.ps1` checks streaming recognition with a generated sample.
- `aot/tools/build.ps1` packages the app in `dist/aot-app`. It builds `mocida-rs/mui-managed` in the Mocida checkout, which links MocidaUI into the executable. `-SkipRenderer` reuses that build and `-Console` keeps a console for output.
- `aot/tools/moon-ui.ps1` captures the MoonFall window and sends it clicks and keys without moving the pointer.

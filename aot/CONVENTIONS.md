# MoonFall AOT native conventions

The original app in `../host` and `../app` stays untouched. The AOT version lives in `aot/src/<module>.mika`, one file per original module, with the same module names and the same public function, class, method and field names.

The compiler is the managed AOT profile of Mikasa. The entry file `aot/src/main.mika` starts with the line `// aot: managed`.

## Language

- Functions: `pub func int name(a: int, b: str) { return a }`. No return type means void.
- Bindings: `x = 1`, `mut y = 2`, `z: Vec<str> = []`.
- Types: `int`, `float`, `bool`, `str`, `json`, `Vec<T>`, `Option<T>`, `Result<T, E>`, `Map<K, V>`, `Set<T>`, `(A, B)`, `Closure`, `Bytes`, class and enum names.
- No references (`&`, `&mut`, `*`), no lifetimes, no `usize`/`u8`/`i32`, no `String`. Use `int`, `str`, `float`.
- Classes, lists, maps and sets are shared references. Mutating a parameter mutates the caller's object. Use `.clone()` for a shallow copy.
- Strings are immutable values. `s += "x"` and `s.push_str("x")` rebind the local or field.
- Characters are one-character strings. Write `"a"`. `'a'` is also accepted and means `"a"`.
- Interpolation: `"hello ${name}"`. `format!("a {} {name}", x)` is accepted.
- Closures: `|a, b| expr` or `|a| { ... return x }`. No parameter types. Captured locals are shared.
- Control flow: `if`, `else if`, `if let`, `while`, `while let`, `loop`, `for x in xs`, `for (a, b) in xs`, `for i in 0..n`, `match`, `guard c else { return }`, `defer { }`, `c ? a : b`, `a ?? b`, `a?.b`, `expr?`.
- `match` supports literals, ranges `1..=5`, `a | b`, guards, tuples, `Some(x)`, `None`, `Ok(x)`, `Err(e)`, `Enum::Variant(x)`.
- Do not use `matches!`; use `match` or comparisons.
- Do not destructure with `(a, b) = t`. Bind `t = ...` and read `t.0`, `t.1`.
- Slices: `s[a..b]` or `s.slice(a, b)`. Do not write `s[a..]` or `s[..b]`.
- No `[0; n]`. Use `Vec::filled(n, 0)`.
- No raw strings `r"..."`.
- Contracts `requires`, `ensures`, `ghost` on free functions are kept and checked at runtime. `#[needs(...)]` is allowed.
- Constants: `const NAME: int = 3`. Module state: `static mut STATE: Map<str, int> = Map::new()`.
- Tests: `test "name" { assert_eq(a, b) }` with `assert`, `assert_eq`, `assert_ne`.
- Casts: `x as float`, `x as int`.

## Classes and enums

```mika
pub class Progress {
    round: int
    feedback: str

    Progress(round: int) {
        self.round = round
    }

    json archive() {
        return json { "round": self.round, "feedback": self.feedback }
    }

    static Progress restore(data: json) {
        return Progress { round: data["round"].int_or(0), feedback: data["feedback"].str_or("") }
    }

    void bump(mut self) {
        self.round += 1
    }
}
```

- Unassigned fields start at the zero value of their type: 0, 0.0, false, "", [], empty map, None, null.
- `Progress::new(...)` calls the constructor. `Progress { round: 1 }` is a literal; omitted fields take zero values. `Progress::default()` gives an all-zero instance.
- `==` compares classes, lists, maps, tuples and enums structurally.
- Enums: `pub enum Next { Again, Achieved(str), Hold(str, int) }`. Construct `Next::Again`, `Next::Achieved("x")`.
- Enum methods are not allowed. Use free functions or a class.
- No `struct`, no `impl`, no traits. Replace trait objects with a class or a `Closure`.

## Modules

- `import safety from "./safety.mika"` then `safety::fold(x)`, `safety::Thing::new()`, `safety::Thing { a: 1 }`, `safety::Kind::A`, `safety::LIMIT`.
- `import {fold, Thing} from "./safety.mika"` brings names in directly.
- Cyclic imports are allowed.
- Runtime libraries: `import json from @json` is invalid because `json` is a keyword. Use `import js from @json` or `import {parse, stringify} from @json`. Other libraries: `import fs from @fs`.

## JSON

- `json { "key": value, "list": [1, 2], "nested": { "a": 1 } }`.
- Read `v["key"]`, `v[0]`. Missing keys give null.
- Write `v["key"] = x`.
- Library `@json`: `parse(text)` (null on failure), `try_parse(text) -> Result<json, str>`, `stringify(v)`, `stringify_pretty(v)`, `object()`, `array()`, `null()`, `is_valid(text)`, `at(v, "a.b.0")`, `at_str`, `at_int`, `at_float`, `at_bool`, `has_path`, `len_at`, `keys_of`, `is_object`, `is_array`, `is_null`.
- Methods on json values: `as_str()`, `as_int()`, `as_float()`, `as_bool()`, `as_array()` return `Option`; `str_or(d)`, `int_or(d)`, `float_or(d)`, `bool_or(d)`; `is_null()`, `is_object()`, `is_array()`, `is_str()`, `is_int()`, `is_number()`, `is_bool()`; `get(k)`, `has(k)`, `keys()`, `len()`, `remove(k)`, `push(x)`.
- Any value converts with `to_json()`. `json` objects are maps and arrays are lists.
- No `serde_json`.

## Built-in methods

str: `len` (bytes), `char_count`, `is_empty`, `trim`, `trim_start`, `trim_end`, `trim_matches`, `trim_start_matches`, `trim_end_matches`, `find`, `rfind`, `contains`, `starts_with`, `ends_with`, `strip_prefix`, `strip_suffix`, `replace`, `replacen`, `split`, `splitn`, `rsplit`, `split_once`, `rsplit_once`, `split_whitespace`, `split_where(|c| ...)`, `lines`, `chars` (Vec<str>), `char_indices`, `bytes`, `byte_at`, `slice(a, b)`, `take_chars(n)`, `skip_chars(n)`, `to_lowercase`, `to_uppercase`, `to_ascii_lowercase`, `to_ascii_uppercase`, `eq_ignore_ascii_case`, `repeat`, `parse::<int>()`, `parse::<float>()` (Result), `is_alphanumeric`, `is_alphabetic`, `is_numeric`, `is_whitespace`, `is_uppercase`, `is_lowercase`, `is_ascii`, `is_ascii_digit`, `is_ascii_alphanumeric`, `is_ascii_alphabetic`, `is_ascii_whitespace`, `is_ascii_punctuation`, `code` (int of first char), `str::from_code(n)`, `push_str`, `push`, `insert_str`, `truncate`, `clear`, `pop`.

Vec: `len`, `is_empty`, `push`, `pop`, `insert`, `remove`, `swap_remove`, `clear`, `truncate`, `extend`, `first`, `last`, `get`, `contains`, `index_of`, `reverse`, `sort`, `sort_by(|a, b| int)`, `sort_by_key(|a| key)`, `dedup`, `retain`, `join`, `concat`, `slice`, `windows`, `chunks`, `iter` (itself), `enumerate`, `zip`, `rev`, `map`, `filter`, `filter_map`, `flat_map`, `find`, `find_map`, `position`, `any`, `all`, `fold`, `for_each`, `take`, `skip`, `take_while`, `skip_while`, `sum`, `min`, `max`, `min_by_key`, `max_by_key`, `count`, `collect` (itself), `to_vec`, `clone`, `drain(a, b)`, `split_off`, `partition`.
`Vec::new()`, `Vec::filled(n, v)`, `Vec::from(xs)`.

Map: `Map::new()`, `insert`, `get`, `get_or`, `contains_key`, `remove`, `keys`, `values`, `entries` (Vec<(k, v)>), `len`, `is_empty`, `clear`, `retain`, `extend`, `clone`, `m[k]`, `m[k] = v`. `for (k, v) in m`.
Set: `Set::new()`, `Set::from(xs)`, `insert`, `contains`, `remove`, `len`, `is_empty`, `clear`, `to_vec`, `extend`.

Option: `is_some`, `is_none`, `unwrap`, `expect`, `unwrap_or`, `unwrap_or_else`, `unwrap_or_default`, `map`, `and_then`, `filter`, `or`, `or_else`, `ok_or`, `ok_or_else`, `is_some_and`, `take`.
Result: `is_ok`, `is_err`, `ok`, `err`, `unwrap`, `expect`, `unwrap_or`, `unwrap_or_else`, `map`, `map_err`, `and_then`, `or_else`.
`Option` and `Result` are unboxed: `Some(x)` and `Ok(x)` are `x` itself. Do not nest `Option<Option<T>>` or `Result<Option<T>, E>` when the inner value may be None and the distinction matters.

int/float: `abs`, `min`, `max`, `clamp`, `pow`, `sqrt`, `floor`, `ceil`, `round`, `signum`, `abs_diff`, `saturating_sub`, `saturating_add`, `checked_div`, `rem_euclid`, `sin`, `cos`, `tan`, `atan2`, `exp`, `ln`, `log10`, `is_finite`, `is_nan`, `to_string`.
Constants: `int::MAX`, `int::MIN`, `float::INFINITY`, `float::NAN`, `float::PI`.
Any: `to_string`, `clone`, `to_json`.

Bytes: `Bytes::new()`, `Bytes::zeroed(n)`, `Bytes::from_str(s)`, `Bytes::from_vec(xs)`, `len`, `get`, `set`, `push`, `extend`, `slice`, `to_str`, `to_vec`, `hex`, `base64`, `Bytes::from_base64`, `read_i32(off)`, `read_u32`, `read_i64`, `read_u16`, `read_f32`, `read_f64`, `write_i32(off, v)` and the matching writes, `ptr()`.

## Runtime libraries

- `@fs`: `read(path) -> Result<str, str>`, `read_bytes(path) -> Result<Bytes, str>`, `write(path, text)`, `write_bytes(path, b)`, `append(path, text)`, `exists`, `is_file`, `is_dir`, `list(dir) -> Result<Vec<str>, str>` (full paths), `mkdir`, `remove`, `remove_dir`, `rename`, `copy`, `size`, `modified` (unix ms), `join(a, b)`, `parent`, `name`, `stem`, `ext`, `absolute`.
- `@os`: `env(name) -> Option<str>`, `set_env`, `args`, `cwd`, `exe`, `home`, `data_dir` (LOCALAPPDATA), `temp_dir`, `pid`, `exit(code)`, `hostname`, `user`, `cpus`, `platform` ("windows").
- `@time`: `now()` unix ms, `mono()` monotonic ms, `sleep(ms)`, `format(ms, "%Y-%m-%d %H:%M")` local time, `format_utc`, `parse(text, fmt) -> Option<int>`, `parts(ms) -> json` {year, month, day, hour, minute, second, weekday}, `from_parts(y, m, d, h, mi, s)`. Durations are plain int milliseconds.
- `@thread`: `spawn(|...| ...) -> Thread`, `t.join()`, `t.is_done()`. Managed code runs one thread at a time; blocking runtime calls release it. `Lock::new()` with `lock()`/`unlock()`; `Flag::new(bool)` with `get`, `set`, `swap`; `Counter::new(int)` with `get`, `set`, `add`, `swap`; `Channel::new()` with `send`, `recv`, `try_recv`, `recv_timeout(ms)`, `close`. Replace `Arc<Mutex<T>>` with the shared object itself, and `AtomicBool` with `Flag`.
- `@process`: `run(cmd, args, input, timeout_ms) -> Result<json, str>` {status, stdout, stderr}; `spawn(cmd, args, opts: json) -> Result<Process, str>` opts {cwd, env, hide, pipe}; `p.pid()`, `p.write(s)`, `p.read_line() -> Option<str>`, `p.read_all()`, `p.wait() -> int`, `p.try_wait() -> Option<int>`, `p.kill()`, `p.close_input()`; `open(target)`.
- `@http`: `HttpRequest::get(url)`, `HttpRequest::post(url)`, `HttpRequest::new(method, url)`; `header(k, v)`, `body(s)`, `body_bytes(b)`, `timeout(ms)`, `redirects(n)`, `limit(bytes)`, `send() -> HttpResponse`; response `status()`, `ok()`, `text()`, `bytes()`, `header(k) -> Option<str>`, `error() -> Option<str>`.
- `@regex`: `Regex::new(pattern) -> Result<Regex, str>`; `is_match`, `find -> Option<str>`, `find_all -> Vec<str>`, `captures -> Option<Vec<str>>`, `replace`, `replace_all`, `split`.
- `@crypto`: `sha256(s) -> hex`, `sha256_bytes`, `random_hex(n)`, `random_int(lo, hi)`, `uuid()`, `protect(s) -> Result<str, str>`, `unprotect(s)` (DPAPI, base64).
- `@url`: `encode(s)`, `decode(s)`, `parse(s) -> Option<json>` {scheme, host, port, path, query, fragment}, `join(base, rel)`.
- `@html`: `to_text(html, width)`.
- `@ffi`: `call(dll, symbol, args...) -> int`; `callf(dll, symbol, args...) -> float`; arguments are int, bool, str (UTF-16 pointer), Bytes (pointer), or null. `utf8(s)` wraps a str as UTF-8. `wide(ptr) -> str`, `cstr(ptr) -> str`, `read(ptr, n) -> Bytes`, `write(ptr, bytes)`, `alloc(n)`, `free(ptr)`, `callback(|a, b, c, d| int) -> int` (window procedure style, up to 4 int args), `com(obj, index, args...) -> int`.
- `@ui`: `SignalBridge` with `set(name, text)`, `get(name)`, `set_i32(name, n)`, `get_i32(name)`, `keep_animating()`, `leaving()`, `leave()`.
- `@ai`: handled by the compiler owner in `llm.mika`. Other modules call `llm::...`.

## Mapping Rust APIs

- `fs::read_to_string` → `fs::read`; `fs::read` → `fs::read_bytes`; `fs::read_dir` → `fs::list`; `create_dir_all` → `fs::mkdir` (recursive); `remove_file` → `fs::remove`; `remove_dir_all` → `fs::remove_dir` (recursive); `canonicalize` → `fs::absolute`; `metadata().len()` → `fs::size`; `PathBuf`/`Path` → `str` with `fs::join`, `fs::parent`, `fs::name`, `fs::stem`, `fs::ext`.
- `Mutex<T>`, `RwLock<T>`, `RefCell<T>`, `Arc<T>`, `OnceLock<T>`, `LazyLock<T>` → the value itself, usually in a `static mut`. `lock().unwrap()` is just the value.
- `AtomicBool` → `Flag`; `AtomicU64`/`AtomicUsize` → `Counter`.
- `mpsc::channel` → `Channel`.
- `Duration` → int milliseconds; `Instant::now()` → `time::mono()`; `t.elapsed()` → `time::mono() - t`.
- `Command::new(c).args(a).output()` → `process::run(c, a, "", 0)`.
- `url::Url::parse` → `url::parse`.
- `HashMap`/`BTreeMap` → `Map`; `HashSet`/`BTreeSet` → `Set`; `VecDeque` → `Vec`.
- `.entry(k).or_insert(v)` → check `contains_key` and insert.
- Iterator chains → the same method names directly on the Vec. `.collect()` is optional.
- `include_str!("../x")` is supported and resolved at compile time relative to the module file.

If a needed capability is missing, add a call to a new function in the matching runtime library and record it in `aot/NEEDS.md` with its signature and meaning. Do not drop behavior silently.

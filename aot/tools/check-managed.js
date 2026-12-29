// Use the in-progress managed frontend without linking its unfinished code generator.
const fs = require('node:fs');
const path = require('node:path');
const cp = require('node:child_process');
const root = path.resolve(__dirname, '../..');
const mikasa = path.resolve(process.env.MIKASA_ROOT || path.join(root, '../Projects/mikasa'));
const managed = path.resolve(process.env.MIKASA_MANAGED_ROOT || mikasa + '-aot');
const prep = path.join(managed, 'crates/mikasa-managed/src/cc/prep.rs');
const build = path.join(root, 'dist/managed-check');
const src = path.join(root, 'aot/src');
const files = fs.readdirSync(src).filter(f => f.endsWith('.mika') && f !== 'word_signals.mika');
if (!files.length || !fs.existsSync(prep)) throw Error('Expected managed modules and ' + prep);
fs.mkdirSync(build, { recursive: true });
fs.writeFileSync(path.join(build, 'main.rs'), fs.readFileSync(path.join(__dirname, 'managed_check.rs'), 'utf8')
  .replace('"PREP_PATH"', JSON.stringify(prep)));
fs.writeFileSync(path.join(build, 'Cargo.toml'), `[workspace]
[package]
name = "moonfall-managed-check"
version = "0.1.0"
edition = "2021"
[[bin]]
name = "check"
path = "main.rs"
[dependencies]
mikasa-syntax = { path = ${JSON.stringify(path.join(mikasa, 'crates/mikasa-syntax'))} }
`);
cp.execFileSync('cargo', ['run', '--quiet', '--manifest-path', path.join(build, 'Cargo.toml'),
  '--', ...files.map(f => path.join(src, f))], { cwd: mikasa, stdio: 'inherit' });

// Compiles the aot/src modules to x64 and runs their named tests.
const fs = require('fs'), path = require('path'), cp = require('child_process');
const root = path.resolve(__dirname, '../..');
const src = path.join(root, 'aot/src');
const mikasa = process.env.MIKASA_MANAGED_ROOT || path.resolve(root, '../mikasa');
const compiler = process.env.MIKASA_MANAGED || ['release', 'debug']
  .map(p => path.join(mikasa, 'target', p, 'mikasa-managed.exe'))
  .filter(f => fs.existsSync(f))
  .sort((a, b) => fs.statSync(b).mtimeMs - fs.statSync(a).mtimeMs)[0];
if (!compiler) {
  console.error(`mikasa-managed.exe not found in ${mikasa}; run cargo build --release -p mikasa-managed there`);
  process.exit(2);
}
const files = process.argv.length > 2
  ? process.argv.slice(2).map(f => f.endsWith('.mika') && fs.existsSync(f) ? path.resolve(f) : path.join(src, f.endsWith('.mika') ? f : `${f}.mika`))
  : fs.readdirSync(src).filter(f => f.endsWith('.mika')).map(f => path.join(src, f))
    .concat(path.join(root, 'aot/tests/native-turn.mika'), path.join(root, 'aot/tests/lanes.mika'), path.join(root, 'aot/tests/rings.mika'), path.join(root, 'aot/tests/planner-boundaries.mika'));
const env = { ...process.env };
let bad = 0, passed = 0;
for (const file of files) {
  const name = path.basename(file);
  const expected = (fs.readFileSync(file, 'utf8').match(/^[ \t]*test\s+"/gm) || []).length;
  if (!expected) {
    console.log(`${name}: no tests`);
    continue;
  }
  const r = cp.spawnSync(compiler, ['test', file], { cwd: root, env, encoding: 'utf8', timeout: 180000 });
  const out = `${r.stdout || ''}${r.stderr || ''}`.trim();
  const count = Number((out.match(/(\d+) tests passed/) || [0, 0])[1]);
  if (r.status === 0 && count === expected) {
    passed += count;
    console.log(`${name}: ${count} ok`);
  } else {
    bad++;
    console.log(`${name}: FAILED (expected ${expected} tests)\n${out || r.error}`);
  }
}
console.log(`${passed} tests passed, ${bad} modules failed`);
process.exit(bad ? 1 : 0);

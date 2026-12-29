// Runs the named tests of the aot/src modules on the Astra VM.
const fs = require('fs'), path = require('path'), cp = require('child_process');
const root = path.resolve(__dirname, '../..');
const src = path.join(root, 'aot/src');
const mikasa = process.env.MIKASA_ROOT || path.resolve(root, '../mikasa');
const built = path.join(mikasa, 'target/debug', process.platform === 'win32' ? 'astra.exe' : 'astra');
const astra = process.env.ASTRA || (fs.existsSync(built) ? built : 'astra');
const files = process.argv.length > 2
  ? process.argv.slice(2).map(f => path.resolve(f))
  : fs.readdirSync(src).filter(f => f.endsWith('.mika')).map(f => path.join(src, f));
let bad = 0;
for (const file of files) {
  const name = path.basename(file);
  if (!/^test "/m.test(fs.readFileSync(file, 'utf8'))) {
    console.log(`${name}: no tests`);
    continue;
  }
  const r = cp.spawnSync(astra, ['test', file], { cwd: root, encoding: 'utf8', timeout: 120000 });
  const out = `${r.stdout || ''}${r.stderr || ''}`.trim();
  if (r.status === 0) console.log(`${name}: ok`);
  else { bad++; console.log(`${name}: FAILED\n${out || r.error}`); }
}
process.exit(bad ? 1 : 0);

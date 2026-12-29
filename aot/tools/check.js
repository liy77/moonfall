// Syntax check for aot/src modules until the managed compiler is built.
const fs = require('fs'), path = require('path'), os = require('os'), cp = require('child_process');
const files = process.argv.slice(2);
let parser = process.env.MOONFALL_PARSER;
const mikasa = process.env.MIKASA_ROOT || path.resolve(__dirname, '../../../Projects/mikasa');
function parseSource(source, managed) {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'moonfall-parse-'));
  try {
    const file = path.join(directory, 'module.mika');
    fs.writeFileSync(file, source);
    const options = { encoding: 'utf8', maxBuffer: 1 << 28 };
    const args = [file, managed ? '--managed' : '--native'];
    if (!parser) {
      const log = cp.execFileSync('cargo', ['build', '--quiet', '--locked', '-p', 'mikasa-syntax',
        '--example', 'parse_source', '--message-format=json-render-diagnostics'], { ...options, cwd: mikasa });
      const artifact = log.trim().split('\n').map(line => JSON.parse(line))
        .find(item => item.target?.name === 'parse_source' && item.executable);
      if (!artifact) throw Error('Missing parse_source executable');
      parser = artifact.executable;
    }
    return cp.execFileSync(parser, args, options);
  } finally {
    fs.rmSync(directory, { recursive: true, force: true });
  }
}
let bad = 0;
function jsonLits(s) {
  let out = '', i = 0;
  while (i < s.length) {
    const c = s[i];
    if (c === '/' && s[i + 1] === '/') { const e = s.indexOf('\n', i); const j = e < 0 ? s.length : e; out += s.slice(i, j); i = j; continue; }
    if (c === '"') { let j = i + 1; while (j < s.length && s[j] !== '"') j += s[j] === '\\' ? 2 : 1; out += s.slice(i, j + 1); i = j + 1; continue; }
    if (s.startsWith('json', i) && !/\w/.test(s[i - 1] || '') && /^json\s*\{/.test(s.slice(i, i + 20))) {
      const o = s.indexOf('{', i); let d = 0, j = o;
      for (; j < s.length; j++) {
        if (s[j] === '"') { j++; while (j < s.length && s[j] !== '"') j += s[j] === '\\' ? 2 : 1; continue; }
        if (s[j] === '{') d++;
        if (s[j] === '}' && --d === 0) break;
      }
      out += 'json_object(' + obj(s.slice(o + 1, j)) + ')'; i = j + 1; continue;
    }
    out += c; i++;
  }
  return out;
}
function obj(body) {
  // turn "k": v pairs into "k", v and nested {...} into json_object(...)
  let out = '', i = 0, depth = 0;
  while (i < body.length) {
    const c = body[i];
    if (c === '"') { let j = i + 1; while (j < body.length && body[j] !== '"') j += body[j] === '\\' ? 2 : 1; out += body.slice(i, j + 1); i = j + 1; continue; }
    if (c === '{' && /(^|[:,\[])\s*$/.test(body.slice(0, i))) {
      let d = 0, j = i;
      for (; j < body.length; j++) {
        if (body[j] === '"') { j++; while (j < body.length && body[j] !== '"') j += body[j] === '\\' ? 2 : 1; continue; }
        if (body[j] === '{') d++;
        if (body[j] === '}' && --d === 0) break;
      }
      out += 'json_object(' + obj(body.slice(i + 1, j)) + ')'; i = j + 1; continue;
    }
    if ('([{'.includes(c)) depth++;
    if (')]}'.includes(c)) depth--;
    if (c === ':' && depth === 0 && body[i + 1] !== ':' && body[i - 1] !== ':') { out += ','; i++; continue; }
    out += c; i++;
  }
  return out;
}
for (const f of files) {
  const src = fs.readFileSync(f, 'utf8');
  const problems = [];
  src.split('\n').forEach((l, n) => {
    const t = l.trim();
    if (t.startsWith('//')) return;
    if (/serde_json|^(pub )?struct |^impl |unsafe |&mut |usize|matches!/.test(t)) problems.push(`${n + 1}: ${t}`);
  });
  let s = jsonLits(src)
    .replace(/^\s*#!?\[[^\n]*\]\s*$/gm, '')
    .replace(/^(\s*)static\s+(?=\S+\s+\w+\()/gm, '$1')
    .replace(/\bjson\b(?=\s+\w+\s*\()/g, 'JsonValue')
    .replace(/<json>/g, '<JsonValue>');
  const r = parseSource(s, path.basename(f) !== 'word_signals.mika');
  for (const l of r.split('\n')) if (l.startsWith('ERR')) problems.push(l);
  const raws = [...r.matchAll(/Raw\(\s*"([^"]*)"/g)].map(m => m[1]);
  for (const x of raws) problems.push('unparsed: ' + x);
  if (problems.length) { bad++; console.log(`${f}\n  ` + problems.slice(0, 30).join('\n  ')); }
  else console.log(`${f}: ok`);
}
process.exit(bad ? 1 : 0);

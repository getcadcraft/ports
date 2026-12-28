// The Node oracle for the small pure helpers of PartCraft 0.17.0's exact-kernel files: brep.js refName / hashText /
// innerPoint, brep-draw.js onceOnly, brep-xcaf.js productName and part-kernels.js kernelInUse. brep.js and brep-draw.js keep
// some of them private, so a copy of the source is made under the OS temp directory with the imports made absolute and the
// functions exported (the JS under test is unchanged). Writes tests/data/brep_helpers_oracle.json.
//   node tests/brep_helpers_oracle.mjs /path/to/partcraft-0.17.0/app tests/data/brep_helpers_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node brep_helpers_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const dir = mkdtempSync(join(tmpdir(), 'bh-'));
async function copy(name, exp) {
  let src = readFileSync(new URL(name, appDir), 'utf8');
  src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`).replace(/import\('\.\/([^']+)'\)/g, (m, f) => `import('${new URL(f, appDir).href}')`);
  src += `\nexport { ${exp} };\n`;
  const file = join(dir, name);
  writeFileSync(file, src);
  return import('file://' + file);
}
const BR = await copy('brep.js', 'hashText, innerPoint');
const RN = (await import(new URL('brep.js', appDir).href)).refName;
const DR = await copy('brep-draw.js', 'onceOnly');
const XC = await import(new URL('brep-xcaf.js', appDir).href);
const PK = await import(new URL('part-kernels.js', appDir).href);
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? null : typeof x === 'number' && !Number.isFinite(x) ? null : x)) ?? 'null');
const cases = [];
const add = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: String(e.message).slice(0, 60) }; } cases.push({ fn, input: enc(input), out: enc(out) }); };

const refs = [
  null, {}, { kind: 'edge' }, { kind: 'face' }, { kind: 'face', name: 'f3.end' }, { kind: 'face', name: '' , feature: 'f1', face: 'start' },
  { kind: 'face', feature: 'f1', face: 'start' }, { kind: 'face', feature: 'f2', face: 'side', entity: 'e4' }, { kind: 'face', feature: 'f2', face: 'side', entity: '' },
  { kind: 'face', feature: 7, face: 0.5, entity: 0 }, { kind: 'face', feature: 7, face: 1e21, entity: 2 }, { kind: 'face', feature: null, face: true }, { kind: 'face', name: 'n', feature: 'x' },
  { kind: 'face', name: 5 }, { kind: 'face', name: 0, feature: 'a', face: 'b' },
];
for (const r of refs) add('refName', r, () => RN(r));

const strs = ['', 'a', 'abc', 'hello world', 'f1.end', 'é', 'Ωmega', '日本語', 'tab\t', 'x'.repeat(300), '\ud83d\ude00', 'a\u0000b', 'CASCADE Topology V3'];
for (const s of strs) add('hashText', s, () => BR.hashText(s));

const polys = [
  [[0, 0], [4, 0], [4, 3], [0, 3]], [[0, 0], [0, 3], [4, 3], [4, 0]], [[0, 0], [1, 0], [1, 5], [3, 5], [3, 0], [4, 0], [4, 6], [0, 6]],
  [[0, 0], [10, 0], [5, 0.001]], [[0, 0]], [[0, 0], [1, 1]], [[0, 0], [0, 0], [0, 0]], [[1e6, 1e6], [1e6 + 2, 1e6], [1e6 + 2, 1e6 + 5]], [[0, 0], [1, 0], [2, 0]],
  [[-5, -5], [5, -5], [5, 5], [-5, 5]], [[0, 0], [1e-9, 0], [1e-9, 1e-9]], [[0, 0], [3, 0], [3, 3], [1, 1], [0, 3]],
];
for (const p of polys) add('innerPoint', p, () => BR.innerPoint(p));

const segsets = [
  [], [[0, 0, 1, 0]], [[0, 0, 1, 0], [1, 0, 0, 0]], [[0, 0, 1, 0], [0, 0, 1, 0], [1, 1, 2, 2]], [[0, 0, 1, 0], [1, 0, 1, 1], [1, 1, 0, 0], [0, 0, 1, 0.000001]],
  [[0, 0, 1e-6, 0], [4e-6, 0, 0, 0]], [[-0.000001, 0, 1, 0], [-0.0000049, 0, 1, 0]], [[1e20, 1e20, 1e21, 0], [1e21, 0, 1e20, 1e20]], [[0.123456, 0.654321, 5, 5], [5, 5, 0.123457, 0.654322]],
  [[2, 3, 4, 5], [4, 5, 2, 3], [4, 5, 2, 3], [2, 3, 4, 6]], [[-0.4e-5, 0, 0, 0], [0, 0, 0, 0]], [[10, 0, 2, 0], [2, 0, 10, 0], [2, 0, 3, 0]],
];
for (const s of segsets) add('onceOnly', s, () => DR.onceOnly(s));

for (const n of ['Part', '', null, undefined, 'Bracket A', 'Café Münchën', "it's", '日本', 'x'.repeat(200), '  padded  ', '\t', 'a\nb', '\ud83d\ude00x', 'Ångström', 'ﬁnal', 'e\u0301', '\u0301', ' ', "'", 'ñandú ñ', 'Ǆ', '한글', '\u1e9b\u0323', 'Å', 'ṩ'])
  add('productName', n, () => XC.productName(n));
for (const v of [true, false, 0, 1, '', 'x', null, undefined]) add('kernelInUse', v, () => PK.kernelInUse(v));

writeFileSync(outArg, JSON.stringify({ app: 'partcraft-0.17.0', cases }));
console.log('ok', cases.length, 'cases');

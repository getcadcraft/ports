// Node oracle for kernel.js (0.17.0) prefixKeys (exported in KRN_SHARED). The four outside key readers (pictureKey, curvesKey, surfacesKey,
// valuesKey) are recorded from the real modules per part, so the Rust side can hand them in.
//   node tests/kernel_keys_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/kernel_keys_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const K = await import(url('kernel.js'));
const S = await import(url('sketch.js'));
const PP = await import(url('picture-params.js'));
const PJ = await import(url('path-joined.js'));
const FS = await import(url('fill-surfaces.js'));
const PV = await import(url('pattern-values.js'));

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const clone = (x) => JSON.parse(JSON.stringify(x));
const cases = [];
const rect = (name, a, b, opts, extra = []) => { const sk = S.newSketch(); S.addRect(sk, a, b, opts); for (const e of extra) e(sk); return { id: name, type: 'sketch', name, plane: { kind: 'XY' }, sketch: sk }; };
const ext = (id, sk, o = {}) => ({ id, type: 'extrude', name: id, sketch: sk, op: 'add', end: 'blind', depth: 5, reverse: false, ...o });
const v = (name, expr) => ({ name, expr });
const parts = [
  ['empty', { name: 'P', features: [] }],
  ['no resolution', { features: [ext('f1', 's1')] }],
  ['resolution', { resolution: 96, features: [ext('f1', 's1'), ext('f2', 's1', { op: 'cut' })] }],
  ['resolution float', { resolution: 64.9, features: [ext('f1', 's1')] }],
  ['resolution negative', { resolution: -5, features: [ext('f1', 's1')] }],
  ['resolution huge', { resolution: 5e9, features: [ext('f1', 's1')] }],
  ['sketch + extrude', { resolution: 64, features: [rect('s1', [0, 0], [10, 6]), ext('f1', 's1')] }],
  ['square sketch', { resolution: 64, features: [rect('s1', [0, 0], [10, 7.3], { square: true }), ext('f1', 's1')] }],
  ['two sketches', { resolution: 64, features: [rect('s1', [0, 0], [10, 6]), rect('s2', [1, 1], [4, 4]), ext('f1', 's1'), ext('f2', 's2', { op: 'cut' })] }],
  ['sketch unsolved', { resolution: 64, features: [rect('s1', [0, 0], [10, 6], {}, [(sk) => { const l = sk.entities.find((e) => e.type === 'line'); const p = sk.entities.find((e) => e.id === l.p2); p.y += 0.8; }]), ext('f1', 's1')] }],
  ['buildWhen on', { features: [ext('f1', 's1', { buildWhen: 'n > 0' }), ext('f2', 's1')], params: { vars: [v('n', '2')] } }],
  ['buildWhen off', { features: [ext('f1', 's1', { buildWhen: 'n > 0' }), ext('f2', 's1')], params: { vars: [v('n', '0')] } }],
  ['buildWhen error', { features: [ext('f1', 's1', { buildWhen: 'zz > 0' })], params: { vars: [v('n', '0')] } }],
  ['buildWhen syntax', { features: [ext('f1', 's1', { buildWhen: '1 +' })] }],
  ['bump', { features: [ext('f1', 's1', { bump: true })] }],
  ['bump sheet row', { sheetCheck: { rows: [{ name: 'a', f: 3 }, { name: 'b', f: 7 }], use: 1 }, features: [ext('f1', 's1', { bump: 1 })] }],
  ['picture', { features: [ext('f1', 's1', { picture: 'logo' })], params: { vars: [] } }],
  ['pathpattern', { features: [{ id: 'f1', type: 'pathpattern', name: 'p', path: [{ curve: 'c1' }, { curve: 'c2' }, { sketch: 's1' }], count: 4 }, { id: 'f2', type: 'sweep', name: 'sw', path: [{ curve: 'c3' }] }, { id: 'f3', type: 'sweep', name: 'sw', path: [] }] }],
  ['boundaryfill', { features: [{ id: 'f1', type: 'boundaryfill', name: 'b', surfaces: [{ surface: 'x1' }, { surface: 'x2' }] }, { id: 'f2', type: 'boundaryfill', name: 'b', surfaces: [] }] }],
  ['pointpattern', { features: [{ id: 'f1', type: 'pointpattern', name: 'pp', values: { 1: { x: '2', y: 'n' }, 2: { x: 'n * 2', y: '0' } } }, { id: 'f2', type: 'pointpattern', name: 'pq' }], params: { vars: [v('n', '3')] } }],
  ['point mass', { bodyInfo: { f1: { ref: true }, f2: { ref: false }, f3: { ref: 1 } }, features: [{ id: 'f9', type: 'point', name: 'pt', mode: 'mass' }, { id: 'f8', type: 'point', name: 'pt', mode: 'xyz' }] }],
  ['point mass no info', { features: [{ id: 'f9', type: 'point', name: 'pt', mode: 'mass' }] }],
  ['unicode names', { features: [ext('f1', 's1', { name: 'Ünï — 😀 \u2028 "q"' })] }],
  ['same ids', { features: [ext('f1', 's1', { buildWhen: 'a' }), ext('f1', 's1', { buildWhen: 'b' })], params: { vars: [v('a', '0'), v('b', '1')] } }],
  ['many features', { resolution: 32, features: Array.from({ length: 40 }, (_, i) => ext('f' + (i + 1), 's1', { depth: i + 0.5 })) }],
  ['non-finite depth', { features: [ext('f1', 's1', { depth: NaN }), ext('f2', 's1', { depth: Infinity })] }],
];
for (const [name, part] of parts) {
  const rec = { picture: {}, curves: {}, surfaces: {}, values: {} };
  for (const f of part.features) {
    if (f.picture) rec.picture[f.picture] = PP.pictureKey(part, f.picture);
    if ((f.type === 'pathpattern' || f.type === 'sweep') && f.path) rec.curves[JSON.stringify(f.path)] = PJ.curvesKey(part, f.path);
    if (f.type === 'boundaryfill' && f.surfaces?.length) rec.surfaces[JSON.stringify(f.surfaces)] = FS.surfacesKey(part, f.surfaces);
    if (f.type === 'pointpattern' && f.values) rec.values[f.id] = PV.valuesKey(part, f);
  }
  const p = clone(part);
  let out;
  try { const keys = K.KRN_SHARED.prefixKeys(p); out = { ok: { keys, solved: J(p.features.filter((f) => f.type === 'sketch').map((f) => f.sketch)) } }; } catch (e) { out = { err: String(e && e.message) }; }
  cases.push({ op: 'prefixKeys', args: { name, part: J(part), ext: rec }, out });
}
process.stdout.write(JSON.stringify({ cases }));

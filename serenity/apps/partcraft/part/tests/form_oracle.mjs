// The Node oracle for `form.js` (0.17.0): runs the module on cases I chose (good and hostile) and saves what it answered in
// `tests/data/form_oracle.json`, which `tests/form_oracle.rs` replays against the Rust. The i18n catalog is the module's own
// lang/en.json without the 20 keys no Rust catalog has yet (so a refusal reads as the key there, as `t` gives it in Rust).
// Run from the crate directory:
//   node tests/form_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/form_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';

const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
const strings = JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8'));
const MISSING = ['form.err.circ_axis', 'form.err.circ_count', 'form.err.circ_edit', 'form.err.circ_empty', 'form.err.circ_open', 'form.err.circ_span', 'form.err.loop_dist', 'form.err.outline_coarse', 'form.err.outline_corners', 'form.err.outline_cross', 'form.err.outline_few', 'form.err.outline_flat', 'form.err.outline_height', 'form.err.sym_cut', 'form.err.sym_line', 'form.err.sym_miss', 'form.err.sym_plane'];
for (const k of MISSING) delete strings[k];
I18N.init({ locale: 'en', strings });
const F = await import(url('form.js'));

const bases = {};
const cases = [];
const sum3 = (ps) => ps.reduce((s, p) => [s[0] + p[0], s[1] + p[1], s[2] + p[2]], [0, 0, 0]);
const wsum3 = (ps) => ps.reduce((s, p, i) => [s[0] + (i + 1) * p[0], s[1] + (i + 1) * p[1], s[2] + (i + 1) * p[2]], [0, 0, 0]);
const vsum = (verts) => (verts.length <= 24 ? verts : { n: verts.length, sum: sum3(verts), wsum: wsum3(verts), first: verts[0] ?? null, last: verts[verts.length - 1] ?? null });
const isForm = (x) => x && typeof x === 'object' && x.format === 'partcraft-form';
const fsum = (faces) => (faces.length <= 30 ? faces : { n: faces.length, len: faces.reduce((a, g) => a + g.length, 0), h: faces.reduce((h, f, i) => (h + (i + 1) * f.reduce((a, b, k) => a + (k + 1) * b, 0)) % 1000003, 0) });
const sumForm = (f) => ({ version: f.version, verts: vsum(f.verts), faces: fsum(f.faces), creases: f.creases, corners: f.corners, sym: f.sym, ...(f.weights ? { weights: f.weights } : {}) });
const enc = (x) => {
  if (isForm(x)) return { form: sumForm(x) };
  if (x && typeof x === 'object' && !Array.isArray(x) && isForm(x.form)) return { ...x, form: sumForm(x.form) };
  return x;
};
const run = (fn) => { try { return { ok: enc(fn()) }; } catch (e) { return { err: e.message }; } };
// a case: op name, the base form (a key of bases) or null, the arguments (plain JSON), the answer
const named = {};
const C = (op, base, args, fn) => { if (base && !(base in bases) && base in named) bases[base] = named[base]; cases.push({ op, base, args, out: run(fn) }); };
const B = (name, f) => { bases[name] = f; return f; };
const sel = (o) => o;

// ---------------------------------------------------------------- read (good and hostile)
const box2 = B('box2', F.box(2, 2, 2, 100, 100, 100));
const box1 = B('box1', F.box(1, 1, 1, 100, 100, 100));
const pl22 = B('plane22', F.plane(2, 2, 100, 100));
const cyl = B('cyl82', F.cylinder(8, 2, 50, 100, true));
const cyl1 = B('cyl81', F.cylinder(8, 1, 50, 100, true));
const cylOpen = B('cyl82open', F.cylinder(8, 2, 50, 100, false));
const tor = B('torus86', F.torus(8, 6, 50, 20));
const readCases = [
  F.toJSON(box2), JSON.stringify(box1), 'not json', null, 5, {}, { format: 'partcraft-form' },
  { format: 'partcraft-form', version: 0, verts: [], faces: [] }, { format: 'partcraft-form', version: 1.5, verts: [], faces: [] },
  { format: 'partcraft-form', version: 5, verts: [], faces: [] },
  { format: 'partcraft-form', version: 1, verts: 'x', faces: [] }, { format: 'partcraft-form', version: 1, verts: [], faces: 'x' },
  { format: 'partcraft-form', version: 1, verts: [[0, 0]], faces: [] }, { format: 'partcraft-form', version: 1, verts: [[0, 0, 2e6]], faces: [] },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]] },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1]] },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 1]] },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 5]] },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0]], faces: [[0, 1, 2], [0, 1, 3]] },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], creases: [[0, 1, 5], [1, 0, 3], [0, 2, 1]] },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], creases: [[0, 1, 11]] },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], creases: 3 },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], corners: [0, 0, 2] },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], corners: [0, 7] },
  { format: 'partcraft-form', version: 4, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], weights: [[0, 2], [2, 0.5]] },
  { format: 'partcraft-form', version: 4, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], weights: [[0, 2], [0, 3]] },
  { format: 'partcraft-form', version: 4, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], weights: [[0, 20]] },
  { format: 'partcraft-form', version: 4, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], weights: [[0, 1]] },
  { format: 'partcraft-form', version: 4, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], weights: 'x' },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { axis: 'x', at: 0, side: 1 } },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { axis: 'w', at: 0 } },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { axis: 'x', at: 0, side: 2 } },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { axis: 'z', at: 1e7 } },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { origin: [0, 0, 0], normal: [0, 0, 1], side: -1, ref: { kind: 'ref', feature: 'p1' } } },
  { format: 'partcraft-form', version: 2, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { origin: [0, 0, 0], normal: [0, 0, 2] } },
  { format: 'partcraft-form', version: 2, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { origin: [0, 0, 0], normal: [0, 0, 1], ref: { kind: 'ref', feature: '' } } },
  { format: 'partcraft-form', version: 2, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { origin: [0, 0, 0], normal: [0, 0, 1], ref: { kind: 'x', feature: 'a' } } },
  { format: 'partcraft-form', version: 3, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { kind: 'circular', origin: [0, 0, 0], axis: [0, 1, 0], start: [1, 0, 0], count: 4 } },
  { format: 'partcraft-form', version: 3, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { kind: 'circular', origin: [0, 0, 0], axis: [0, 1, 0], start: [1, 0, 0], count: 4, mirror: true, ref: { kind: 'ref', feature: 'axis1' } } },
  { format: 'partcraft-form', version: 3, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { kind: 'circular', origin: [0, 0, 0], axis: [0, 1, 0], start: [1, 0, 0], count: 1 } },
  { format: 'partcraft-form', version: 3, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { kind: 'circular', origin: [0, 0, 0], axis: [0, 1, 0], start: [0, 1, 0], count: 4 } },
  { format: 'partcraft-form', version: 3, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { kind: 'circular', origin: [0, 0, 0], axis: [0, 2, 0], start: [1, 0, 0], count: 4 } },
  { format: 'partcraft-form', version: 3, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { kind: 'circular', origin: [0, 0, 0], axis: [0, 1, 0], start: [1, 0, 0], count: 4, mirror: 'yes' } },
  { format: 'partcraft-form', version: 3, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: { kind: 'linear' } },
  { format: 'partcraft-form', version: 3, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: null },
  { format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [1, 0, 0], [0, 1, 0]], faces: [[0, 1, 2]], sym: 'x' },
];
for (const r of readCases) cases.push({ op: 'readForm', base: null, args: { raw: r }, out: run(() => F.readForm(r)) });

// ---------------------------------------------------------------- primitives
const prim = (name, args) => cases.push({ op: name, base: null, args: { a: args }, out: run(() => F[name](...args)) });
prim('box', []); prim('box', [3, 2, 1, 10, 20, 30]); prim('box', [0, 99, 2.5, 1, 1, 1]); prim('box', [2, 2, 2, 2, 2, 2]);
prim('plane', []); prim('plane', [3, 2, 60, 40]); prim('plane', [0, 100, 1, 1]);
prim('cylinder', []); prim('cylinder', [5, 3, 10, 20, false]); prim('cylinder', [2, 0, 10, 20, true]);
prim('torus', []); prim('torus', [5, 4, 30, 10]); prim('torus', [1, 100, 30, 10]);
prim('sphere', [2, 50, false]); prim('sphere', [2, 50, true]); prim('sphere', [3, 10, true]);
prim('box', [NaN, 1, 1]); prim('box', [2, NaN, 2]); prim('plane', [NaN, 2]); prim('torus', [NaN, 5]); prim('cylinder', [NaN, 1, 5, 5, true]); prim('cylinder', [NaN, 1, 5, 5, false]);
prim('torusFitted', [8, 6, 50, 20]); prim('torusFitted', [6, 4, 30, 10]);

// ---------------------------------------------------------------- bases with creases, corners, weights
const edgeKeys = (f) => F.cageEdges(f).map((e) => e.key);
const ekey = (f, i) => edgeKeys(f)[i];
const boxC = B('boxCrease', F.crease(F.crease(box2, [ekey(box2, 0), ekey(box2, 1), ekey(box2, 5)], 10), [ekey(box2, 9), ekey(box2, 12)], 2.5));
const boxCW = B('boxCornerWeight', F.setWeights(F.setCorners(boxC, [0, 5], true), [1, 2, 8], 3));
const hole1 = B('boxHole', F.deleteFaces(box2, [0]));
const hole2 = B('boxTwoHoles', F.deleteFaces(box2, [0, 23]));
const strip = B('plane32', F.plane(3, 2, 60, 40));
const tri = B('tri', F.readForm({ format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [10, 0, 0], [0, 10, 0], [10, 10, 5], [5, 5, 12]], faces: [[0, 1, 2], [1, 3, 2], [2, 3, 4]], creases: [[1, 2, 1.5]], corners: [4] }));
const ngon = B('ngon', F.readForm({ format: 'partcraft-form', version: 1, verts: [[0, 0, 0], [10, 0, 0], [15, 8, 0], [5, 14, 0], [-5, 8, 0], [5, 5, 10]], faces: [[0, 1, 2, 3, 4], [0, 5, 1], [1, 5, 2], [2, 5, 3], [3, 5, 4], [4, 5, 0]] }));
const all = { box2, box1, pl22, cyl, cyl1, cylOpen, tor, boxC, boxCW, hole1, hole2, strip, tri, ngon };
Object.assign(named, all, { tri, ngon });

// ---------------------------------------------------------------- subdivision, patches, limit surface
const meshSummary = (m) => ({ nP: m.P.length, nF: m.F.length, sumP: m.P.reduce((s, p) => s + p.reduce((a, b) => a + b, 0), 0), wsumP: m.P.reduce((s, p, i) => s + (i + 1) * p.reduce((a, b) => a + b, 0), 0), faces: m.F.length > 200 ? { n: m.F.length, hash: m.F.reduce((h, f, i) => (h + (i + 1) * f.reduce((a, b, k) => a + (k + 1) * b, 0)) % 1000003, 0) } : m.F, W: [...m.W].sort((a, b) => (a[0] < b[0] ? -1 : 1)).map(([k, w]) => [k, w === Infinity ? 'inf' : w]).slice(0, 12), nW: m.W.size, H: !!m.H });
const limSum = (m, t) => { let s = [0, 0, 0], n = 0; for (let v = 0; v < m.P.length; v++) { if (!t.ve[v].length) continue; const p = F.limitPoint(m, t, v); s = [s[0] + (v + 1) * p[0], s[1] + (v + 1) * p[1], s[2] + (v + 1) * p[2]]; n++; } return { n, s }; };
const nrmSum = (m, t) => { let s = [0, 0, 0], n = 0, nulls = 0; for (let v = 0; v < m.P.length; v++) { if (!t.ve[v].length) continue; const p = F.tangentNormal(m, t, v); if (!p) { nulls++; continue; } s = [s[0] + (v + 1) * p[0], s[1] + (v + 1) * p[1], s[2] + (v + 1) * p[2]]; n++; } return { n, nulls, s }; };
for (const [name, f] of Object.entries(all)) {
  for (const k of [0, 1, 2]) {
    if (name === 'cyl82' && k > 1) continue;
    C('refine', name, { k }, () => { const m = F.refine(f, k); const t = F.topo(m); const quads = m.F.every((g) => g.length === 4); return { mesh: meshSummary(m), lim: quads ? limSum(m, t) : null, nrm: quads && k >= 1 ? nrmSum(m, t) : null, edges: t.E.size }; });
  }
  C('conversionLevel', name, { level: null }, () => F.conversionLevel(f));
  C('conversionLevel', name, { level: 3 }, () => F.conversionLevel(f, 3));
  C('conversionLevel', name, { level: 9.4 }, () => F.conversionLevel(f, 9.4));
  C('formStats', name, {}, () => F.formStats(f));
  C('cageEdges', name, {}, () => { const e = F.cageEdges(f); return { n: e.length, boundary: e.filter((x) => x.boundary).length, wsum: e.reduce((a, x, i) => a + (i + 1) * (x.a * 3 + x.b * 5 + x.w), 0), first: e.slice(0, 3) }; });
  C('patches', name, { level: null }, () => {
    const pr = F.patches(f);
    const flat = pr.patches.flatMap((p) => p.b.flat(2));
    const rep = F.patchReport(pr, 5);
    return { level: pr.level, n: pr.patches.length, exact: pr.exact, approx: pr.approx, irregular: pr.irregular, sumB: flat.reduce((a, b) => a + b, 0), wsumB: flat.reduce((a, b, i) => a + (i + 1) * b, 0), first: pr.patches[0].b, roots: pr.patches.map((p) => p.root).slice(0, 100), flags: pr.patches.map((p) => p.exact).slice(0, 100), uvsum: pr.patches.reduce((s, p) => s + p.uv.reduce((a, q) => a + q[0] + 2 * q[1], 0), 0), rep };
  });
  C('patches', name, { level: 2 }, () => { const pr = F.patches(f, { level: 2 }); const flat = pr.patches.flatMap((p) => p.b.flat(2)); return { level: pr.level, n: pr.patches.length, exact: pr.exact, irregular: pr.irregular, sumB: flat.reduce((a, b) => a + b, 0), rep: F.patchReport(pr, 3) }; });
  C('limitMesh', name, { level: 2 }, () => { const r = F.limitMesh(f, 2); return { np: r.positions.length, sum: [...r.positions].reduce((a, b) => a + b, 0), idx: [...r.indices].reduce((a, b, i) => a + (i + 1) * b, 0) % 1000003, ni: r.indices.length, triFace: r.triFace.reduce((a, b, i) => a + (i + 1) * b, 0), nt: r.triFace.length }; });
  C('limitSamples', name, { k: 1, extra: 2 }, () => { const r = F.limitSamples(f, 1, 2); return { n: r.length, s: r.reduce((a, q) => [a[0] + q.p[0] + q.uv[0], a[1] + q.p[1] + q.uv[1], a[2] + q.p[2]], [0, 0, 0]), first: r[0], faces: r.reduce((a, q, i) => a + (i + 1) * q.face, 0) }; });
}
C('patches', null, {}, () => F.patches(F.emptyForm()));
C('quadPatch', 'tri', {}, () => { const m = F.meshOf(bases.tri); return F.quadPatch(m, F.topo(m), 0); });

// ---------------------------------------------------------------- selections, loops, rings
for (const [name, f] of Object.entries({ box2, cyl, tor, hole1, boxC, strip, ngon })) {
  const ks = edgeKeys(f);
  for (const i of [0, 1, 7, 13, ks.length - 1]) {
    if (i < 0 || i >= ks.length) continue;
    C('edgeLoop', name, { key: ks[i] }, () => F.edgeLoop(f, ks[i]));
    C('edgeRing', name, { key: ks[i] }, () => F.edgeRing(f, ks[i]));
    C('loopPreview', name, { key: ks[i], t: 0.3 }, () => F.loopPreview(f, ks[i], 0.3));
    C('loopEnds', name, { key: ks[i] }, () => F.loopEnds(f, ks[i]));
    C('loopShare', name, { key: ks[i], distance: 10 }, () => F.loopShare(f, ks[i], { distance: 10 }));
    C('loopShare', name, { key: ks[i], percent: 25 }, () => F.loopShare(f, ks[i], { percent: 25 }));
  }
}
C('edgeLoop', 'box2', { key: '999,1000' }, () => F.edgeLoop(box2, '999,1000'));
C('edgeRing', 'box2', { key: '999,1000' }, () => F.edgeRing(box2, '999,1000'));
C('loopShare', 'box2', { key: ekey(box2, 0), distance: 1e9 }, () => F.loopShare(box2, ekey(box2, 0), { distance: 1e9 }));
C('loopShare', 'box2', { key: ekey(box2, 0), percent: 150 }, () => F.loopShare(box2, ekey(box2, 0), { percent: 150 }));
C('loopShare', 'box2', { key: ekey(box2, 0), distance: NaN }, () => F.loopShare(box2, ekey(box2, 0), { distance: NaN }));
C('loopShare', 'box2', { key: ekey(box2, 0) }, () => F.loopShare(box2, ekey(box2, 0)));
C('loopPreview', 'box2', { key: ekey(box2, 0), t: 1.5 }, () => F.loopPreview(box2, ekey(box2, 0), 1.5));
C('selVerts', 'box2', { sel: { verts: [0, 1, 999], edges: ['2,3'], faces: [4, 77] } }, () => F.selVerts(box2, { verts: [0, 1, 999], edges: ['2,3'], faces: [4, 77] }));

// ---------------------------------------------------------------- the edits
const M = (name, f, op, args, fn) => C(op, name, args, fn);
for (const [name, f] of Object.entries({ box2, pl22, cyl, tor, boxCW, tri, ngon, hole1 })) {
  const ks = edgeKeys(f);
  M(name, f, 'extrudeFaces', { ids: [0], dist: 10 }, () => F.extrudeFaces(f, [0], 10));
  M(name, f, 'extrudeFaces', { ids: [0, 1, 2], dist: -7 }, () => F.extrudeFaces(f, [0, 1, 2], -7));
  M(name, f, 'extrudeFaces', { ids: [], dist: 1 }, () => F.extrudeFaces(f, [], 1));
  M(name, f, 'extrudeFaces', { ids: [99999], dist: 1 }, () => F.extrudeFaces(f, [99999], 1));
  M(name, f, 'insertEdgeLoop', { key: ks[0], t: 0.5 }, () => F.insertEdgeLoop(f, ks[0], 0.5));
  M(name, f, 'insertEdgeLoop', { key: ks[3], t: 0.25 }, () => F.insertEdgeLoop(f, ks[3], 0.25));
  M(name, f, 'insertEdgeLoop', { key: ks[ks.length - 1], t: 0.75 }, () => F.insertEdgeLoop(f, ks[ks.length - 1], 0.75));
  M(name, f, 'insertEdgeLoop', { key: ks[0], t: 0 }, () => F.insertEdgeLoop(f, ks[0], 0));
  M(name, f, 'insertPoint', { key: ks[2], t: 0.4 }, () => F.insertPoint(f, ks[2], 0.4));
  M(name, f, 'subdivideFaces', { ids: [0, 1] }, () => F.subdivideFaces(f, [0, 1]));
  M(name, f, 'subdivideFaces', { ids: [] }, () => F.subdivideFaces(f, []));
  M(name, f, 'deleteFaces', { ids: [0, 2] }, () => F.deleteFaces(f, [0, 2]));
  M(name, f, 'deleteVerts', { ids: [0] }, () => F.deleteVerts(f, [0]));
  M(name, f, 'deleteEdges', { keys: [ks[1]] }, () => F.deleteEdges(f, [ks[1]]));
  M(name, f, 'deleteEdges', { keys: [ks[1], ks[4]] }, () => F.deleteEdges(f, [ks[1], ks[4]]));
  M(name, f, 'weld', { ids: [0, 1] }, () => F.weld(f, [0, 1]));
  M(name, f, 'weld', { ids: [0, 2, 3] }, () => F.weld(f, [0, 2, 3]));
  M(name, f, 'weld', { ids: [0] }, () => F.weld(f, [0]));
  M(name, f, 'crease', { keys: [ks[0], ks[2]], w: 10 }, () => F.crease(f, [ks[0], ks[2]], 10));
  M(name, f, 'crease', { keys: [ks[0]], w: 1.5 }, () => F.crease(f, [ks[0]], 1.5));
  M(name, f, 'crease', { keys: [ks[0]], w: 11 }, () => F.crease(f, [ks[0]], 11));
  M(name, f, 'crease', { keys: ['999,1000'], w: 3 }, () => F.crease(f, ['999,1000'], 3));
  M(name, f, 'uncrease', { keys: [ks[0], ks[1]] }, () => F.uncrease(f, [ks[0], ks[1]]));
  M(name, f, 'setWeights', { ids: [0, 3], w: 2.5 }, () => F.setWeights(f, [0, 3], 2.5));
  M(name, f, 'setWeights', { ids: [0], w: 1 }, () => F.setWeights(f, [0], 1));
  M(name, f, 'setWeights', { ids: [0], w: 0.01 }, () => F.setWeights(f, [0], 0.01));
  M(name, f, 'setWeights', { ids: [], w: 2 }, () => F.setWeights(f, [], 2));
  M(name, f, 'setCorners', { ids: [0, 2], on: true }, () => F.setCorners(f, [0, 2], true));
  M(name, f, 'setCorners', { ids: [0, 2], on: false }, () => F.setCorners(f, [0, 2], false));
  M(name, f, 'transform', { sel: { verts: [0, 1] }, M4: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 5, 6, 7, 1], soft: 0 }, () => F.transform(f, { verts: [0, 1] }, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 5, 6, 7, 1]));
  M(name, f, 'transform', { sel: { faces: [0] }, M4: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 5, 6, 7, 1], soft: 60 }, () => F.transform(f, { faces: [0] }, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 5, 6, 7, 1], { soft: 60 }));
  M(name, f, 'rotate', { sel: { verts: [0, 1, 2] }, center: [1, 2, 3], axis: [0, 1, 1], deg: 33, soft: 40 }, () => F.rotate(f, { verts: [0, 1, 2] }, [1, 2, 3], [0, 1, 1], 33, { soft: 40 }));
  M(name, f, 'scale', { sel: { verts: [0, 1, 2] }, center: [1, 2, 3], s: [2, 1, 0.5], soft: 0 }, () => F.scale(f, { verts: [0, 1, 2] }, [1, 2, 3], [2, 1, 0.5]));
  M(name, f, 'scale', { sel: { verts: [0, 1, 2, 3] }, center: [0, 0, 0], s: 1.5, soft: 30 }, () => F.scale(f, { verts: [0, 1, 2, 3] }, [0, 0, 0], 1.5, { soft: 30 }));
  M(name, f, 'move', { sel: { edges: [ks[0]] }, d: [1, 2, 3], soft: 0 }, () => F.move(f, { edges: [ks[0]] }, [1, 2, 3]));
  M(name, f, 'selCenter', { sel: { verts: [0, 1, 2] } }, () => F.selCenter(f, { verts: [0, 1, 2] }));
  M(name, f, 'flatten', { sel: { verts: [0, 1, 2, 3] }, pl: null }, () => F.flatten(f, { verts: [0, 1, 2, 3] }));
  M(name, f, 'flatten', { sel: { verts: [0, 1] }, pl: null }, () => F.flatten(f, { verts: [0, 1] }));
  M(name, f, 'flatten', { sel: { verts: [0, 1] }, pl: { o: [0, 1, 0], n: [0, 2, 0] } }, () => F.flatten(f, { verts: [0, 1] }, { o: [0, 1, 0], n: [0, 2, 0] }));
  M(name, f, 'fillHole', { key: ks[0] }, () => F.fillHole(f, ks[0]));
  M(name, f, 'boundaryLoop', { key: ks[0] }, () => F.boundaryLoop(f, ks[0]));
  M(name, f, 'extrudeEdges', { keys: [ks[0]], vec: [0, 0, 10] }, () => F.extrudeEdges(f, [ks[0]], [0, 0, 10]));
  M(name, f, 'addFace', { pts: [[0, 0, 100], [10, 0, 100], [0, 10, 100]], tol: 1e-6 }, () => F.addFace(f, [[0, 0, 100], [10, 0, 100], [0, 10, 100]]));
  M(name, f, 'addFace', { pts: [0, 1, [3, 3, 3]], tol: 1e-6 }, () => F.addFace(f, [0, 1, [3, 3, 3]]));
  M(name, f, 'addFace', { pts: [0, 0, 1], tol: 1e-6 }, () => F.addFace(f, [0, 0, 1]));
  M(name, f, 'addFace', { pts: [0, 1], tol: 1e-6 }, () => F.addFace(f, [0, 1]));
  M(name, f, 'addFace', { pts: [0, 1, 99999], tol: 1e-6 }, () => F.addFace(f, [0, 1, 99999]));
}
// boundary edges of the open forms
for (const [name, f] of Object.entries({ hole1, hole2, cylOpen, pl22, strip })) {
  const open = F.cageEdges(f).filter((e) => e.boundary).map((e) => e.key);
  M(name, f, 'boundaryLoop', { key: open[0] }, () => F.boundaryLoop(f, open[0]));
  M(name, f, 'fillHole', { key: open[0] }, () => F.fillHole(f, open[0]));
  M(name, f, 'extrudeEdges', { keys: open.slice(0, 2), vec: [0, 5, 0] }, () => F.extrudeEdges(f, open.slice(0, 2), [0, 5, 0]));
  M(name, f, 'edgeLoop', { key: open[0] }, () => F.edgeLoop(f, open[0]));
  M(name, f, 'edgeRing', { key: open[1] }, () => F.edgeRing(f, open[1]));
}
// bridge
C('bridge', 'cyl81', { A: { face: 8 }, B: { face: 9 }, segments: 1 }, () => F.bridge(cyl1, { face: 8 }, { face: 9 }, { segments: 1 }));
C('bridge', 'cyl81', { A: { face: 8 }, B: { face: 9 }, segments: 3 }, () => F.bridge(cyl1, { face: 8 }, { face: 9 }, { segments: 3 }));
C('bridge', 'cyl81', { A: { face: 8 }, B: { face: 8 }, segments: 1 }, () => F.bridge(cyl1, { face: 8 }, { face: 8 }, { segments: 1 }));
C('bridge', 'cyl81', { A: { face: 0 }, B: { face: 9 }, segments: 1 }, () => F.bridge(cyl1, { face: 0 }, { face: 9 }, { segments: 1 }));
C('bridge', 'cyl81', { A: { face: 8 }, B: { face: 999 }, segments: 1 }, () => F.bridge(cyl1, { face: 8 }, { face: 999 }, { segments: 1 }));
{
  const open = F.cageEdges(hole2).filter((e) => e.boundary).map((e) => e.key);
  const loopA = open[0], loopB = open.find((k) => !F.boundaryLoop(hole2, loopA).some((v) => k.split(',').map(Number).includes(v)));
  C('bridge', 'boxTwoHoles', { A: { edge: loopA }, B: { edge: loopB }, segments: 2 }, () => F.bridge(hole2, { edge: loopA }, { edge: loopB }, { segments: 2 }));
  C('bridge', 'boxTwoHoles', { A: { edge: loopA }, B: { edge: loopA }, segments: 1 }, () => F.bridge(hole2, { edge: loopA }, { edge: loopA }, { segments: 1 }));
}

// ---------------------------------------------------------------- symmetry about a plane
const symX = B('boxSymX', F.setSymmetry(box2, 'x', 0, 1));
const symXn = B('boxSymXneg', F.setSymmetry(box2, 'y', 10, -1));
const symP = B('boxSymPlane', F.setSymmetryPlane(box2, { o: [0, 0, 0], n: [1, 1, 0], side: 1 }));
const symRef = B('boxSymRef', F.setSymmetryPlane(box2, { o: [0, 0, 0], n: [1, 0, 0], side: 1, ref: { feature: 'plane1' } }));
const symRefTilt = B('boxSymRefTilt', F.setSymmetryPlane(box2, { o: [0, 0, 0], n: [1, 0.2, 0], side: 1, ref: { feature: 'plane2' } }));
const symT = B('torusSymZ', F.setSymmetry(tor, 'z', 0, 1));
for (const [name, f, args] of [['box2', box2, ['x', 0, 1]], ['box2', box2, ['y', 25, 1]], ['box2', box2, ['z', -10, -1]], ['box2', box2, ['x', 500, 1]], ['box2', box2, ['x', 1e9, 1]], ['box2', box2, ['q', 0, 1]], ['box2', box2, ['x', NaN, 1]], ['tor', tor, ['x', 0, 1]], ['tor', tor, ['y', 5, -1]], ['cyl', cyl, ['x', 0, 1]], ['cyl', cyl, ['z', 3, 1]], ['pl22', pl22, ['x', 0, 1]], ['pl22', pl22, ['x', 100, 1]], ['tri', tri, ['x', 5, 1]], ['ngon', ngon, ['x', 5, 1]], ['ngon', ngon, ['y', 4, -1]], ['boxCrease', boxC, ['x', 0, 1]], ['boxCornerWeight', boxCW, ['x', 0, 1]], ['boxCornerWeight', boxCW, ['y', 0, -1]]]) {
  C('setSymmetry', name, { a: args }, () => F.setSymmetry(f, ...args));
}
for (const [name, f, o] of [['box2', box2, { o: [0, 0, 0], n: [1, 1, 0] }], ['box2', box2, { o: [0, 0, 0], n: [0, 0, 0] }], ['box2', box2, { o: [0, 0, 1e7], n: [0, 0, 1] }], ['box2', box2, { o: [10, 0, 0], n: [1, 0, 0], ref: { feature: 'p' } }], ['box2', box2, { o: [0, 0, 0], n: [0, 0, -1], side: 1 }], ['tor', tor, { o: [0, 0, 0], n: [1, 0, 1] }], ['ngon', ngon, { o: [0, 0, 0], n: [1, 2, 3] }], ['tri', tri, { o: [5, 5, 0], n: [1, 0, 0], ref: { feature: 'r' } }]]) {
  C('setSymmetryPlane', name, { o }, () => F.setSymmetryPlane(f, o));
}
C('planeThrough', null, { a: [0, 0, 0], b: [1, 0, 0], c: [0, 1, 0] }, () => F.planeThrough([0, 0, 0], [1, 0, 0], [0, 1, 0]));
C('planeThrough', null, { a: [0, 0, 0], b: [1, 0, 0], c: [2, 0, 0] }, () => F.planeThrough([0, 0, 0], [1, 0, 0], [2, 0, 0]));
for (const [name, f] of Object.entries({ boxSymX: symX, boxSymXneg: symXn, boxSymPlane: symP, boxSymRef: symRef, torusSymZ: symT, box2 })) {
  C('partners', name, {}, () => F.partners(f));
  C('resym', name, {}, () => F.resym(f));
  C('clearSymmetry', name, {}, () => F.clearSymmetry(f));
  C('symPlane', name, {}, () => (f.sym ? F.symPlane(f.sym) : null));
}
for (const [name, pl] of [['boxSymRef', { o: [0, 0, 0], n: [1, 0, 0] }], ['boxSymRef', { o: [3, 0, 0], n: [1, 0, 0] }], ['boxSymRef', { o: [0, 0, 0], n: [1, 0.3, 0] }], ['boxSymRef', { o: [0, 0, 0], n: [-1, 0, 0.1] }], ['boxSymRef', { o: [-40, 0, 0], n: [1, 0, 0] }], ['boxSymRef', { o: [1e7, 0, 0], n: [1, 0, 0] }], ['boxSymRefTilt', { o: [0, 0, 0], n: [1, 0, 0] }], ['boxSymRefTilt', { o: [0, 0, 0], n: [1, 0.5, 0.2] }], ['boxSymX', { o: [0, 0, 0], n: [1, 0, 1] }], ['box2', { o: [0, 0, 0], n: [1, 0, 1] }]]) {
  C('followPlane', name, { plane: pl }, () => F.followPlane(bases[name], pl));
}
// edits on symmetric cages
for (const [name, f] of Object.entries({ boxSymX: symX, boxSymXneg: symXn, boxSymPlane: symP, boxSymRef: symRef, torusSymZ: symT })) {
  const ks = edgeKeys(f);
  const nf = f.faces.length, nv = f.verts.length;
  M(name, f, 'extrudeFaces', { ids: [0], dist: 8 }, () => F.extrudeFaces(f, [0], 8));
  M(name, f, 'extrudeFaces', { ids: [nf - 1], dist: 8 }, () => F.extrudeFaces(f, [nf - 1], 8));
  M(name, f, 'extrudeFaces', { ids: [0, nf - 1], dist: 8 }, () => F.extrudeFaces(f, [0, nf - 1], 8));
  M(name, f, 'insertEdgeLoop', { key: ks[2], t: 0.3 }, () => F.insertEdgeLoop(f, ks[2], 0.3));
  M(name, f, 'insertEdgeLoop', { key: ks[ks.length - 3], t: 0.3 }, () => F.insertEdgeLoop(f, ks[ks.length - 3], 0.3));
  M(name, f, 'loopPreview', { key: ks[2], t: 0.3 }, () => F.loopPreview(f, ks[2], 0.3));
  M(name, f, 'loopPreview', { key: ks[ks.length - 3], t: 0.3 }, () => F.loopPreview(f, ks[ks.length - 3], 0.3));
  M(name, f, 'insertPoint', { key: ks[ks.length - 1], t: 0.5 }, () => F.insertPoint(f, ks[ks.length - 1], 0.5));
  M(name, f, 'subdivideFaces', { ids: [nf - 1] }, () => F.subdivideFaces(f, [nf - 1]));
  M(name, f, 'deleteFaces', { ids: [nf - 1] }, () => F.deleteFaces(f, [nf - 1]));
  M(name, f, 'deleteEdges', { keys: [ks[ks.length - 2]] }, () => F.deleteEdges(f, [ks[ks.length - 2]]));
  M(name, f, 'weld', { ids: [nv - 1, nv - 2] }, () => F.weld(f, [nv - 1, nv - 2]));
  M(name, f, 'crease', { keys: [ks[ks.length - 1]], w: 4 }, () => F.crease(f, [ks[ks.length - 1]], 4));
  M(name, f, 'setWeights', { ids: [nv - 1], w: 2 }, () => F.setWeights(f, [nv - 1], 2));
  M(name, f, 'setCorners', { ids: [nv - 1], on: true }, () => F.setCorners(f, [nv - 1], true));
  M(name, f, 'transform', { sel: { verts: [nv - 1, 0] }, M4: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 3, 4, 5, 1], soft: 0 }, () => F.transform(f, { verts: [nv - 1, 0] }, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 3, 4, 5, 1]));
  M(name, f, 'transform', { sel: { verts: [nv - 1] }, M4: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 3, 4, 5, 1], soft: 70 }, () => F.transform(f, { verts: [nv - 1] }, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 3, 4, 5, 1], { soft: 70 }));
  M(name, f, 'scale', { sel: { verts: [0, 1, 2, nv - 1] }, center: [0, 0, 0], s: 1.2, soft: 0 }, () => F.scale(f, { verts: [0, 1, 2, nv - 1] }, [0, 0, 0], 1.2));
  M(name, f, 'flatten', { sel: { verts: [0, 1, 2, nv - 1] }, pl: null }, () => F.flatten(f, { verts: [0, 1, 2, nv - 1] }));
  M(name, f, 'flatten', { sel: { verts: [0, nv - 1] }, pl: { o: [1, 1, 1], n: [1, 2, 3] } }, () => F.flatten(f, { verts: [0, nv - 1] }, { o: [1, 1, 1], n: [1, 2, 3] }));
  M(name, f, 'addFace', { pts: [0, 1, [3, 3, 3]], tol: 1e-6 }, () => F.addFace(f, [0, 1, [3, 3, 3]]));
  M(name, f, 'extrudeEdges', { keys: [ks[0]], vec: [0, 0, 10] }, () => F.extrudeEdges(f, [ks[0]], [0, 0, 10]));
  M(name, f, 'edgeLoop', { key: ks[3] }, () => F.edgeLoop(f, ks[3]));
}
// a symmetric open surface: fillHole / extrudeEdges / bridge on the kept side
{
  const sp = B('planeSymX', F.setSymmetry(F.plane(3, 4, 60, 40), 'x', 0, 1));
  const open = F.cageEdges(sp).filter((e) => e.boundary).map((e) => e.key);
  C('extrudeEdges', 'planeSymX', { keys: open.slice(0, 2), vec: [0, 5, 0] }, () => F.extrudeEdges(sp, open.slice(0, 2), [0, 5, 0]));
  C('fillHole', 'planeSymX', { key: open[0] }, () => F.fillHole(sp, open[0]));
  C('edgeLoop', 'planeSymX', { key: open[0] }, () => F.edgeLoop(sp, open[0]));
  C('flatten', 'planeSymX', { sel: { verts: [0, 1, 2, 5] }, pl: null }, () => F.flatten(sp, { verts: [0, 1, 2, 5] }));
}

// ---------------------------------------------------------------- circular symmetry
const O = [0, 0, 0], Y = [0, 1, 0];
const circ = (name, f, opts) => C('setSymmetryCircular', name, { opts }, () => F.setSymmetryCircular(f, opts));
circ('torus86', tor, { origin: O, axis: Y, count: 4 });
circ('torus86', tor, { origin: O, axis: Y, count: 4, mirror: true });
circ('torus86', tor, { origin: O, axis: Y, count: 8 });
circ('torus86', tor, { origin: O, axis: Y, count: 2, ref: { feature: 'axis1' } });
circ('torus86', tor, { origin: O, axis: Y, count: 3 });
circ('torus86', tor, { origin: O, axis: Y, count: 4, start: [0, 0, 1] });
circ('torus86', tor, { origin: O, axis: Y, count: 1 });
circ('torus86', tor, { origin: O, axis: Y, count: 65 });
circ('torus86', tor, { origin: O, axis: Y, count: 2.5 });
circ('torus86', tor, { origin: O, axis: [0, 0, 0], count: 4 });
circ('torus86', tor, { origin: [0, 0, 1e7], axis: Y, count: 4 });
circ('cyl82', cyl, { origin: O, axis: Y, count: 4 });
circ('cyl82', cyl, { origin: O, axis: Y, count: 8 });
circ('cyl82', cyl, { origin: O, axis: Y, count: 4, mirror: true });
circ('cyl82open', cylOpen, { origin: O, axis: Y, count: 4 });
circ('cyl82open', cylOpen, { origin: O, axis: Y, count: 8, mirror: true });
circ('box2', box2, { origin: O, axis: Y, count: 4 });
circ('box2', box2, { origin: O, axis: Y, count: 2 });
circ('plane22', pl22, { origin: O, axis: Y, count: 4 });
circ('boxCrease', boxC, { origin: O, axis: Y, count: 4 });
const sector = B('sector', F.readForm({ format: 'partcraft-form', version: 1, verts: [[10, 0, 0], [30, 0, 0], [30, 0, -30], [10, 0, -10], [10, 5, 0], [30, 5, 0], [30, 5, -30], [10, 5, -10]], faces: [[0, 1, 2, 3], [7, 6, 5, 4], [4, 5, 1, 0], [5, 6, 2, 1], [6, 7, 3, 2], [7, 4, 0, 3]] }));
circ('sector', sector, { origin: O, axis: Y, count: 4 });
circ('sector', sector, { origin: O, axis: Y, count: 4, mirror: true });
const tryB = (name, fn) => { try { return B(name, fn()); } catch (e) { process.stderr.write(`base ${name}: ${e.message}\n`); return null; } };
const cT4 = tryB('torusCirc4', () => F.setSymmetryCircular(tor, { origin: O, axis: Y, count: 4 }));
const cT4m = tryB('torusCirc4m', () => F.setSymmetryCircular(tor, { origin: O, axis: Y, count: 4, mirror: true }));
const cT2r = tryB('torusCirc2ref', () => F.setSymmetryCircular(tor, { origin: O, axis: Y, count: 2, ref: { feature: 'axis1' } }));
const cCyl = tryB('cylCirc4open', () => F.setSymmetryCircular(cylOpen, { origin: O, axis: Y, count: 4 }));
const cSec = tryB('sectorCirc4', () => F.setSymmetryCircular(sector, { origin: O, axis: Y, count: 4 }));
for (const [name, f] of Object.entries({ torusCirc4: cT4, torusCirc4m: cT4m, torusCirc2ref: cT2r, cylCirc4open: cCyl, sectorCirc4: cSec }).filter(([, f]) => f)) {
  const ks = edgeKeys(f);
  const nf = f.faces.length, nv = f.verts.length;
  C('sectorMoves', name, {}, () => F.sectorMoves(f.sym).map((g) => ({ flip: g.flip, identity: g.identity, p: g.point([3, 4, 5]), d: g.dir([1, 2, 3]) })));
  C('axisFrame', name, {}, () => F.axisFrame(f.sym));
  C('keptAngle', name, {}, () => F.keptAngle(f.sym));
  C('clearSymmetry', name, {}, () => F.clearSymmetry(f));
  C('resym', name, {}, () => F.resym(f));
  C('partners', name, {}, () => F.partners(f));
  M(name, f, 'extrudeFaces', { ids: [0], dist: 5 }, () => F.extrudeFaces(f, [0], 5));
  M(name, f, 'insertEdgeLoop', { key: ks[2], t: 0.3 }, () => F.insertEdgeLoop(f, ks[2], 0.3));
  M(name, f, 'insertEdgeLoop', { key: ks[ks.length - 1], t: 0.6 }, () => F.insertEdgeLoop(f, ks[ks.length - 1], 0.6));
  M(name, f, 'loopPreview', { key: ks[2], t: 0.3 }, () => F.loopPreview(f, ks[2], 0.3));
  M(name, f, 'insertPoint', { key: ks[1], t: 0.5 }, () => F.insertPoint(f, ks[1], 0.5));
  M(name, f, 'subdivideFaces', { ids: [0] }, () => F.subdivideFaces(f, [0]));
  M(name, f, 'deleteFaces', { ids: [0] }, () => F.deleteFaces(f, [0]));
  M(name, f, 'deleteEdges', { keys: [ks[1]] }, () => F.deleteEdges(f, [ks[1]]));
  M(name, f, 'deleteVerts', { ids: [0] }, () => F.deleteVerts(f, [0]));
  M(name, f, 'weld', { ids: [0, 1] }, () => F.weld(f, [0, 1]));
  M(name, f, 'crease', { keys: [ks[0]], w: 10 }, () => F.crease(f, [ks[0]], 10));
  M(name, f, 'setWeights', { ids: [0], w: 2 }, () => F.setWeights(f, [0], 2));
  M(name, f, 'setCorners', { ids: [0], on: true }, () => F.setCorners(f, [0], true));
  M(name, f, 'transform', { sel: { verts: [0] }, M4: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 3, 0, 1], soft: 0 }, () => F.transform(f, { verts: [0] }, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 3, 0, 1]));
  M(name, f, 'transform', { sel: { verts: [0, 1] }, M4: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 2, 3, 1, 1], soft: 60 }, () => F.transform(f, { verts: [0, 1] }, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 2, 3, 1, 1], { soft: 60 }));
  M(name, f, 'scale', { sel: { verts: [0, 1, 2] }, center: [0, 0, 0], s: 1.1, soft: 0 }, () => F.scale(f, { verts: [0, 1, 2] }, [0, 0, 0], 1.1));
  M(name, f, 'flatten', { sel: { verts: [0, 1, 2, 3] }, pl: null }, () => F.flatten(f, { verts: [0, 1, 2, 3] }));
  M(name, f, 'addFace', { pts: [[20, 40, 0], [30, 40, 0], [30, 40, 10]], tol: 1e-6 }, () => F.addFace(f, [[20, 40, 0], [30, 40, 0], [30, 40, 10]]));
  M(name, f, 'addFace', { pts: [0, 1, [3, 3, 3]], tol: 1e-6 }, () => F.addFace(f, [0, 1, [3, 3, 3]]));
  M(name, f, 'extrudeEdges', { keys: [ks[0]], vec: [0, 5, 0] }, () => F.extrudeEdges(f, [ks[0]], [0, 5, 0]));
  const open = F.cageEdges(f).filter((e) => e.boundary).map((e) => e.key);
  if (open.length) {
    M(name, f, 'fillHole', { key: open[0] }, () => F.fillHole(f, open[0]));
    M(name, f, 'extrudeEdges', { keys: open.slice(0, 2), vec: [0, 5, 0] }, () => F.extrudeEdges(f, open.slice(0, 2), [0, 5, 0]));
  }
  for (const n of [2, 3, 4, 6, 8, 1, 65, 2.5]) C('setSectors', name, { count: n }, () => F.setSectors(f, n));
  C('followAxis', name, { line: { o: [0, 0, 0], d: [0, 1, 0] } }, () => F.followAxis(f, { o: [0, 0, 0], d: [0, 1, 0] }));
  C('followAxis', name, { line: { o: [5, 0, 0], d: [0, 1, 0] } }, () => F.followAxis(f, { o: [5, 0, 0], d: [0, 1, 0] }));
  C('followAxis', name, { line: { o: [0, 0, 0], d: [0, 1, 0.3] } }, () => F.followAxis(f, { o: [0, 0, 0], d: [0, 1, 0.3] }));
  C('followAxis', name, { line: { o: [1e7, 0, 0], d: [0, -1, 0.2] } }, () => F.followAxis(f, { o: [1e7, 0, 0], d: [0, -1, 0.2] }));
}
C('setSectors', 'box2', { count: 4 }, () => F.setSectors(box2, 4));
{
  if (cT4) C('bridge', 'torusCirc4', { A: { face: 0 }, B: { face: 1 }, segments: 1 }, () => F.bridge(cT4, { face: 0 }, { face: 1 }, { segments: 1 }));
}

// ---------------------------------------------------------------- fits
const proj = (R) => (p) => { const l = Math.hypot(...p) || 1; return p.map((x) => (x / l) * R); };
for (const [name, f] of Object.entries({ box2, boxSymX: symX, torusCirc4: cT4, cyl }).filter(([, f]) => f)) {
  C('fitTo', name, { R: 60, rounds: 30 }, () => F.fitTo(f, proj(60), 30));
  C('pullTo', name, { R: 60, opts: {} }, () => { const r = F.pullTo(f, proj(60), {}); return { form: r.form, moved: r.moved, worst: r.worst, skipped: r.skipped, rounds: r.rounds }; });
  C('pullTo', name, { R: 70, opts: { verts: [0, 1, 2], gap: 3, rounds: 20 } }, () => { const r = F.pullTo(f, proj(70), { verts: [0, 1, 2], gap: 3, rounds: 20 }); return { form: r.form, moved: r.moved, worst: r.worst, skipped: r.skipped, rounds: r.rounds }; });
  C('pullTo', name, { R: 70, opts: { maxDist: 5 } }, () => { const r = F.pullTo(f, proj(70), { maxDist: 5 }); return { form: r.form, moved: r.moved, worst: r.worst, skipped: r.skipped, rounds: r.rounds }; });
  C('limitRows', name, {}, () => { const rows = F.limitRows(f); return { n: rows.length, nulls: rows.filter((r) => !r).length, lens: rows.map((r) => (r ? r.length : -1)).slice(0, 60), sum: rows.reduce((s, r) => s + (r ? r.reduce((a, e) => a + e[1] * (e[0] + 1), 0) : 0), 0), first: rows[0] }; });
  C('interpolate', name, {}, () => { const r = F.interpolate(f); return { form: r.form, moved: r.moved, error: r.error, exact: r.exact, rounds: r.rounds }; });
  C('interpolate', name, { opts: { verts: [0, 3] } }, () => { const r = F.interpolate(f, { verts: [0, 3] }); return { form: r.form, moved: r.moved, error: r.error, exact: r.exact, rounds: r.rounds }; });
}
for (const [name, f] of Object.entries({ boxCW, tri, ngon })) {
  C('interpolate', name, {}, () => { const r = F.interpolate(f); return { form: r.form, moved: r.moved, error: r.error, exact: r.exact, rounds: r.rounds }; });
  C('limitRows', name, {}, () => { const rows = F.limitRows(f); return { n: rows.length, nulls: rows.filter((r) => !r).length, lens: rows.map((r) => (r ? r.length : -1)).slice(0, 60), sum: rows.reduce((s, r) => s + (r ? r.reduce((a, e) => a + e[1] * (e[0] + 1), 0) : 0), 0), first: rows[0] }; });
}

// ---------------------------------------------------------------- outlines
const sq = [[0, 0, 0], [40, 0, 0], [40, 30, 0], [0, 30, 0]];
const circle = Array.from({ length: 24 }, (_, i) => [Math.cos((2 * Math.PI * i) / 24) * 25, Math.sin((2 * Math.PI * i) / 24) * 25, 3]);
const L = [[0, 0, 0], [30, 0, 0], [30, 10, 0], [10, 10, 0], [10, 30, 0], [0, 30, 0]];
const star = Array.from({ length: 10 }, (_, i) => { const r = i % 2 ? 10 : 25; const a = (Math.PI * i) / 5; return [r * Math.cos(a), 0, r * Math.sin(a)]; });
const bowtie = [[0, 0, 0], [10, 10, 0], [10, 0, 0], [0, 10, 0]];
const sizes = { sq, circle, L, star, bowtie };
for (const [n, p] of Object.entries(sizes)) {
  C('outlineCorners', null, { name: n, pts: p, deg: 10 }, () => F.outlineCorners(p));
  C('outlineCorners', null, { name: n, pts: p, deg: 40 }, () => F.outlineCorners(p, 40));
  for (const o of [{ height: 10 }, { height: -10, layers: 3, sharp: true }, { height: 5, closed: false, around: 16 }, { height: 8, around: 30, sharp: true, layers: 2 }, { height: 0 }, { height: 1e6 }, { height: 10, corners: [0] }, { height: 10, normal: [0, 0, 1], around: 6 }, { height: 10, around: 4 }, { height: 10, layers: 100 }]) {
    C('fromOutline', null, { name: n, pts: p, opts: o }, () => F.fromOutline(p, o));
  }
}
C('fromOutline', null, { name: 'few', pts: [[0, 0, 0], [1, 0, 0]], opts: { height: 1 } }, () => F.fromOutline([[0, 0, 0], [1, 0, 0]], { height: 1 }));
C('fromOutline', null, { name: 'dups', pts: [[0, 0, 0], [0, 0, 0], [5, 0, 0], [5, 0, 0]], opts: { height: 1 } }, () => F.fromOutline([[0, 0, 0], [0, 0, 0], [5, 0, 0], [5, 0, 0]], { height: 1 }));
C('fromOutline', null, { name: 'nonflat', pts: [[0, 0, 0], [10, 0, 0], [10, 10, 5], [0, 10, 0]], opts: { height: 1 } }, () => F.fromOutline([[0, 0, 0], [10, 0, 0], [10, 10, 5], [0, 10, 0]], { height: 1 }));
C('fromOutline', null, { name: 'cw', pts: sq.slice().reverse(), opts: { height: 3 } }, () => F.fromOutline(sq.slice().reverse(), { height: 3 }));
C('chainLoops', null, { lines: [[[0, 0, 0], [1, 0, 0]], [[1, 0, 0], [1, 1, 0]], [[0, 0, 0], [0, 1, 0]], [[0, 1, 0], [1, 1, 0]]] }, () => F.chainLoops([[[0, 0, 0], [1, 0, 0]], [[1, 0, 0], [1, 1, 0]], [[0, 0, 0], [0, 1, 0]], [[0, 1, 0], [1, 1, 0]]]));
C('chainLoops', null, { lines: [[[0, 0, 0], [1, 0, 0]], [[1, 0, 0], [1, 1, 0]]] }, () => F.chainLoops([[[0, 0, 0], [1, 0, 0]], [[1, 0, 0], [1, 1, 0]]]));
C('chainLoops', null, { lines: [] }, () => F.chainLoops([]));
C('bestNormal', null, { pts: [[1, 0, 0.1], [-1, 0, -0.1], [0, 1, 0], [0, -1, 0]] }, () => F.bestNormal([[1, 0, 0.1], [-1, 0, -0.1], [0, 1, 0], [0, -1, 0]]));
C('bestNormal', null, { pts: [[1, 2, 3], [2, 4, 7], [-3, 1, 0], [5, 5, 5], [0, 0, 1]] }, () => F.bestNormal([[1, 2, 3], [2, 4, 7], [-3, 1, 0], [5, 5, 5], [0, 0, 1]]));
C('bestNormal', null, { pts: [] }, () => F.bestNormal([]));

// ---------------------------------------------------------------- part-level checks
const partWith = (cage) => ({ features: [{ type: 'form', cage }], studies: {} });
for (const part of [partWith(symRef), partWith(symX), partWith(boxCW), partWith(box2), { features: [], studies: { form: { cage: symRef } } }, { features: [], studies: { form: { cage: boxCW } } }, { features: [{ type: 'extrude' }] }, { features: [] }]) {
  cases.push({ op: 'partUses', base: null, args: { part }, out: { ok: { plane: F.usesPlaneSym(part), weights: F.usesFormWeights(part) } } });
}
C('toJSON', 'box1', {}, () => F.toJSON(box1));

// the answers (not the inputs) are written to 13 significant digits (the Rust test compares at 1e-9) to keep the file small; the bases are exact
const short = (k, v) => (typeof v === 'number' && Number.isFinite(v) && !Number.isInteger(v) ? Number(v.toPrecision(13)) : v);
process.stdout.write(`{"bases":${JSON.stringify(bases)},"cases":${JSON.stringify(cases.map((c) => ({ ...c, out: JSON.parse(JSON.stringify(c.out, short)) })))}}`);

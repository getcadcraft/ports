// Node oracle for rim-round.js (0.17.0): rimKind, rimShape (full and partial rims), rimSection, rimArc and sweptSection (with a fan
// triangulation of the end faces, the same in the Rust test).
//   node tests/rim_round_oracle.mjs <partcraft-0.17.0>/app > tests/data/rim_round_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const RR = await import(pathToFileURL(path.join(appDir, 'rim-round.js')).href);
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : ArrayBuffer.isView(v) ? Array.from(v) : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, name, input, fn) => cases.push({ op, name, input: J(input), out: run(() => fn(J(input))) });
const fan = (loops) => { const n = loops[0].length, t = []; for (let i = 1; i + 1 < n; i++) t.push([0, i, i + 1]); return t; };
// a body of revolution about z, built from rings: each band is [r1, z1, r2, z2, face, reversed]
function body(bands, N = 24) {
  const P = [], I = [], TF = [], key = new Map();
  const vert = (r, z, i) => { const k = `${r},${z},${i % N}`; if (!key.has(k)) { key.set(k, P.length / 3); const a = 2 * Math.PI * (i % N) / N; P.push(r * Math.cos(a), r * Math.sin(a), z); } return key.get(k); };
  for (const [r1, z1, r2, z2, f, rev] of bands) for (let i = 0; i < N; i++) {
    const a = vert(r1, z1, i), b = vert(r2, z2, i), c = vert(r2, z2, i + 1), d = vert(r1, z1, i + 1);
    const t = rev ? [[a, c, b], [a, d, c]] : [[a, b, c], [a, c, d]];
    for (const q of t) { I.push(...q); TF.push(f); }
  }
  return { mesh: { positions: P, indices: I }, triFace: TF };
}
const plane = (name, z, up) => ({ type: 'plane', name, n: [0, 0, up ? 1 : -1], o: [0, 0, z] });
const cyl = (name, r) => ({ type: 'cylinder', name, axis: { o: [0, 0, 0], d: [0, 0, 1] }, r });
const circ = (r, z) => ({ type: 'circle', circ: { c: [0, 0, z], r }, a: [r, 0, z], b: [r, 0, z], at: [-r, 0, z], len: 2 * Math.PI * r });
const R = 5;
const shapes = {
  'through hole mouth': { B: { ...body([[R, 0, 20, 0, 2, true], [R, 10, R, 0, 1, false], [20, 10, R, 10, 0, true]]), faces: [plane('f1.top', 10, true), cyl('f1.hole', R), plane('f1.bottom', 0, false)] }, e: circ(R, 10), fa: 0, fb: 1 },
  'through hole bottom': { B: { ...body([[R, 0, 20, 0, 2, true], [R, 10, R, 0, 1, false], [20, 10, R, 10, 0, true]]), faces: [plane('f1.top', 10, true), cyl('f1.hole', R), plane('f1.bottom', 0, false)] }, e: circ(R, 0), fa: 2, fb: 1 },
  'boss top': { B: { ...body([[0, 18, R, 18, 3, true], [R, 18, R, 10, 1, true], [R, 10, 20, 10, 0, true], [20, 10, 20, 0, 4, true], [20, 0, 0, 0, 2, true]]), faces: [plane('f1.top', 10, true), cyl('f1.boss', R), plane('f1.bottom', 0, false), plane('f1.boss_top', 18, true), cyl('f1.rim', 20)] }, e: circ(R, 18), fa: 3, fb: 1 },
  'boss foot': { B: { ...body([[0, 18, R, 18, 3, true], [R, 18, R, 10, 1, true], [R, 10, 20, 10, 0, true], [20, 10, 20, 0, 4, true], [20, 0, 0, 0, 2, true]]), faces: [plane('f1.top', 10, true), cyl('f1.boss', R), plane('f1.bottom', 0, false), plane('f1.boss_top', 18, true), cyl('f1.rim', 20)] }, e: circ(R, 10), fa: 0, fb: 1 },
  'blind hole bottom': { B: { ...body([[0, 4, R, 4, 3, false], [R, 4, R, 10, 1, false], [R, 10, 20, 10, 0, true], [20, 10, 20, 0, 4, true], [20, 0, 0, 0, 2, true]]), faces: [plane('f1.top', 10, true), cyl('f1.hole', R), plane('f1.bottom', 0, false), plane('f1.floor', 4, true), cyl('f1.rim', 20)] }, e: circ(R, 4), fa: 3, fb: 1 },
  'blind hole mouth': { B: { ...body([[0, 4, R, 4, 3, false], [R, 4, R, 10, 1, false], [R, 10, 20, 10, 0, true], [20, 10, 20, 0, 4, true], [20, 0, 0, 0, 2, true]]), faces: [plane('f1.top', 10, true), cyl('f1.hole', R), plane('f1.bottom', 0, false), plane('f1.floor', 4, true), cyl('f1.rim', 20)] }, e: circ(R, 10), fa: 0, fb: 1 },
  'hole near the edge': { B: { ...body([[R, 0, 7, 0, 2, true], [R, 10, R, 0, 1, false], [7, 10, R, 10, 0, true], [7, 10, 7, 0, 4, true]]), faces: [plane('f1.top', 10, true), cyl('f1.hole', R), plane('f1.bottom', 0, false), plane('f1.x', 0, false), cyl('f1.rim', 7)] }, e: circ(R, 10), fa: 0, fb: 1 },
};
for (const [nm, s] of Object.entries(shapes)) {
  const { B, e } = s, fa = B.faces[s.fa], fb = B.faces[s.fb];
  K('kind', nm, { e, fa, fb }, (x) => [RR.rimKind(x.e, x.fa, x.fb), RR.rimKind(x.e, x.fb, x.fa)]);
  for (const seg of [8, 24, 64]) {
    K('shape', nm + ' seg ' + seg, { B, e, fa, fb, seg }, (x) => { const rim = RR.rimKind(x.e, x.fa, x.fb); const sh = RR.rimShape(x.B, x.e, rim, x.seg); return { sh, section: sh ? RR.rimSection(sh, 2, 3, RR.rimArc(sh, 2, x.seg), x.seg) : null, arc: sh ? RR.rimArc(sh, 1.5, x.seg) : null, plain: sh ? RR.rimSection(sh, 1, 1, [], x.seg) : null }; });
  }
}
// not rims
const th = shapes['through hole mouth'];
K('kind', 'not round', {}, () => [RR.rimKind({ type: 'line' }, null, null), RR.rimKind({ type: 'circle', circ: { c: [0, 0, 10], r: 5 } }, { type: 'plane', n: [0, 0, 1], o: [0, 0, 10] }, null), RR.rimKind({ type: 'curve' }, { type: 'plane' }, { type: 'cylinder' }), RR.rimKind({ type: 'circle' }, th.B.faces[0], th.B.faces[1])]);
K('kind', 'faces off', { e: th.e, f: th.B.faces }, (x) => {
  const f = x.f, e = x.e;
  return [RR.rimKind({ ...e, circ: { c: [1, 0, 10], r: 5 } }, f[0], f[1]), RR.rimKind({ ...e, circ: { c: [0, 0, 11], r: 5 } }, f[0], f[1]), RR.rimKind({ ...e, circ: { c: [0, 0, 10], r: 6 } }, f[0], f[1]),
    RR.rimKind(e, { ...f[0], n: [0, 0.1, 1] }, f[1]), RR.rimKind({ ...e, b: [0, 5, 10] }, f[0], f[1]), RR.rimKind({ ...e, len: 10 }, f[0], f[1]), RR.rimKind({ ...e, type: 'curve' }, f[0], f[1])];
});
// the shape is not read: faces the mesh does not carry
K('shape', 'unreadable', { B: th.B, e: th.e, f: th.B.faces }, (x) => { const rim = RR.rimKind(x.e, x.f[0], x.f[1]); return [RR.rimShape({ ...x.B, faces: x.B.faces.map((f) => ({ ...f, name: 'zz' })) }, x.e, rim, 24), RR.rimShape({ ...x.B, triFace: x.B.triFace.map(() => -1) }, x.e, rim, 24), RR.rimShape({ ...x.B, faces: x.B.faces.map((f, i) => (i === 1 ? { ...f, name: 'other' } : f)) }, x.e, rim, 24)]; });
// arcs (partial rims): a quarter, a half, a three-quarter of the circle, either way round
for (const [nm, a0, a1] of [['quarter', 0.3, 0.3 + Math.PI / 2], ['half', 1.0, 1.0 + Math.PI], ['three quarters', 2.0, 2.0 + 1.5 * Math.PI], ['reversed', 2.0 + Math.PI / 2, 2.0]]) {
  const sh = shapes['through hole mouth'], r = R, z = 10, pa = [r * Math.cos(a0), r * Math.sin(a0), z], pb = [r * Math.cos(a1), r * Math.sin(a1), z], am = (a0 + a1) / 2, pm = [r * Math.cos(am), r * Math.sin(am), z];
  const e = { type: 'circle', circ: { c: [0, 0, z], r }, a: pa, b: pb, at: pm, len: r * Math.abs(a1 - a0) };
  for (const key of ['through hole mouth', 'boss foot']) {
    const s = shapes[key];
    K('arc', nm + ' ' + key, { B: s.B, e, fa: s.B.faces[s.fa], fb: s.B.faces[s.fb], seg: 24 }, (x) => {
      const rim = RR.rimKind(x.e, x.fa, x.fb), sh2 = RR.rimShape(x.B, x.e, rim, x.seg, true);
      if (!sh2) return { rim, sh: null };
      const profile = RR.rimSection(sh2, 2, 3, RR.rimArc(sh2, 2, x.seg), x.seg), g = RR.sweptSection(sh2, profile, fan);
      return { rim, sh: sh2, profile, verts: Array.from(g.vertProperties), tris: Array.from(g.triVerts) };
    });
  }
}
console.log(JSON.stringify({ cases }));

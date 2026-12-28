// Node oracle for asm-tangent.js (0.17.0): runs the module on chosen inputs (good and hostile) and saves the answers.
//   node tests/asm_tangent_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/asm_tangent_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const T = await import(url('asm-tangent.js'));
const V = await import(url('vec.js'));

const cases = [];
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : v }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args, out: run(fn) });
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));

const cyl = (name, o, d, r, at) => ({ type: 'cylinder', name, axis: { o, d }, r, ...(at ? { at } : {}) });
const sph = (name, c, r) => ({ type: 'sphere', name, surf: { type: 'sphere', c, r } });
const mesh = { positions: [3, 0, 0, 0, 3, 0, -3, 0, 0, 0, -3, 0, 3, 0, 5, 0, 3, 5], indices: [0, 1, 4, 1, 2, 4, 2, 3, 5, 0, 0, 0], triFace: [0, 0, 1, 1] };
const buildA = { faces: [cyl('f1.side', [0, 0, 0], [0, 0, 1], 3, [0, 0, 5]), sph('f2.ball', [10, 0, 0], 4), cyl('f3.neg', [1, 2, 3], [0, 0, -2], 2), cyl('f4.skew', [0, 0, 0], [-1e-9, 0, -1], 1), { type: 'plane', name: 'f5.flat', n: [0, 0, 1] },
  cyl('f1.side', [20, 0, 0], [0, 0, 1], 3), { type: 'cylinder', name: 'f6.bad', axis: { o: [0, 0, 0], d: [0, 0, 1] }, r: 0 }, { type: 'sphere', name: 'f7.bad', surf: { type: 'cube' } }], mesh };
const buildB = { faces: [cyl('g1.side', [1, 2, 3], [1, 1, 0], 12), sph('g2.ball', [-5, 4, 2], 20), cyl('g3.small', [0, 0, 0], [0, 1, 0], 2)] };
const planes = [V.basisMatrix([1, 0, 0], [0, 1, 0], [0, 0, 1], [0, 0, 0]), V.basisMatrix([0, 0, -1], [0, 1, 0], [1, 0, 0], [5, 6, 7])];

const BS = { A: buildA, B: buildB, E: {}, N: null, G: { faces: [] }, M: { faces: buildA.faces, mesh: { positions: mesh.positions, indices: mesh.indices } }, F: { faces: buildA.faces } };
const refs = [
  { kind: 'round', name: 'f1.side', at: [3, 0, 5] }, { kind: 'round', name: 'f1.side', at: [23, 0, 5] }, { kind: 'round', name: 'f1.side' }, { kind: 'round', name: 'f2.ball', at: [14, 0, 0] },
  { kind: 'round', name: 'f3.neg', at: [3, 2, 3] }, { kind: 'round', name: 'f4.skew' }, { kind: 'round', name: 'f5.flat' }, { kind: 'round', name: 'f6.bad' }, { kind: 'round', name: 'f7.bad' }, { kind: 'round', name: 'nope' },
  { kind: 'face', name: 'f1.side' }, null, { kind: 'round', name: 'f1.side', at: [NaN, 0, 0] }, { kind: 'round', name: 'f1.side', at: 'x' },
];
for (const ref of refs) for (const b of ['A', 'E', 'G', 'N']) C('roundFace', { build: b, ref }, () => jsonable(T.roundFace(BS[b], ref)));
for (const k of [0, 1, 2, 3, 4, 5, 6, 7, 8, -1, 99]) C('roundRef', { build: 'A', face: k, point: [1.123456789123, 2, 3.0000000004] }, () => T.roundRef(buildA, k, [1.123456789123, 2, 3.0000000004]));
C('roundRef', { build: 'N', face: 0, point: [0, 0, 0] }, () => T.roundRef(null, 0, [0, 0, 0]));

const J = (o) => ({ type: 'tangent', a: { plane: o.ra }, b: { plane: o.rb }, ...o.more });
const joints = [];
const add = (ra, rb, plane, more = {}, ba = 'A', bb = 'B') => joints.push({ j: J({ ra, rb, more }), ba, bb, pl: plane === null ? null : planes.indexOf(plane) });
const geo = (x) => T.geometry(x.j, BS[x.ba], BS[x.bb], x.pl === null ? null : planes[x.pl]);
const R = (name, at) => ({ kind: 'round', name, ...(at ? { at } : {}) });
add(R('f1.side', [3, 0, 5]), null, planes[0], { pair: 'cp' });
add(R('f1.side', [3, 0, 5]), null, planes[1]);
add(R('f2.ball', [14, 0, 0]), null, planes[0], { pair: 'sp' });
add(R('f2.ball'), null, planes[1], { pair: 'cp' });
add(R('f1.side', [3, 0, 5]), R('g1.side', [1, 2, 3]), null, { pair: 'cc' });
add(R('f1.side', [3, 0, 5]), R('g1.side'), null, { pair: 'cc', inside: true, flip: true });
add(R('f1.side', [3, 0, 5]), R('g3.small'), null, { inside: true });
add(R('f1.side', [3, 0, 5]), R('g3.small'), null, { inside: true, pair: 'cc' });
add(R('f2.ball', [14, 0, 0]), R('g1.side'), null, { pair: 'sc' });
add(R('f2.ball'), R('g1.side'), null, { pair: 'sc', inside: true });
add(R('f2.ball'), R('g2.ball'), null, { pair: 'ss' });
add(R('f2.ball'), R('g2.ball'), null, { pair: 'ss', inside: true });
add(R('f1.side', [3, 0, 5]), R('g2.ball'), null, {});
add(R('f1.side', [3, 0, 5]), R('g2.ball'), null, { pair: 'cc' });
add(R('nope'), R('g1.side'), null);
add(R('f1.side'), R('nope'), null);
add(R('f1.side'), R('g1.side'), null, {}, 'N', 'B');
add(R('f3.neg'), R('g1.side'), null, { pair: 'cc' });
add(R('f4.skew'), R('g1.side'), null, { pair: 'cc' });
add(R('f4.skew'), null, planes[1], { pair: 'cp' });
for (const x of joints) {
  C('geometry', x, () => jsonable(geo(x)));
  const vals = [{}, { dx: 1.5, dy: -2, roll: 30, swing: 45, around: 60, along: 3, rise: 20, angle: 15, tiltX: 10, tiltY: -25 }, { dx: -4, dy: 9, roll: -170, swing: 200, around: -90, along: -7, rise: -80, angle: 190, tiltX: 80, tiltY: 5 }];
  for (const values of vals) {
    C('pose', { ...x, values }, () => { const g = geo(x); return T.pose(g, x.j, (k) => values[k] || 0); });
    C('away', { ...x, values }, () => { const g = geo(x); return T.awayOf(g, (k) => values[k] || 0); });
  }
  const rels = [V.identity ? V.identity() : planes[0], V.matMul(V.translation([4, -3, 8]), V.rotationAbout([0, 0, 0], [1, 2, 3], 33)), V.matMul(V.translation([-9, 2, 0.5]), V.rotationAbout([0, 0, 0], [0, 1, 0], 90)), V.matMul(V.translation([0, 0, 0]), V.rotationAbout([0, 0, 0], [1, 0, 0], 180)), V.rotationAbout([0, 0, 0], [0, 1, 0], -90.0000000001), V.matMul(V.translation([3, 4, 5]), V.rotationAbout([0, 0, 0], [3, 1, 2], 140))];
  for (const rel of rels) C('nearest', { ...x, rel }, () => { const g = geo(x); return jsonable(T.nearest(g, rel)); });
}
for (const ref of [R('f1.side', [3, 0, 5]), R('f2.ball'), R('f3.neg')]) for (const by of [0, 0.1, 1, 2.9, 5, -1]) {
  C('shrink', { build: 'A', ref, by }, () => T.shrink(T.roundFace(buildA, ref), by));
}
for (const ref of [R('f1.side', [3, 0, 5]), R('f2.ball'), R('f3.neg')]) for (const b of ['A', 'F', 'M']) {
  C('sagitta', { build: b, ref }, () => T.sagitta(BS[b], T.roundFace(BS[b], ref)));
}
C('const', {}, () => ({ PAIRS: T.PAIRS, DOF: T.TANGENT_DOF, SETUP: T.TANGENT_SETUP, KEYS: T.TANGENT_KEYS, ALL: T.TANGENT_ALL, INSIDE: [...T.INSIDE_PAIRS] }));
process.stdout.write(JSON.stringify({ fixtures: { A: buildA, B: buildB, F: BS.F, M: BS.M, planes }, cases }));

// Node oracle for kernel.js (0.17.0) linked bodies (linkedBodies), linked reference bodies (linkedRefs + appendRefs), placeLinks,
// namesNow / edgesNow, faceBodies and the up-to-a-curved-face extrude (curvedTarget, upToCurved): parts with linked steps are
// rebuilt with kernel.js `regenerate` on the real manifold-3d wasm and each result is summarised.
//   node tests/oracle_js/kernel_links_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/kernel_links_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const wasm = await (await import(pathToFileURL(path.resolve(process.argv[3] || 'manifold.js')).href)).default();
wasm.setup();
const K = await import(url('kernel.js'));
const MI = await import(url('meshimport.js'));

const round6 = (x) => (typeof x === 'number' ? (Number.isFinite(x) ? x : String(x)) : x);
const J = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v === undefined ? null : v)));

const quads = [[0, 4, 7, 3], [1, 2, 6, 5], [0, 1, 5, 4], [3, 7, 6, 2], [0, 3, 2, 1], [4, 5, 6, 7]];
const normals = [[-1, 0, 0], [1, 0, 0], [0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1]];
// a box as { P, I, surf: per-triangle face number, surfs }
function box(x0, y0, z0, x1, y1, z1, first = 0, s0 = 0) {
  const P = [x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1];
  const I = [], T = [], surfs = [];
  const o = [[x0, y0, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x0, y0, z0], [x0, y0, z1]];
  quads.forEach(([a, b, c, d], f) => { I.push(first + a, first + b, first + c, first + a, first + c, first + d); T.push(s0 + f, s0 + f); surfs.push({ type: 'plane', n: normals[f], o: o[f] }); });
  return { P, I, T, surfs };
}
function cyl(cx, cz, r, y0, y1, n, first, s0) {
  const P = [], I = [], T = [];
  for (let i = 0; i < n; i++) { const a = 2 * Math.PI * i / n; P.push(cx + r * Math.cos(a), y0, cz + r * Math.sin(a)); }
  for (let i = 0; i < n; i++) { const a = 2 * Math.PI * i / n; P.push(cx + r * Math.cos(a), y1, cz + r * Math.sin(a)); }
  P.push(cx, y0, cz, cx, y1, cz);
  const lo = 2 * n, hi = 2 * n + 1;
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n;
    I.push(first + i, first + n + j, first + j, first + i, first + n + i, first + n + j); T.push(s0 + 2, s0 + 2);   // side
    I.push(first + lo, first + i, first + j); T.push(s0);   // bottom
    I.push(first + hi, first + n + j, first + n + i); T.push(s0 + 1);   // top
  }
  return { P, I, T, surfs: [{ type: 'plane', n: [0, -1, 0], o: [0, y0, 0] }, { type: 'plane', n: [0, 1, 0], o: [0, y1, 0] }, { type: 'cylinder', o: [cx, y0, cz], d: [0, 1, 0], r }] };
}
const volume = (b) => { let v = 0; for (let t = 0; t < b.I.length; t += 3) { const [a, c, d] = [0, 1, 2].map((k) => b.I[t + k] * 3); const A = b.P.slice(a, a + 3), B = b.P.slice(c, c + 3), C = b.P.slice(d, d + 3); v += (A[0] * (B[1] * C[2] - B[2] * C[1]) - A[1] * (B[0] * C[2] - B[2] * C[0]) + A[2] * (B[0] * C[1] - B[1] * C[0])) / 6; } return v; };
const flip = (b) => { for (let t = 0; t < b.I.length; t += 3) { const x = b.I[t + 1]; b.I[t + 1] = b.I[t + 2]; b.I[t + 2] = x; } };
// several solids as one kept mesh: { mesh, solids }
function keep(list) {
  const P = [], I = [], T = [], surfs = [];
  for (const b of list) {
    if (volume(b) < 0) flip(b);
    const v0 = P.length / 3;
    P.push(...b.P); I.push(...b.I.map((i) => i + v0)); T.push(...b.T.map((j) => j + surfs.length)); surfs.push(...b.surfs);
  }
  const mesh = MI.encodeMesh({ positions: P, indices: I, round: { surfs, triSurf: T } });
  return { mesh, surfs, solids: list.map((b, k) => ({ name: 'Body' + k, tris: b.I.length / 3 })) };
}
const link = (id, list, extra = {}) => {
  const k = keep(list);
  return { id, type: 'import', name: 'Link ' + id, mesh: k.mesh, units: 'mm', up: 'y', op: 'add', fixed: true, solids: k.solids,
    partLink: { file: 'other.pcraft', hash: 'h', at: 1, size: 1, picks: [], skip: [], ...(extra.place ? { place: extra.place } : {}) },
    lk: { ids: list.map((_, i) => i), keys: k.surfs.map((_, i) => 2 * i + 1), nb: list.length, nf: k.surfs.length } };
};
const poly = (P) => { const e = []; P.forEach(([x, y], i) => e.push({ id: 'ap' + i, type: 'point', x, y })); P.forEach((_, i) => e.push({ id: 'al' + i, type: 'line', p1: 'ap' + i, p2: 'ap' + ((i + 1) % P.length) })); return { seq: 99, entities: e, constraints: [] }; };
const RECT = (w, h, x = 0, y = 0) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const own = (id, plane, shape, depth, extra = {}) => [
  { id: id + 's', type: 'sketch', name: id + 's', plane, sketch: poly(shape) },
  { id, type: 'extrude', name: id, sketch: id + 's', op: 'add', end: 'blind', depth, two: false, reverse: false, ...extra }];
const partOf = (features, extra = {}) => ({ format: 'partcraft', version: 2, name: 'L', units: 'mm', resolution: 32, seq: 100, rollback: null, ...extra, features });
const FRONT = { kind: 'base', name: 'front' };

const lrefFace = (n, s, P, I) => ({ n, label: 'F' + n, s, mesh: MI.encodeMesh({ positions: P, indices: I }) });
const lref = {
  faces: [lrefFace(3, { type: 'plane', n: [0, 0, 1], o: [0, 0, 30] }, [0, 0, 30, 6, 0, 30, 6, 6, 30, 0, 6, 30], [0, 1, 2, 0, 2, 3]),
    lrefFace(4, { type: 'cylinder', o: [0, 0, 0], d: [0, 1, 0], r: 3 }, [3, 0, 40, 0, 0, 43, -3, 0, 40, 3, 5, 40, 0, 5, 43, -3, 5, 40], [0, 1, 4, 0, 4, 3, 1, 2, 5, 1, 5, 4])],
  curves: [{ n: 0, type: 'line', a: [0, 0, 30], b: [6, 0, 30], at: [3, 0, 30], pts: [[0, 0, 30], [6, 0, 30]], of: 3, tag: 'a_0' },
    { n: 1, type: 'curve', a: [0, 0, 50], b: [5, 3, 50], at: [2, 1, 50], pts: [[0, 0, 50], [2, 1, 50], [5, 3, 50]] },
    { n: 2, type: 'line', a: [1, 1, 60], b: [4, 1, 60], at: [2.5, 1, 60], pts: [[1, 1, 60], [4, 1, 60]], of: 9, tag: 'z' }], nn: 5, lost: ['Gone face'] };
const linkRef = (id, extra = {}) => ({ id, type: 'import', name: 'Refs ' + id, fixed: true, units: 'mm', up: 'y', op: 'add', lref, partLink: { file: 'o.pcraft', hash: 'h', at: 1, size: 1, picks: [], skip: [], ...(extra.place ? { place: extra.place } : {}) } });

const sumArr = (a) => (a ? { n: a.length, sum: Array.from(a).reduce((s, x) => s + x, 0), first: a.length ? a[0] : null, last: a.length ? a[a.length - 1] : null } : null);
function summary(r) {
  const out = { results: {}, candidates: {} };
  for (const [k, v] of r.results) out.results[k] = J({ status: v.status, message: v.message, warning: v.warning, solids: v.solids, info: v.info });
  for (const [k, v] of r.candidates) out.candidates[k] = J(v.map((c) => ({ face: c.ref.face, entity: c.ref.entity ?? null, o: c.frame.o, n: c.frame.n })));
  out.stats = J(r.stats);
  out.faces = J((r.faces || []).map((f) => ({ name: f.name, type: f.type, area: f.area, at: f.at, n: f.n ?? null, linkedOpen: !!f.linkedOpen })));
  out.edges = J((r.edges || []).map((e) => ({ key: e.key, len: e.len, type: e.type, at: e.at, linkedOpen: !!e.linkedOpen, faces: e.faces })));
  out.mesh = r.mesh ? J({ positions: sumArr(r.mesh.positions), indices: sumArr(r.mesh.indices), triFace: sumArr(r.mesh.triFace), triFeature: Array.from(r.mesh.triFeature), featIds: r.mesh.featIds, edgeSegs: sumArr(r.mesh.edgeSegs), segEdge: sumArr(r.mesh.segEdge) }) : null;
  out.bodies = J(r.bodies ?? null); out.faceBody = J(r.faceBody ?? null); out.importFaceBody = J(r.importFaceBody ?? null);
  out.placed = J(r.placed ?? null);
  return out;
}
const cases = [];
const run = (name, part, upTo = null) => {
  let r;
  try { r = K.regenerate(JSON.parse(JSON.stringify(part)), wasm, { checkpoints: false }); } catch (e) { cases.push({ name, part, error: String(e.message) }); return; }
  cases.push({ name, part: J(part), out: r ? summary(r) : null });
};
const A = () => box(0, 0, 0, 10, 10, 10), B = () => box(20, 0, 0, 25, 5, 5);
run('one linked box', partOf([link('f1', [A()])]));
run('two solids of one link', partOf([link('f1', [A(), B()])]));
run('linked box and an own block', partOf([link('f1', [A()]), ...own('f2', FRONT, RECT(4, 4, 30, 0), 6)]));
run('own block first, then the link', partOf([...own('f2', FRONT, RECT(4, 4, 30, 0), 6), link('f1', [A(), B()])]));
run('place move', partOf([link('f1', [A()], { place: { move: [100, 0, 5], turn: [0, 90, 0] } })]));
run('place onto a lost point', partOf([link('f1', [A()], { place: { move: [1, 2, 3], turn: [0, 0, 0], onto: { point: { kind: 'ref', feature: 'nope' } } } })]));
run('place onto a lost point with a last place', partOf([link('f1', [A()], { place: { move: [0, 0, 0], turn: [0, 0, 0], onto: { point: { kind: 'ref', feature: 'nope' } }, last: { r: [1, 0, 0, 0, 1, 0, 0, 0, 1], t: [7, 8, 9] } } })]));
run('place onto a fixed plane', partOf([{ id: 'p1', type: 'plane', name: 'P', mode: 'offset', planes: [{ kind: 'fixed', o: [0, 20, 0], n: [0, 1, 0] }], offset: 0 }, link('f1', [A()], { place: { move: [0, 0, 0], turn: [0, 0, 0], onto: { plane: { kind: 'fixed', o: [0, 20, 0], n: [0, 1, 0] } } } })]));
run('linked reference faces and curves', partOf([linkRef('f1')]));
run('reference faces with an own block', partOf([...own('f2', FRONT, RECT(4, 4, 30, 0), 6), linkRef('f1')]));
run('reference faces placed', partOf([linkRef('f1', { place: { move: [10, 0, 0], turn: [0, 0, 0] } })]));
run('link and reference faces', partOf([link('f1', [A(), B()]), linkRef('f3')]));
run('two links', partOf([link('f1', [A()]), link('f2', [B()])]));
const C = () => cyl(20, 0, 5, 0, 10, 16, 0, 0);
run('a linked cylinder', partOf([link('f1', [C()])]));
const UP = (name, at) => ({ kind: 'face', feature: 'f1', face: 'named', name, ...(at ? { at } : {}) });
const upBody = (ref, extra = {}) => [link('f1', [C()]), ...own('f2', { kind: 'fixed', o: [0, 0, -20], n: [0, 0, 1] }, RECT(4, 6, 18, 2), 5, { end: 'upto', upto: ref, ...extra })];
run('extrude up to the curved face', partOf(upBody(UP('f1.surf:5', [20, 5, -5]))));
run('extrude up to a flat face of the link (plane rule)', partOf(upBody(UP('f1.flat:1', [20, 0, 0]))));
run('extrude up to a face that is gone', partOf(upBody(UP('f1.surf:99'))));
run('extrude up to a curved face, wide outline', partOf([link('f1', [C()]), ...own('f2', { kind: 'fixed', o: [0, 0, -20], n: [0, 0, 1] }, RECT(30, 6, 5, 2), 5, { end: 'upto', upto: UP('f1.surf:5', [20, 5, -5]) })]));
run('extrude up to a curved face behind the sketch', partOf([link('f1', [C()]), ...own('f2', { kind: 'fixed', o: [0, 0, 20], n: [0, 0, 1] }, RECT(4, 6, 18, 2), 5, { end: 'upto', upto: UP('f1.surf:5', [20, 5, -5]) })]));
run('extrude up to a curved face of a reference step', partOf([linkRef('f1'), ...own('f2', { kind: 'fixed', o: [0, 0, 20], n: [0, 0, 1] }, RECT(2, 2, 0, 1), 5, { end: 'upto', upto: UP('f1.surf:4', [0, 2, 41]) })]));

// directions taken from a face / two corners (extrudeDirOf, takenDir) and corners found again (pointOf vertex)
const FACEREF = (name, at) => ({ kind: 'face', feature: 'f1', face: 'named', name, ...(at ? { at } : {}) });
run('extrude along the normal of a linked flat face', partOf([link('f1', [A()]), ...own('f2', { kind: 'fixed', o: [30, 0, 0], n: [0, 0, 1] }, RECT(4, 4, 0, 0), 5, { dir: { kind: 'normal', face: FACEREF('f1.flat:3', [10, 5, 5]) } })]));
run('extrude along a leaning flat face normal', partOf([link('f1', [A()]), ...own('f2', { kind: 'fixed', o: [30, 0, 0], n: [0.6, 0, 0.8] }, RECT(4, 4, 0, 0), 5, { dir: { kind: 'normal', face: FACEREF('f1.flat:11', [5, 5, 10]) } })]));
run('extrude along a curved face normal', partOf([link('f1', [C()]), ...own('f2', { kind: 'fixed', o: [0, 0, -20], n: [0, 0, 1] }, RECT(4, 6, 18, 2), 5, { dir: { kind: 'normal', face: FACEREF('f1.surf:5', [20, 5, -5]) } })]));
run('extrude along a gone face normal', partOf([link('f1', [A()]), ...own('f2', { kind: 'fixed', o: [30, 0, 0], n: [0, 0, 1] }, RECT(4, 4, 0, 0), 5, { dir: { kind: 'normal', face: FACEREF('f1.flat:99') } })]));
run('extrude along a face made later', partOf([...own('f2', { kind: 'fixed', o: [30, 0, 0], n: [0, 0, 1] }, RECT(4, 4, 0, 0), 5, { dir: { kind: 'normal', face: FACEREF('f1.flat:3') } }), link('f1', [A()])]));
run('extrude along a normal not yet picked', partOf([...own('f2', { kind: 'fixed', o: [30, 0, 0], n: [0, 0, 1] }, RECT(4, 4, 0, 0), 5, { dir: { kind: 'normal' } })]));
run('extrude along points not yet picked', partOf([...own('f2', { kind: 'fixed', o: [30, 0, 0], n: [0, 0, 1] }, RECT(4, 4, 0, 0), 5, { dir: { kind: 'points', a: { kind: 'world', p: [0, 0, 0] } } })]));

// a Generated step builds the mesh its last run kept; a Structural member lays its section along sketch lines (weldment.js memberTools)
const genStep = (id, list, extra = {}) => { const k = keep(list); return { id, type: 'generated', name: 'Gen ' + id, script: { lang: 'craft', text: '' }, inputs: {}, op: 'add', up: 'z', gen: null, mesh: k.mesh, ran: '', sheet: null, ...extra }; };
run('a generated body', partOf([genStep('f1', [A()])]));
run('a generated body that has not run', partOf([genStep('f1', [A()], { mesh: null })]));
run('a generated body and an own block', partOf([genStep('f1', [A()]), ...own('f2', FRONT, RECT(4, 4, 30, 0), 6)]));
const lines = (id, P) => { const e = []; P.forEach(([x, y], i) => e.push({ id: 'q' + i, type: 'point', x, y })); P.slice(1).forEach((_, i) => e.push({ id: 'l' + (i + 1), type: 'line', p1: 'q' + i, p2: 'q' + (i + 1) })); return { id, type: 'sketch', name: id, plane: FRONT, sketch: { seq: 99, entities: e, constraints: [] } }; };
const memberStep = (id, sk, n, extra = {}) => ({ id, type: 'member', name: 'Member ' + id, segs: Array.from({ length: n }, (_, i) => ({ sketch: sk, line: 'l' + (i + 1) })), section: 'HSS2X2X1/4', rotate: 0, anchor: 'c', corner: 'miter', caps: { t: 6 }, gussets: null, ...extra });
run('a member along one line', partOf([lines('f1', [[0, 0], [100, 0]]), memberStep('f2', 'f1', 1)]));
run('a frame of three members', partOf([lines('f1', [[0, 0], [100, 0], [100, 60], [0, 60]]), memberStep('f2', 'f1', 3)]));
run('a member with a butt corner', partOf([lines('f1', [[0, 0], [100, 0], [100, 60]]), memberStep('f2', 'f1', 2, { corner: 'butt' })]));
run('a member whose line is gone', partOf([lines('f1', [[0, 0], [100, 0]]), memberStep('f2', 'f1', 1, { segs: [{ sketch: 'f1', line: 'l9' }] })]));
run('a member and an own block', partOf([lines('f1', [[0, 0], [100, 0]]), memberStep('f2', 'f1', 1), ...own('f3', FRONT, RECT(4, 4, 30, 30), 6)]));
console.log(JSON.stringify({ cases }));

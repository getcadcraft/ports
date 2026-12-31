// Node oracle for kernel.js (0.17.0) on the real manifold-3d wasm: a Hole's far side (farPlan, the far cut and its faces, out.far).
// Every part is rebuilt with kernel.js `regenerate`; each result is summarised as in kernel_links_oracle.mjs.
//   node tests/oracle_js/kernel_k3_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/kernel_k3_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const wasm = await (await import(pathToFileURL(path.resolve(process.argv[3] || 'manifold.js')).href)).default();
wasm.setup();
const K = await import(url('kernel.js'));
const J = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v === undefined ? null : v)));
const poly = (P) => { const e = []; P.forEach(([x, y], i) => e.push({ id: 'ap' + i, type: 'point', x, y })); P.forEach((_, i) => e.push({ id: 'al' + i, type: 'line', p1: 'ap' + i, p2: 'ap' + ((i + 1) % P.length) })); return { seq: 99, entities: e, constraints: [] }; };
const RECT = (w, h, x = 0, y = 0) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const own = (id, plane, shape, depth, extra = {}) => [
  { id: id + 's', type: 'sketch', name: id + 's', plane, sketch: poly(shape) },
  { id, type: 'extrude', name: id, sketch: id + 's', op: 'add', end: 'blind', depth, two: false, reverse: false, ...extra }];
const partOf = (features, extra = {}) => ({ format: 'partcraft', version: 2, name: 'L', units: 'mm', resolution: 32, seq: 100, rollback: null, ...extra, features });
const FRONT = { kind: 'base', name: 'front' };
const sumArr = (a) => (a ? { n: a.length, sum: Array.from(a).reduce((s, x) => s + x, 0), first: a.length ? a[0] : null, last: a.length ? a[a.length - 1] : null } : null);
function summary(r) {
  const out = { results: {}, candidates: {} };
  for (const [k, v] of r.results) out.results[k] = J({ status: v.status, message: v.message, warning: v.warning, far: v.far ?? null, solids: v.solids, info: v.info });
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

// directions taken from a face / two corners (extrudeDirOf, takenDir) and corners found again (pointOf vertex)

// a Generated step builds the mesh its last run kept; a Structural member lays its section along sketch lines (weldment.js memberTools)

const TOP = { kind: 'fixed', o: [0, 0, 20], n: [0, 0, 1] }, BOTTOM = { kind: 'fixed', o: [0, 0, 0], n: [0, 0, 1] };
const pts = (id, plane, P) => ({ id, type: 'sketch', name: id, plane, sketch: { seq: 99, entities: P.map(([x, y], i) => ({ id: 'hp' + i, type: 'point', x, y })), constraints: [] } });
const block = () => own('f2', FRONT, RECT(40, 40, 0, 0), 20);
const hole = (extra = {}, P = [[10, 10]], plane = TOP) => [pts('h1s', plane, P), { id: 'h1', type: 'hole', name: 'Hole', sketch: 'h1s', kind: 'simple', d: 4, depth: 10, through: true, cboreD: 8, cboreDepth: 3, reverse: false, ...extra }];
const farCases = [
  ['far cbore through', hole({ far: 'cbore', farD: 8, farDepth: 3 })],
  ['far cbore default sizes', hole({ far: 'cbore' })],
  ['far csink through', hole({ far: 'csink', farD: 9, farAngle: 90 })],
  ['far csink 82 degrees', hole({ far: 'csink', farD: 9, farAngle: 82 })],
  ['far csink default sizes', hole({ far: 'csink' })],
  ['far cbore blind past the part', hole({ far: 'cbore', farD: 8, farDepth: 3, through: false, depth: 25 })],
  ['far cbore blind that stays blind', hole({ far: 'cbore', farD: 8, farDepth: 3, through: false, depth: 10 })],
  ['far cbore with a near counterbore', hole({ kind: 'cbore', far: 'cbore', farD: 9, farDepth: 3 })],
  ['far csink with a near countersink', hole({ kind: 'csink', csinkD: 9, csinkAngle: 90, far: 'csink', farD: 9, farAngle: 90 })],
  ['far not wider than the hole', hole({ far: 'cbore', farD: 3, farDepth: 3 })],
  ['far meets the near counterbore', hole({ kind: 'cbore', cboreDepth: 5, far: 'cbore', farD: 9, farDepth: 18 })],
  ['far too deep for the wall', hole({ far: 'cbore', farD: 8, farDepth: 25 })],
  ['far on a tapped hole is ignored', hole({ kind: 'tapped', size: 'M4', d: 3.3, far: 'cbore', farD: 8, farDepth: 3 })],
  ['far none', hole({ far: 'none', farD: 8 })],
  ['far from the other side', hole({ far: 'cbore', farD: 8, farDepth: 3, reverse: true }, [[10, 10]], BOTTOM)],
  ['far on two points', hole({ far: 'csink', farD: 9, farAngle: 90 }, [[10, 10], [30, 30]])],
];
for (const [name, h] of farCases) run(name, partOf([...block(), ...h]));
run('a pocket alone', partOf([...block(), ...own('f3', FRONT, RECT(10, 10, 25, 25), 8, { op: 'cut' })]));
run('far on two points, a pocket under one', partOf([...block(), ...own('f3', FRONT, RECT(10, 10, 25, 25), 8, { op: 'cut' }), ...hole({ far: 'cbore', farD: 8, farDepth: 3 }, [[10, 10], [30, 30]])]));
console.log(JSON.stringify({ cases }));

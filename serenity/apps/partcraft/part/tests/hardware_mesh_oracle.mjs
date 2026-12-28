// The Node oracle for the plain-triangle parts of `hardware-mesh.js` (0.17.0) listed in tests/hardware_mesh_oracle.rs: castWall, pocketWalls,
// sideBySide and facedSideBySide (the last two are reached through a copy of the module with one extra export line, in a temporary folder
// that links the other files of the app; the Manifold library is stood in for by a small recorder), and magnet-shape.js's hexagon helpers.
// Run from the crate directory:
//   node tests/hardware_mesh_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/hardware_mesh_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync, writeFileSync, mkdtempSync, symlinkSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const appDir = path.resolve(process.argv[2] || '.');
const tmp = mkdtempSync(path.join(tmpdir(), 'hm-'));
for (const f of readdirSync(appDir)) if (f !== 'hardware-mesh.js') symlinkSync(path.join(appDir, f), path.join(tmp, f));
writeFileSync(path.join(tmp, 'hardware-mesh.js'), readFileSync(path.join(appDir, 'hardware-mesh.js'), 'utf8') + '\nexport const __hook = { sideBySide, facedSideBySide };\n');
const url = (f) => pathToFileURL(path.join(tmp, f)).href;
const HM = await import(url('hardware-mesh.js'));
const MS = await import(url('magnet-shape.js'));
const H = HM.__hook;

const cases = [];
const clone = (x) => (x === undefined ? undefined : JSON.parse(JSON.stringify(x)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : v }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args: clone(args), out: run(fn) });
const rnd = (x) => (typeof x === 'number' && Number.isFinite(x) ? Number(x.toPrecision(13)) : x === Infinity ? 'Infinity' : x);
const R = (a) => a.map(rnd);

// ---- hexagon helpers
for (const size of [0, 1, 5, 6.35, 12.7, 25]) for (const turn of [0, 15, 30, 45, 90, -20, 361]) {
  C('hexOutline', { size, turn }, () => MS.hexOutline(size, turn).map(R));
  C('cornerRadius', { size, hex: true }, () => rnd(MS.cornerRadius(size, 'hex')));
  C('cornerRadius', { size, hex: false }, () => rnd(MS.cornerRadius(size, 'round')));
  for (const a of [0, 0.5, 1, 2, 3.14159, -1, 6.5, -7]) C('hexReach', { size, turn, a }, () => rnd(MS.hexReach(size, turn, a)));
}
for (const [size, turn] of [[6, 0], [6.35, 20], [12, 45], [10, -30]]) C('hexRays', { size, turn }, () => MS.hexRays(size, turn).map((q) => ({ x: rnd(q.x), y: rnd(q.y), dx: rnd(q.dx), dy: rnd(q.dy) })));

// ---- meshes: P (x, y, z per vertex) and I (triangle corners)
function box(x0, x1, y0, y1, z0, z1, flip = false, off = 0) {
  const P = [x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1];
  const I = [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7].map((i) => i + off);
  if (flip) for (let t = 0; t < I.length; t += 3) [I[t + 1], I[t + 2]] = [I[t + 2], I[t + 1]];
  return { P, I };
}
function tube(rIn, rOut, z0, z1, n) {   // a ring wall: outer, inner, top and bottom faces, outward normals
  const P = [], I = [];
  for (let i = 0; i < n; i++) { const a = 2 * Math.PI * i / n, c = Math.cos(a), s = Math.sin(a); P.push(rOut * c, rOut * s, z0, rOut * c, rOut * s, z1, rIn * c, rIn * s, z0, rIn * c, rIn * s, z1); }
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n, [o0, o1, i0, i1] = [0, 1, 2, 3].map((k) => 4 * i + k), [p0, p1, q0, q1] = [0, 1, 2, 3].map((k) => 4 * j + k);
    I.push(o0, p0, p1, o0, p1, o1);          // outside
    I.push(i0, q1, q0, i0, i1, q1);          // inside (faces the axis)
    I.push(o1, p1, q1, o1, q1, i1);          // top
    I.push(o0, i0, q0, o0, q0, p0);          // bottom
  }
  return { P, I };
}
const merge = (...ms) => { const P = [], I = []; for (const m of ms) { const b = P.length / 3; P.push(...m.P); I.push(...m.I.map((i) => i + b)); } return { P, I }; };
const all = (m) => Array.from({ length: m.I.length / 3 }, (_, t) => t * 3);
const meshes = {
  slab: box(-20, 20, -20, 20, 0, 12), small: box(-6, 6, -6, 6, 0, 12), thin: box(-4, 4, -4, 4, 0, 12), offset: box(-5, 30, -30, 8, 0, 9), deep: box(-20, 20, -20, 20, 0, 40), shallow: box(-20, 20, -20, 20, 0, 3),
  ring: tube(3.5, 14, 0, 12, 40), ring2: tube(5.2, 9, 0, 12, 24), flipped: box(-20, 20, -20, 20, 0, 12, true), two: merge(box(-20, 20, -20, 20, 0, 12), box(-3, 3, -3, 3, 12, 14)), empty: { P: [], I: [] },
  bad: { P: [0, 0, 0, 1, 0, 0, 0, 1, 0], I: [0, 1, 5, 0, 1, 2] },
};
const mesh = (n) => meshes[n];

// ---- castWall
const rays = [[[0, 0, 5], [1, 0, 0]], [[0, 0, 5], [0, 0, 1]], [[0, 0, -3], [0, 0, 1]], [[3, 3, 6], [-1, -1, 0]], [[0, 0, 5], [0.3, 0.4, 0.5]], [[15, 0, 6], [1, 0, 0]], [[25, 0, 6], [-1, 0, 0]], [[0, 0, 5], [0, 0, 0]], [[0, 0, 12], [1, 0, 0]], [[0, 0, 5], [-1, 1e-9, 0]], [[7, 0, 0], [0, 0, 1]]];
for (const name of Object.keys(meshes)) for (const s of [1, -1]) for (const [o, dir] of rays) {
  const m = mesh(name);
  C('castWall', { mesh: name, s, o, dir }, () => rnd(HM.castWall(m.P, m.I, s, all(m), o, dir)));
}
{ const m = mesh('slab'); for (const list of [[], [0], [0, 3, 6], [30], [3, 6, 9, 12, 15, 18, 21, 24, 27, 30, 33]]) C('castWallList', { mesh: 'slab', list, o: [0, 0, 5], dir: [1, 0, 0] }, () => rnd(HM.castWall(m.P, m.I, 1, list, [0, 0, 5], [1, 0, 0]))); }

// ---- pocketWalls
const geo = (o) => ({ shape: 'round', pocket: 6.2, well: 3.8, wellH: 0, top: 1, seat: 4.2, depth: 4.2, turn: 0, ...o });
const gs = [geo({}), geo({ wellH: 2, depth: 6.2 }), geo({ shape: 'hex' }), geo({ shape: 'hex', wellH: 2, depth: 6.2, turn: 20 }), geo({ pocket: 12, seat: 8, depth: 8, top: 0.5 }), geo({ pocket: 30 }), geo({ top: 0, seat: 2, depth: 2 }), geo({ top: 3, seat: 3.5, depth: 3.5 }), geo({ wellH: 0, well: 0 }), geo({ shape: 'hex', turn: 45, pocket: 9 })];
for (const name of Object.keys(meshes)) for (const g of gs) for (const s of [1, -1]) {
  const m = mesh(name);
  C('pocketWalls', { mesh: name, g, s }, () => { const r = HM.pocketWalls(m.P, m.I, g, s); return { beside: rnd(r.beside), under: rnd(r.under) }; });
}

// ---- side by side
const fake = (P, I, np = 3) => ({ getMesh: () => ({ numProp: np, vertProperties: Float32Array.from(P), triVerts: Uint32Array.from(I) }) });
const withProps = (m, np) => { const out = []; for (let i = 0; i < m.P.length; i += 3) { out.push(m.P[i], m.P[i + 1], m.P[i + 2]); for (let k = 3; k < np; k++) out.push(100 + i + k); } return fake(out, m.I, np); };
const M = { Mesh: class { constructor(o) { Object.assign(this, o); } }, Manifold: class { constructor(m) { this.mesh = m; } static reserveIDs(n) { return 41 + n; } } };
const solids = {
  one: [box(0, 1, 0, 1, 0, 1)], two: [box(0, 1, 0, 1, 0, 1), box(1, 2, 0, 1, 0, 1)], three: [box(0, 10, 0, 10, 0, 5), tube(2, 4, 0, 5, 12), box(-3, -1, -3, -1, 0, 1)], none: [], round: [tube(1, 3, 0, 4, 32), tube(0.5, 1, 0, 4, 8)],
  fan: [{ P: [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1], I: [0, 2, 1, 0, 1, 3, 1, 2, 3, 0, 3, 2] }, { P: [0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0.01, 0, 2, 0], I: [0, 1, 2, 0, 2, 3, 0, 1, 4] }],
};
const asStr = (a) => Array.from(a);
for (const [name, list] of Object.entries(solids)) for (const np of [3, 6]) {
  const ms = list.map((m) => withProps(m, np));
  C('sideBySide', { solids: name, np, list: list.map((m) => ({ P: m.P, I: m.I })) }, () => { const r = H.sideBySide(M, ms).mesh; return { numProp: r.numProp, P: asStr(r.vertProperties).map(rnd), I: asStr(r.triVerts) }; });
  const names = list.map((_, k) => 'body' + k);
  C('facedSideBySide', { solids: name, np, list: list.map((m) => ({ P: m.P, I: m.I })), names }, () => { const r = H.facedSideBySide(M, ms, names, (n) => n); return { P: asStr(r.m.mesh.vertProperties).map(rnd), I: asStr(r.m.mesh.triVerts), face: asStr(r.m.mesh.faceID), surfs: r.surfs, oid: r.oid, run: asStr(r.m.mesh.runIndex), runOriginalID: asStr(r.m.mesh.runOriginalID) }; });
}
process.stdout.write(JSON.stringify({ meshes, cases }));

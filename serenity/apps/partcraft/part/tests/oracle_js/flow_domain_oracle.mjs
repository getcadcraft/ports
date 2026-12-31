// Node oracle for flow-domain.js (0.17.0): internal flow (lids from flat faces, lids from the spec's planes, caps), external flow, errors,
// faceNormal, faceHoleArea, lidCells and frontalArea, on a closed box and on a square tube (flat annulus ends, four outer and four inner walls).
// Run with the catalog the Rust `t` reads (lang/en.json laid over lang/0.14.0/en.json).
//   node tests/oracle_js/flow_domain_oracle.mjs <partcraft-0.17.0>/app > tests/data/flow_domain_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const here = path.dirname(new URL(import.meta.url).pathname);
const lang = (p) => JSON.parse(readFileSync(path.join(here, '../../lang', p), 'utf8'));
const I18N = await import(pathToFileURL(path.join(appDir, 'i18n.js')).href);
I18N.init({ locale: 'en', strings: { ...lang('0.14.0/en.json'), ...lang('en.json') } });
const FD = await import(pathToFileURL(path.join(appDir, 'flow-domain.js')).href);
const VX = await import(pathToFileURL(path.join(appDir, 'voxel.js')).href);
const FL = await import(pathToFileURL(path.join(appDir, 'flow.js')).href);
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { return { ok: J(fn()) }; } catch (e) { return { err: String(e && e.message) }; } };
// ---- meshes
const sub = (a, b) => a.map((v, i) => v - b[i]);
const crs = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dt = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
function builder() {
  const positions = [], indices = [], triFace = [];
  const key = new Map();
  const vtx = (p) => { const k = p.join(','); if (!key.has(k)) { key.set(k, positions.length / 3); positions.push(...p); } return key.get(k); };
  // a quad a,b,c,d (in loop order) as two triangles whose normal points along `want`
  const quad = (face, a, b, c, d, want) => {
    const n = crs(sub(b, a), sub(c, a));
    const tris = dt(n, want) >= 0 ? [[a, b, c], [a, c, d]] : [[a, c, b], [a, d, c]];
    for (const t of tris) { indices.push(...t.map(vtx)); triFace.push(face); }
  };
  return { quad, mesh: () => ({ positions, indices, triFace }) };
}
function boxMesh(x0, y0, z0, x1, y1, z1) {
  const B = builder(), c = (i) => [i & 1 ? x1 : x0, i & 2 ? y1 : y0, i & 4 ? z1 : z0];
  const faces = [[[0, 2, 6, 4], [-1, 0, 0]], [[1, 3, 7, 5], [1, 0, 0]], [[0, 1, 5, 4], [0, -1, 0]], [[2, 3, 7, 6], [0, 1, 0]], [[0, 1, 3, 2], [0, 0, -1]], [[4, 5, 7, 6], [0, 0, 1]]];
  faces.forEach(([q, n], f) => B.quad(f, c(q[0]), c(q[1]), c(q[2]), c(q[3]), n));
  return B.mesh();
}
function tubeMesh(R, r, L) {
  const B = builder();
  const loop = (x, s) => [[x, -s, -s], [x, s, -s], [x, s, s], [x, -s, s]];
  const o0 = loop(0, R), o1 = loop(L, R), i0 = loop(0, r), i1 = loop(L, r);
  for (let k = 0; k < 4; k++) {
    const j = (k + 1) % 4;
    B.quad(0, o0[k], o0[j], i0[j], i0[k], [-1, 0, 0]);
    B.quad(1, o1[k], o1[j], i1[j], i1[k], [1, 0, 0]);
    const mid = [0, (o0[k][1] + o0[j][1]) / 2, (o0[k][2] + o0[j][2]) / 2];
    B.quad(2 + k, o0[k], o0[j], o1[j], o1[k], mid);
    B.quad(6 + k, i0[k], i0[j], i1[j], i1[k], mid.map((v) => -v));
  }
  return B.mesh();
}
const meshes = { box: boxMesh(0, 0, 0, 10, 8, 6), tube: tubeMesh(6, 3, 20), thin: tubeMesh(5, 4.2, 12), bar: boxMesh(-3, -1, -2, 9, 1, 2) };
// ---- summaries
function summary(D) {
  const n = D.nx * D.ny * D.nz, hist = {};
  let ksum = 0;
  const first = [];
  for (let e = 0; e < n; e++) { hist[D.kind[e]] = (hist[D.kind[e]] || 0) + 1; ksum += (e + 1) * (D.kind[e] + 3); if (D.kind[e] !== 0 && D.kind[e] !== -1 && first.length < 80) first.push([e, D.kind[e]]); }
  let solid = 0; for (let e = 0; e < n; e++) if (D.solid[e]) solid++;
  const w = { n: 0, sumG: 0, sumQ: 0, sumD: 0, sumN: 0, nullN: 0, first: [] };
  for (let e = 0; e < n; e++) for (let q = 1; q < 19; q++) {
    const l = D.wallGroup(e, q);
    if (!l) continue;
    w.n++; w.sumG += l.g; w.sumQ += l.q; w.sumD += l.d;
    if (l.n) w.sumN += l.n[0] + 2 * l.n[1] + 3 * l.n[2]; else w.nullN++;
    if (w.first.length < 25) w.first.push([e, q, l]);
  }
  return { nx: D.nx, ny: D.ny, nz: D.nz, h: D.h, origin: D.origin, hist, ksum, first, solid, groups: D.groups, openingGroups: D.openingGroups, faceMode: D.faceMode, counts: D.counts, problems: D.problems, wallLinks: D.wallLinks, wall: w };
}
const cases = [];
const K = (op, args, fn) => cases.push({ op, args: J(args), out: run(fn) });
const internal = (mesh, spec) => K('flowDomain', [mesh, spec], () => summary(FD.flowDomain(meshes[mesh], { type: 'internal', ...spec })));
const external = (mesh, spec) => K('flowDomain', [mesh, { type: 'external', ...spec }], () => summary(FD.flowDomain(meshes[mesh], { type: 'external', ...spec })));
const inOut = [{ role: 'inlet', faces: [0] }, { role: 'outlet', faces: [1] }];
internal('tube', { h: 1.5, openings: inOut });
internal('tube', { h: 1.0, openings: inOut });
internal('tube', { h: 1.5, openings: [{ role: 'outlet', faces: [1] }, { role: 'inlet', faces: [0] }] });
internal('tube', { h: 1.5, openings: inOut, interpolated: false });
internal('tube', { h: 1.5, openings: inOut, faces: [{ type: 'plane', n: [-1, 0, 0], o: [0, 0, 0] }, { type: 'plane', n: [1, 0, 0], o: [20, 0, 0], area: 36 }] });
internal('tube', { h: 1.5, openings: inOut, faces: [{ type: 'cyl' }, { type: 'plane', n: [1, 0, 0] }] });
internal('tube', { h: 1.5, openings: [{ role: 'inlet', faces: [6] }] });
internal('tube', { h: 1.5, openings: [{ role: 'inlet', faces: [6, 8] }, { role: 'outlet', faces: [0, 1] }], faces: [null, null, null, null, null, null, { area: 12.5 }] });
internal('tube', { h: 1.5, openings: [{ role: 'inlet', faces: [0] }] });
internal('tube', { h: 1.5, openings: [{ role: 'inlet', faces: [1] }, { role: 'outlet', faces: [1] }] });
internal('tube', { h: 1.5, openings: [{ role: 'inlet', faces: [99] }] });
internal('tube', { h: 1.5, openings: [] });
internal('thin', { h: 0.7, openings: [{ role: 'inlet', faces: [0] }, { role: 'outlet', faces: [1] }] });
internal('thin', { h: 1.3, openings: [{ role: 'inlet', faces: [0] }, { role: 'outlet', faces: [1] }] });
internal('box', { h: 1.0, openings: [{ role: 'inlet', faces: [0] }, { role: 'outlet', faces: [1] }] });
internal('box', { h: 2.0, openings: [{ role: 'inlet', faces: [2] }] });
internal('bar', { h: 1.0, openings: [{ role: 'inlet', faces: [0] }] });
internal('tube', { h: 0, openings: inOut });
internal('tube', { h: -1, openings: inOut });
internal('tube', { h: 0.001, openings: inOut });
external('box', { h: 2.0, box: { up: 6, down: 10, side: 6 }, dir: [1, 0, 0] });
external('box', { h: 2.0, box: { up: 6, down: 10, side: 6 }, dir: [-1, 0, 0] });
external('box', { h: 2.0, box: { up: 4, down: 8, side: 5 }, dir: [0, 0, -1] });
external('box', { h: 1.5, box: { up: 5, down: 7, side: 4 }, dir: [0.3, -0.9, 0.1], interpolated: false });
external('box', { h: 1.5, box: { up: 5, down: 7, side: 4 }, dir: [0, 0, 0] });
external('bar', { h: 1.0, box: { up: 3, down: 5, side: 3 }, dir: [0, 1, 0] });
external('tube', { h: 2.0, box: { up: 5, down: 5, side: 5 }, dir: [1, 1, 0] });
external('thin', { h: 1.0, box: { up: 0.4, down: 0.1, side: 0 }, dir: [1, 0, 0] });
// pieces
for (const [name, m] of Object.entries(meshes)) {
  const nf = Math.max(...m.triFace) + 1;
  for (let f = 0; f <= nf; f++) {
    K('faceNormal', [name, f], () => FD.faceNormal(m, f));
    const n = FD.faceNormal(m, f).n;
    K('faceHoleArea', [name, f, n], () => FD.faceHoleArea(m, f, n));
    K('faceHoleArea', [name, f, n.map((v) => -v)], () => FD.faceHoleArea(m, f, n.map((v) => -v)));
  }
}
K('faceNormal', ['nofaces', 0], () => FD.faceNormal({ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2] }, 0));
K('faceNormal', ['nofaces', 1], () => FD.faceNormal({ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2] }, 1));
K('faceHoleArea', ['nofaces', 0, [0, 0, 1]], () => FD.faceHoleArea({ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2] }, 0, [0, 0, 1]));
for (const [name, h, fs] of [['tube', 1.5, [0, 1, 6, 2]], ['thin', 0.7, [0, 1]], ['tube', 0.8, [0]], ['box', 1, [0]]]) {
  const m = meshes[name], bb = VX.meshBBox(m), g = VX.voxelize(m, { h, bbox: { min: bb.min.map((v) => v - 2 * h), max: bb.max.map((v) => v + 2 * h) }, surface: false });
  for (const f of fs) {
    const fn = FD.faceNormal(m, f);
    const o = [0, 0, 0].map((c) => 0);
    const cen = (() => { const s = [0, 0, 0]; let c = 0; for (let t = 0; t < m.indices.length / 3; t++) if (m.triFace[t] === f) for (let k = 0; k < 3; k++) { const a = 3 * m.indices[3 * t + k]; s[0] += m.positions[a]; s[1] += m.positions[a + 1]; s[2] += m.positions[a + 2]; c++; } return s.map((v) => v / c); })();
    for (const origin of [cen, o, cen.map((v, i) => v + 0.3 * fn.n[i])])
      K('lidCells', [name, h, f, fn.n, origin], () => { const r = FD.lidCells(g, g.solid, m, f, fn.n, origin); return r === null ? null : { n: r.cells.length, sum: r.cells.reduce((a, b) => a + b, 0), first: r.cells.slice(0, 20), holes: r.holes, area: r.area }; });
  }
}
for (const [name, dirs] of [['tube', [[1, 0, 0], [0, 1, 0], [0.3, 0.5, -0.8], [0, 0, 0]]], ['box', [[0, 0, 1], [1, 1, 1], [0, 1, 0]]], ['bar', [[1, 0, 0], [0, 0, 1]]]])
  for (const d of dirs) for (const res of [undefined, 64, 300]) K('frontalArea', [name, d, res ?? null], () => (res === undefined ? FD.frontalArea(meshes[name], d) : FD.frontalArea(meshes[name], d, res)));
process.stdout.write(JSON.stringify({ meshes, cases }) + '\n');

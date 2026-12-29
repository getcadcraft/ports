// Oracle for tetmesh.js (PartCraft 0.17.0), run unchanged under node.
//   node tests/tetmesh_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/tetmesh_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, imp, rnd, finish } = await start(import.meta, process.argv);
const T = await imp('tetmesh.js');
const rr = (a = -1, b = 1) => a + (b - a) * rnd();
const arr = (x) => (x ? Array.from(x) : x);
// ---- meshes: a box (6 planar faces), a rotated box, a cylinder (side + 2 caps), a sphere (one surfaces.js record)
const boxMesh = (a, b, c, rot = null) => {
  const P = [], I = [], TF = [];
  const v = [[0, 0, 0], [a, 0, 0], [a, b, 0], [0, b, 0], [0, 0, c], [a, 0, c], [a, b, c], [0, b, c]];
  const quads = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [2, 3, 7, 6], [1, 2, 6, 5], [3, 0, 4, 7]];
  const rot3 = (p) => { if (!rot) return p; const [x, y, z] = p, cz = Math.cos(rot), sz = Math.sin(rot); return [cz * x - sz * y, sz * x + cz * y, z]; };
  v.forEach((p) => P.push(...rot3(p)));
  quads.forEach((q, f) => { I.push(q[0], q[1], q[2], q[0], q[2], q[3]); TF.push(f, f); });
  const segs = []; const E = [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6], [6, 7], [7, 4], [0, 4], [1, 5], [2, 6], [3, 7]];
  E.forEach(([i, j]) => segs.push(...rot3(v[i]), ...rot3(v[j])));
  return { positions: P, indices: I, triFace: TF, edgeSegs: segs };
};
const boxFaces = (a, b, c) => [
  { type: 'plane', n: [0, 0, -1], o: [0, 0, 0] }, { type: 'plane', n: [0, 0, 1], o: [0, 0, c] }, { type: 'plane', n: [0, -1, 0], o: [0, 0, 0] },
  { type: 'plane', n: [0, 1, 0], o: [0, b, 0] }, { type: 'plane', n: [1, 0, 0], o: [a, 0, 0] }, { type: 'plane', n: [-1, 0, 0], o: [0, 0, 0] }];
const cylMesh = (r, hgt, n) => {
  const P = [], I = [], TF = [];
  for (let i = 0; i < n; i++) { const a = 2 * Math.PI * i / n; P.push(r * Math.cos(a), r * Math.sin(a), 0, r * Math.cos(a), r * Math.sin(a), hgt); }
  P.push(0, 0, 0, 0, 0, hgt);
  const c0 = 2 * n, c1 = 2 * n + 1;
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n;
    I.push(2 * i, 2 * j, 2 * j + 1, 2 * i, 2 * j + 1, 2 * i + 1); TF.push(0, 0);
    I.push(c0, 2 * j, 2 * i); TF.push(1);
    I.push(c1, 2 * i + 1, 2 * j + 1); TF.push(2);
  }
  return { positions: P, indices: I, triFace: TF };
};
const cylFaces = (r, hgt) => [{ type: 'cylinder', axis: { o: [0, 0, 0], d: [0, 0, 1] }, r }, { type: 'plane', n: [0, 0, -1], o: [0, 0, 0] }, { type: 'plane', n: [0, 0, 1], o: [0, 0, hgt] }];
const sphMesh = (r, nu, nv) => {
  const P = [], I = [], TF = [];
  P.push(0, 0, -r);
  for (let j = 1; j < nv; j++) for (let i = 0; i < nu; i++) { const th = Math.PI * j / nv, ph = 2 * Math.PI * i / nu; P.push(r * Math.sin(th) * Math.cos(ph), r * Math.sin(th) * Math.sin(ph), -r * Math.cos(th)); }
  P.push(0, 0, r);
  const top = P.length / 3 - 1, ring = (j, i) => 1 + (j - 1) * nu + (i % nu);
  for (let i = 0; i < nu; i++) { I.push(0, ring(1, i + 1), ring(1, i)); TF.push(0); }
  for (let j = 1; j < nv - 1; j++) for (let i = 0; i < nu; i++) { I.push(ring(j, i), ring(j, i + 1), ring(j + 1, i + 1), ring(j, i), ring(j + 1, i + 1), ring(j + 1, i)); TF.push(0, 0); }
  for (let i = 0; i < nu; i++) { I.push(top, ring(nv - 1, i), ring(nv - 1, i + 1)); TF.push(0); }
  return { positions: P, indices: I, triFace: TF };
};
const sphFaces = (r) => [{ type: 'sphere', surf: { type: 'sphere', c: [0, 0, 0], r, range: [0, 6.283185307179586, -1.5707963267948966, 1.5707963267948966] } }];
const meshes = {
  box: [boxMesh(10, 8, 6), boxFaces(10, 8, 6)], boxThin: [boxMesh(12, 3, 2), boxFaces(12, 3, 2)], boxRot: [boxMesh(9, 7, 5, 0.4), boxFaces(9, 7, 5).map((f) => f)],
  cyl: [cylMesh(4, 7, 20), cylFaces(4, 7)], sph: [sphMesh(4, 16, 9), sphFaces(4)], boxNoFaces: [{ ...boxMesh(8, 8, 8), triFace: undefined, edgeSegs: undefined }, []],
};
for (const [name, [m]] of Object.entries(meshes)) run('mesh', { name }, () => m);
for (const [name, [, f]] of Object.entries(meshes)) run('faces', { name }, () => f);
const ARR = (x, w = 5) => { let s = 0; for (let i = 0; i < x.length; i++) s += x[i] * ((i % w) + 1); return s; };
const summ = (tm) => ({
  nNodes: tm.nodes.length / 3, sumNodes: ARR(tm.nodes), absNodes: tm.nodes.reduce((a, b) => a + Math.abs(b), 0), tets: tm.tets.length / 4, sumTets: ARR(tm.tets, 7), btri: tm.btri.length / 3, sumBtri: ARR(tm.btri, 7),
  bfaceHist: Object.entries(Array.from(tm.bface).reduce((h, f) => { h[f] = (h[f] || 0) + 1; return h; }, {})).sort(), quality: tm.quality, stats: { ...tm.stats, ms: undefined },
  fieldSamples: tm.field.samples, fieldFloor: tm.field.floor, fieldSum: ARR(tm.field.grid, 11), fieldDims: tm.field.dims });
const cfgs = [
  ['box', { h: 4 }], ['box', { h: 2.5 }], ['box', { h: 3, curv: 0, thick: 0 }], ['box', { h: 3, snap: false }], ['boxThin', { h: 2 }], ['boxThin', { h: 1.5, thick: 3 }], ['boxRot', { h: 3 }], ['boxRot', { h: 2.5, featurePasses: 1 }],
  ['cyl', { h: 3 }], ['cyl', { h: 2.2 }], ['cyl', { h: 3, featurePasses: 0 }], ['sph', { h: 3 }], ['sph', { h: 2.4, levels: 2 }], ['boxNoFaces', { h: 3 }], ['box', { h: 4, grade: 0.3, levels: 2 }], ['cyl', { h: 3, curv: 0.8 }],
];
const meshed = {};
for (const [name, o] of cfgs) {
  const [m, f] = meshes[name];
  run('tetMesh', { name, o }, () => { const tm = T.tetMesh(m, f, o); meshed[name + JSON.stringify(o)] = tm; return summ(tm); });
}
// full arrays for the smallest case
run('tetMeshFull', { name: 'box', o: { h: 6 } }, () => { const tm = T.tetMesh(...[meshes.box[0], meshes.box[1], { h: 6 }]); return { nodes: arr(tm.nodes), tets: arr(tm.tets), btri: arr(tm.btri), bface: arr(tm.bface) }; });
// T10
for (const [name, o] of [['box', { h: 4 }], ['cyl', { h: 3 }], ['sph', { h: 3 }]]) {
  const [m, f] = meshes[name];
  run('toT10', { name, o }, () => { const tm = T.tetMesh(m, f, o), bvh = T.buildBVH(m), t10 = T.toT10(tm, m, f, bvh); return { n: t10.nodes.length / 3, sum: ARR(t10.nodes), corners: t10.corners, sumTets10: ARR(t10.tets10, 9), sumBtri6: ARR(t10.btri6, 9), order: t10.order, stats: { ...t10.stats, ms: undefined } }; });
}
// errors and hostile
run('tetMesh', { name: 'empty', o: { h: 3 } }, () => T.tetMesh({ positions: [], indices: [] }, [], { h: 3 }));
for (const h of [0, -1, NaN, undefined]) run('tetMesh', { name: 'box', o: { h } }, () => T.tetMesh(meshes.box[0], meshes.box[1], { h }));
run('tetMesh', { name: 'box', o: { h: 3, maxTets: 40 } }, () => T.tetMesh(meshes.box[0], meshes.box[1], { h: 3, maxTets: 40 }));
run('tetMesh', { name: 'box', o: { h: 1, maxTets: 300 } }, () => T.tetMesh(meshes.box[0], meshes.box[1], { h: 1, maxTets: 300 }));
// BVH
for (const name of ['box', 'cyl', 'sph', 'boxRot']) {
  const m = meshes[name][0], b = T.buildBVH(m);
  run('bvhInfo', { name }, () => ({ diag: b.diag, bbox: b.bbox }));
  for (let i = 0; i < 14; i++) { const p = [rr(-8, 14), rr(-8, 14), rr(-8, 14)]; run('bvh', { name, p }, () => ({ c: b.closest(p), n: [1, 2, 4].map((r) => b.near(p, r)), inside: b.inside(p) })); }
  for (let i = 0; i < 8; i++) { const p = [rr(-8, 14), rr(-8, 14), rr(-8, 14)], q = [rr(-8, 14), rr(-8, 14), rr(-8, 14)], d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]]; run('hit', { name, p, d }, () => b.firstHit(p, d, 1, 0)); }
  for (const t of [0, 1, 5]) run('triN', { name, t }, () => b.triN(t));
  run('bvh', { name, p: [2, 2, 2] }, () => ({ c: b.closest([2, 2, 2], (t) => t % 2 === 0), n: [], inside: b.inside([2, 2, 2]) }));
}
run('bvhEmpty', {}, () => { const b = T.buildBVH({ positions: [], indices: [] }); return { c: b.closest([0, 0, 0]), n: b.near([0, 0, 0], 5), inside: b.inside([0, 0, 0]), diag: b.diag, bbox: b.bbox }; });
// quality
const X = [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0.3, 0.3, 0.3, 1, 1, 0.02, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0.4, 0.4, 0];
for (const v of [[0, 1, 2, 3], [0, 1, 3, 2], [0, 1, 2, 4], [4, 1, 2, 3], [5, 6, 7, 8], [0, 1, 2, 8], [0, 1, 2, 2]]) { run('vol', { v }, () => T.tetVolume(X, ...v)); run('tq', { v }, () => T.tetQuality(X, v)); }
run('mq', {}, () => T.meshQuality(X.slice(0, 15), [0, 1, 2, 3, 0, 1, 2, 4, 4, 1, 2, 3]));
run('mq', {}, () => T.meshQuality([], []));
// lattice / bisect
for (const [bmin, bmax, h] of [[[0, 0, 0], [10, 8, 6], 4], [[0, 0, 0], [10, 8, 6], 2.5], [[-1, -2, -3], [5, 1, 2], 1.7], [[0, 0, 0], [20, 3, 2], 2], [[0, 0, 0], [1, 1, 1], 5], [[0, 0, 0], [10, 0, 10], 3]]) {
  run('bcc', { bmin, bmax, h }, () => { const l = T.bccLattice({ min: bmin, max: bmax }, h); return { n: l.pts.n, sumP: ARR(Array.from(l.pts.a.slice(0, 3 * l.pts.n))), tets: l.tets.length / 4, sumT: ARR(l.tets, 7), spacing: l.spacing, cubes: l.cubes }; });
}
run('bisect', {}, () => { const l = T.bccLattice({ min: [0, 0, 0], max: [4, 4, 4] }, 2); const pts = l.pts; const T2 = T.bisectRefine(pts, l.tets, (e, TT) => TT[4 * e] % 3 === 0, { rounds: 2 }); return { n: pts.n, tets: T2.length / 4, sumT: ARR(T2, 7), sumP: ARR(Array.from(pts.a.slice(0, 3 * pts.n))) }; });
run('bisect', {}, () => { const l = T.bccLattice({ min: [0, 0, 0], max: [4, 4, 4] }, 2); const pts = l.pts; const T2 = T.bisectRefine(pts, l.tets, (e, TT) => e < 10, { rounds: 3, maxTets: 600 }); return { n: pts.n, tets: T2.length / 4, sumT: ARR(T2, 7) }; });
// improveInterior, t10DetJ, faceCounts, exactFace
run('improve', {}, () => { const nodes = Float64Array.from([0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0.3, 0.3, 0.001, 1, 1, 1, -1, 0.2, 0.3, 0.2, -1, 0.3]); const tets = Int32Array.from([0, 1, 2, 4, 0, 1, 3, 4, 1, 2, 3, 4, 0, 2, 3, 4]); const mv = T.improveInterior(nodes, tets, Int32Array.from([0, 1, 2, 0, 1, 3, 1, 2, 3, 0, 2, 3]), 10); return { mv, nodes: arr(nodes) }; });
const cornersEl = [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0.5, 0, 0, 0.5, 0.5, 0, 0, 0.5, 0, 0, 0, 0.5, 0.5, 0, 0.5, 0, 0.5, 0.5];
run('detJ', {}, () => T.t10DetJ(cornersEl, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]));
run('detJ', {}, () => T.t10DetJ(cornersEl.map((x, i) => (i === 14 ? x + 0.4 : x)), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]));
const fs = [{ type: 'plane', n: [0, 0, 1], o: [0, 0, 0] }, { type: 'plane' }, { type: 'cylinder', axis: { o: [0, 0, 0], d: [0, 0, 1] }, r: 2 }, { type: 'cylinder', axis: { o: [0, 0, 0], d: [0, 0, 1] }, r: 0 }, { type: 'bspline' }, { surf: { type: 'sphere', c: [0, 0, 0], r: 1, range: [0, 1, 0, 1] } }, {}];
run('faceCounts', {}, () => T.faceCounts(Int32Array.from([0, 0, 1, 2, 3, 4, 4, 6, -1, 9, 3]), fs));
for (let i = 0; i < fs.length; i++) run('exact', { f: fs[i] }, () => T.exactFace(fs[i]));
run('exact', { f: null }, () => T.exactFace(null));
finish();

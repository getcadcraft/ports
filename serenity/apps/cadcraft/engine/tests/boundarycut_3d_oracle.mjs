// Oracle for boundarycut_3d.rs (plan3d, run3d, sheetFaces, placeSheet, closedTree, worldPoint of boundarycut-cmd.js; CadCraft 0.17.0):
//   node boundarycut_3d_oracle.mjs <0.17.0 app dir> > data/boundarycut_3d_oracle.json
// Those functions are private to the command file: a copy of its text with the relative imports made absolute and an export line added
// is loaded from a temporary file (the original is not touched).
import path from 'node:path';
import fs from 'node:fs';
import os from 'node:os';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const url = (p) => pathToFileURL(path.join(APP, p)).href;
let src = fs.readFileSync(path.join(APP, 'boundarycut-cmd.js'), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (_, p) => `from '${url(p)}'`).replace(/import\('\.\/([^']+)'\)/g, (_, p) => `import('${url(p)}')`);
src += '\nexport { plan3d, run3d, sheetFaces, placeSheet, closedTree, worldPoint };\n';
const tmp = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'bc3d-')), 'bc.mjs');
fs.writeFileSync(tmp, src);
const X = await import(pathToFileURL(tmp).href);
const M = await import(path.join(APP, 'm3d/model.js'));
const V = await import(path.join(APP, 'm3d/vec.js'));
const BC = await import(path.join(APP, 'boundarycut.js'));
const SI = M.solidInfo;
const B3 = await import(path.join(APP, 'boolean3d.js'));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const K = 0.001;
const sq = (x0, y0, x1, y1, z = 0) => [[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]];
const names = {};
const build = () => {
  const m = new M.Model();
  m.k = K;
  const faces = (def) => [...def.faces.keys()];
  const ids = {};
  m.change('build', () => {
    const box = (name, x, y, z, w, h, dz) => { const d = m.newDef('group', name); M.addPolygon(d, M.rectPts([0, 0, 0], [1, 0, 0], [0, 1, 0], w, h)); M.pushPull(d, faces(d).pop(), dz); return m.place(m.root, d.id, V.translation([x, y, z])); };
    ids.cross = box('Cross', 1, 1, 0, 4, 4, 2);
    ids.inside = box('Inside', 3, 3, 0, 1, 1, 1);
    ids.outside = box('Outside', 10, 10, 0, 1, 1, 1);
    const sh = M.meshDef(m, [{ loops: [sq(0, 0, 3, 3)], color: '#ff0000' }, { loops: [sq(8, 8, 9, 9)] }, { loops: [sq(2, 2, 4, 4, 0)] }], 'Sheet', 'group');
    ids.sheet = m.place(m.root, sh.id, V.translation([1.5, 1.5, 0]));
    const nest = m.newDef('group', 'Nest');
    m.place(nest, sh.id, V.translation([0, 0, 1]));
    ids.nest = m.place(m.root, nest.id, V.identity ? V.identity() : V.ident());
    const t = M.meshDef(m, [{ loops: [[[1, 1, 0], [6, 1, 0], [6, 6, 1]]] }, { loops: [[[1, 1, 0], [6, 6, 1], [1, 6, 0]]] }], 'TmpMesh', 'group');
    const md = m.newMeshDef(M.meshFromGeometry(t).mesh, 'MeshT');
    m.defs.delete(t.id);
    ids.mesh = m.place(m.root, md.id, V.ident());
    const e = M.edgesDef(m, [[[0, 0, 0], [5, 5, 0]]], 'Wire');
    ids.wire = m.place(m.root, e.id, V.ident());
    ids.locked = box('Locked', 2, 2, 0, 4, 4, 1);
    ids.mirror = box('Mirror', 2, 2, 0, 3, 3, 1);
    m.root.insts.get(ids.mirror).m = V.mmul(V.translation([8, 0, 0]), [-1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
    m.root.insts.get(ids.locked).locked = true;
    m.root.insts.get(ids.cross).name = 'Mine';
  });
  return { m, ids };
};
const rect = (a, b) => BC.boundaryFromRect({ x: a[0], y: a[1] }, { x: b[0], y: b[1] });
const bounds = { r1: rect([2000, 2000], [6000, 6000]), r2: rect([0, 0], [2500, 2500]), tri: BC.boundaryFromPoints([{ x: 1000, y: 1000 }, { x: 7000, y: 1500 }, { x: 3000, y: 5000 }]), big: rect([-50000, -50000], [50000, 50000]) };
const dirs = { up: [0, 0, 1], down: [0, 0, -1], tilt: [0.28, 0, 0.96], side: [1, 0, 0] };
const c = (m) => ({ doc: { model3d: m }, print() {} });
const summary = (m) => [...m.root.insts.entries()].map(([iid, i]) => { const d = m.def(i.def); const tris = B3.solidTriangles ? B3.solidTriangles(m, iid) : []; let lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; for (const t of tris) for (const p of t) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], p[k]); hi[k] = Math.max(hi[k], p[k]); } return { iid, name: d.name, kind: d.kind, faces: d.faces.size, verts: d.verts.size, soft: [...d.edges.values()].filter((e) => e.soft).length, edges: d.edges.size, insts: d.insts.size, tris: tris.length, lo, hi, iname: i.name ?? null, m: [...i.m] }; });
const out = { bounds: Object.fromEntries(Object.entries(bounds).map(([k, b]) => [k, fix({ pts: b.pts.map((p) => ({ x: p.x, y: p.y, b: p.b || 0 })) })])), dirs, K, snap: null, cases: [], places: [], wp: [], closed: [] };
{ const { m, ids } = build(); out.snap = m.snapshot(); out.ids = ids; }
const sets = { all: ['cross', 'inside', 'outside', 'sheet', 'nest', 'mesh', 'wire', 'locked', 'mirror'], nocut: ['inside', 'outside', 'sheet', 'nest', 'mesh', 'wire', 'locked', 'mirror'], sheets: ['sheet', 'nest'], cut: ['cross'], none: [] };
for (const [bn, B] of Object.entries(bounds)) for (const [dn, d] of Object.entries(dirs)) for (const keep of ['in', 'out']) for (const [sn, set] of Object.entries(sets)) {
  const { m, ids } = build();
  const iids = set.map((n) => ids[n]);
  const plan = await X.plan3d(c(m), iids, B, d, keep);
  const rec = { b: bn, d: dn, keep, set: sn, plan: null, after: null, count: null };
  if (plan) {
    rec.plan = { ring: fix(plan.ring), jobs: plan.jobs.map((j) => fix({ iid: j.iid, act: j.act, name: j.name ?? null, mesh: !!j.mesh, ntris: j.tris ? j.tris.length : null, r: j.r ? { faces: j.r.faces, clipped: j.r.clipped, removed: j.r.removed } : null, soft: j.soft ?? null })) };
    if (!plan.jobs.some((j) => j.act === 'cut')) {
      const count = { solids: 0, mesh: 0, gone3d: 0, locked: 0, nothing: 0, sheets: 0, faceCut: 0, faceGone: 0, failed: [] };
      X.run3d(c(m), { M3: M }, plan, d, keep, count);
      rec.count = count; rec.after = fix(summary(m));
    }
  }
  out.cases.push(rec);
}
// closedTree and worldPoint
{ const { m, ids } = build(); for (const n of Object.keys(ids)) { const def = m.def(m.root.insts.get(ids[n]).def); out.closed.push({ n, r: X.closedTree(m, def, SI) }); } }
const fr = { o: [1, 2, 3], x: [0, 1, 0], y: [-1, 0, 0], z: [0, 0, 1] };
out.frame = fr;
for (const [p, on, frame] of [[[1, 2, 3], false, null], [[1, 2, 3], true, null], [[1, 2, 3], true, fr], [[4, 5, 6], false, fr], [[4, 5], true, fr]]) out.wp.push({ p, on, frame: !!frame, r: fix(X.worldPoint({ doc: frame ? { faceDraw: true, inModel: true, ucs: { frame } } : {} }, { x: p[0], y: p[1], ...(p[2] === undefined ? {} : { z: p[2] }) }, on)) });
fs.rmSync(path.dirname(tmp), { recursive: true });
console.log(JSON.stringify(out));

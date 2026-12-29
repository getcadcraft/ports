// Oracle for bool3d.rs `boolean_solids_full` and the figure it keeps with a solid it cut a circle into (def.exactCut; 0.17.0):
//   node solids_cut_oracle.mjs <0.17.0 app dir> <dir with manifold.js and manifold.wasm of manifold-3d> > data/solids_cut_oracle.json
// Each case builds its own model (cylinders with their circles tagged, boxes), runs booleans one after the other (the later
// ones read the figure and the operand tree kept by the earlier) and records every result; the model before is kept as the
// JavaScript's snapshot, for the Rust test to restore.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const MAN = process.argv[3] || './manifold-3d';
const M = await import(path.join(APP, 'm3d/model.js'));
const V = await import(path.join(APP, 'm3d/vec.js'));
const B3 = await import(path.join(APP, 'boolean3d.js'));
const { exactSolid } = await import(path.join(APP, 'curves/round.js'));
const SO = await import(path.join(APP, 'model3d.js'));
const MF = await B3.manifold(() => import(pathToFileURL(path.resolve(MAN, 'manifold.js')).href));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const faces = (def) => [...def.faces.keys()];
const build = () => {
  const m = new M.Model();
  const ids = {};
  m.change('build', () => {
    const box = (name, p, w, h, dz) => { const d = m.newDef('group', name); M.addPolygon(d, M.rectPts([0, 0, 0], [1, 0, 0], [0, 1, 0], w, h)); M.pushPull(d, faces(d).pop(), dz); return m.place(m.root, d.id, V.translation(p)); };
    const cyl = (name, p, r, n, dz) => { const d = m.newDef('group', name); const pts = M.ngonPts([0, 0, 0], [0, 0, 1], [1, 0, 0], r, n); M.addPolygon(d, pts); M.tagCurve(d, pts, 'circle', true); M.pushPull(d, faces(d).pop(), dz); return m.place(m.root, d.id, V.translation(p)); };
    ids.cylA = cyl('Cyl', [0, 0, 0], 0.5, 16, 1);
    ids.cylB = cyl('Cyl2', [0.6, 0, 0], 0.5, 16, 1);
    ids.boxFar = box('Box', [3, 0, 0], 1, 1, 1);
    ids.plate = box('Plate', [-2, -2, 0], 4, 4, 1);
    ids.pin = cyl('Pin', [0, 0, -1], 0.4, 12, 3);
    ids.half = box('Half', [0, -1, -1], 2, 2, 3);
    ids.box1 = box('B1', [10, 0, 0], 2, 2, 2);
    ids.box2 = box('B2', [11, 1, 1], 2, 2, 2);
    ids.cylBig = cyl('Big', [20, 0, 0], 2, 32, 3);
  });
  return { m, ids };
};
const out = { cases: [] };
// A chain: booleans one after the other on the same model; the later ones read what the earlier ones kept with their results
// (def.exactCut: the true volume and the operand tree).
const chain = (name, steps) => {
  const { m, ids } = build();
  const snap = m.snapshot();
  const res = [];
  let last = null;
  for (const s of steps) {
    const ref = (k) => (k === '$' ? last : ids[k]);
    const a = s.a.map(ref), b = (s.b || []).map(ref);
    let r;
    try {
      const x = B3.booleanSolids(MF, m, s.op, a, b);
      last = x.iid;
      const def = m.def(m.root.insts.get(x.iid).def), c = def.exactCut;
      const vsum = [...def.verts.values()].reduce((t, p) => t + p[0] + 2 * p[1] + 3 * p[2], 0);
      r = { res: x, vsum, cut: c ? { v: c.v, sig: c.sig, tree: !!c.tree } : null, ex: (() => { const e = exactSolid(def); return e ? e.volume : null; })(), file: (() => { const j = JSON.parse(JSON.stringify(M.defToJSON(def))).exactCut; if (!j) return null; const st = (n) => (n.op ? [...n.a, ...n.b].reduce((t, x) => { const y = st(x); return [t[0] + y[0], t[1] + y[1]]; }, [0, 0]) : [n.tris.length, n.circles.length]); return { v: j.v, sig: j.sig, tree: j.tree ? st(j.tree) : null }; })(), solids: SO.solidsOf(m).filter((q) => q.iid === x.iid).map((q) => ({ iid: q.iid, curve: q.curve, volume: q.volume })) };
    } catch (e) { r = { error: String(e.message) }; }
    res.push({ op: s.op, a, b, r: fix(r) });
  }
  out.cases.push({ name, snap, steps: res });
};
chain('cut-then-hole', [{ op: 'subtract', a: ['cylA'], b: ['half'] }, { op: 'subtract', a: ['$'], b: ['pin'] }]);
chain('cut-then-union', [{ op: 'subtract', a: ['cylA'], b: ['half'] }, { op: 'union', a: ['$', 'cylB'] }]);
chain('cut-cut-intersect', [{ op: 'intersect', a: ['cylA', 'half'] }, { op: 'subtract', a: ['$'], b: ['pin'] }, { op: 'union', a: ['$', 'boxFar'] }]);
chain('cut-then-box', [{ op: 'subtract', a: ['cylBig'], b: ['box1'] }, { op: 'subtract', a: ['$'], b: ['box2'] }]);
console.log(JSON.stringify(out));

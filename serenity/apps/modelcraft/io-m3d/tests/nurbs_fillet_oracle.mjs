// Oracle for cc-m3d nurbs_blend_prep / nurbs_solid_mesh: ModelCraft 0.17.0 nurbs/blend.js (fillet, edgeMarks, chain*) on the real
// manifold-3d 3.5.4 wasm.
//   node nurbs_fillet_oracle.mjs <modelcraft-0.17.0 app folder> <manifold-3d folder> > data/nurbs_fillet_oracle.json
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || './app'), MAN = path.resolve(process.argv[3] || './manifold-3d');
const load = (rel) => import(pathToFileURL(path.join(APP, rel)).href);
const M = await (await import(pathToFileURL(path.join(MAN, 'manifold.js')).href)).default();
M.setup?.();
await load('nurbs/step.js');   // registers step.shellOf for deriveTopology (index.js always loads it)
const D = await load('nurbs/doc.js'), B = await load('nurbs/solid.js'), BL = await load('nurbs/blend.js');
const grab = (f) => { try { return { ok: f() }; } catch (e) { return { err: e.code || String(e.message), vars: e.vars || null }; } };
const sewOf = (doc, id) => { const s = B.sew(B.facesOf(doc, id), { tol: 0.05 }); return { closed: s.closed, volume: s.volume, area: s.area, tris: s.triangles }; };
const pick = (o, keys) => Object.fromEntries(keys.filter((k) => o[k] !== undefined).map((k) => [k, o[k]]));
const digest = (r, doc0) => {
  const sol = B.solid(r.doc, r.id), f = r.report.fillet || {};
  return {
    id: r.id, faces: sol.faces.length, hasBrep: !!sol.brep, sew: sewOf(r.doc, r.id),
    boolean: pick(r.report, ['method', 'volume', 'faces', 'triangles', 'deviation', 'residual', 'meeting', 'slivers', 'tangentFixed', 'closedAgain', 'volumeAgain', 'why', 'surfaceWhy']),
    fillet: { ...pick(f, ['radius', 'radius2', 'convex', 'length', 'closedEdge', 'stations', 'deviation', 'changed', 'bound', 'tangent', 'section', 'rho', 'weight', 'weightHeld', 'distance2', 'curvature']), faces: f.faces, nface: (f.face || []).length, law: f.law || null, chain: f.chain || null },
    topology: r.report.topology || null,
  };
};
const cases = [];
const mk = (corner, size) => { const r = B.box(D.newDoc(), { corner, size, name: 'blk' }); return r; };
const box = mk([0, 0, 0], [20, 20, 20]);
const ids = B.solid(box.doc, box.id).faces;
const run = (name, doc, sid, a, b, o) => cases.push({ name, a, b, o, r: grab(() => digest(BL.fillet(M, doc, sid, a, b, o), doc)) });
// faces of the box: 0 bottom z0, 1 top z1, 2 front y0, 3 back y1, 4 left x0, 5 right x1
const F = (i) => ids[i];
run('convex', box.doc, box.id, F(1), F(5), { radius: 3 });
run('convex-small', box.doc, box.id, F(0), F(2), { radius: 0.5, tol: 0.01 });
run('convex-var', box.doc, box.id, F(1), F(3), { radius: 2, radius2: 5 });
run('convex-big', box.doc, box.id, F(1), F(4), { radius: 9 });
run('too-big', box.doc, box.id, F(1), F(4), { radius: 30 });
run('conic', box.doc, box.id, F(1), F(5), { radius: 4, section: 'conic', rho: 0.4 });
run('tangent', box.doc, box.id, F(1), F(5), { radius: 4, section: 'tangent', weight: 1.3 });
run('chamfer', box.doc, box.id, F(1), F(5), { radius: 3, section: 'chamfer', distance2: 3 });
run('two-dist', box.doc, box.id, F(1), F(5), { radius: 3, section: 'chamfer', distance2: 5 });
run('law', box.doc, box.id, F(1), F(5), { radius: 2, radius2: 2, points: [{ t: 0.5, radius: 4 }] });
run('width', box.doc, box.id, F(1), F(5), { radius: 2, width: 5 });
run('same-face', box.doc, box.id, F(1), F(1), { radius: 2 });
run('no-edge', box.doc, box.id, F(0), F(1), { radius: 2 });
run('bad-size', box.doc, box.id, F(1), F(5), { radius: -1 });
run('bad-section', box.doc, box.id, F(1), F(5), { radius: 1, section: 'zzz' });
run('no-solid', box.doc, 'nope', F(1), F(5), { radius: 1 });
// an L shaped solid: a box plus a box (concave edge where they meet)
{
  const a = mk([0, 0, 0], [30, 20, 10]);
  const u = B.add ? null : null; void u;
  const b = B.box(a.doc, { corner: [0, 0, 10], size: [10, 20, 15], name: 'blk2' });
  const un = grab(() => B.boolean(M, b.doc, a.id, b.id, 'union', {}));
  if (un.ok) {
    const sid = un.ok.id, fl = B.facesOf(un.ok.doc, sid);
    cases.push({ name: 'L-faces', n: fl.length, r: { ok: { sew: sewOf(un.ok.doc, sid), method: un.ok.report.method } } });
    // find the concave edge: faces whose planes meet at x=10,z=10 line
    const names = fl.map((f) => f.id);
    const lines = [];
    for (let i = 0; i < fl.length; i++) for (let j = i + 1; j < fl.length; j++) {
      const r = grab(() => digest(BL.fillet(M, un.ok.doc, sid, names[i], names[j], { radius: 2 }), 0));
      lines.push({ a: i, b: j, r });
    }
    cases.push({ name: 'L-all-pairs', r: { ok: lines } });
  } else cases.push({ name: 'L-union', r: un });
}
// edge marks and chains
const em = (a, b, ts) => BL.edgeMarks(box.doc, box.id, a, b, ts);
cases.push({ name: 'edgeMarks', r: { ok: [em(F(1), F(5), [0, 0.25, 0.5, 1]), em(F(1), F(1), [0]), em(F(0), F(1), [0])] } });
cases.push({ name: 'chainCheck', r: { ok: [
  BL.chainCheck(box.doc, box.id, [{ a: F(1), b: F(5) }, { a: F(1), b: F(3) }]),
  BL.chainCheck(box.doc, box.id, [{ a: F(1), b: F(5) }]),
  BL.chainCheck(box.doc, box.id, [{ a: F(1), b: F(5) }, { a: F(0), b: F(4) }]),
  BL.chainCheck(box.doc, box.id, [{ a: F(1), b: F(5) }, { a: F(1), b: F(3) }, { a: F(1), b: F(4) }, { a: F(1), b: F(2) }]),
] } });
cases.push({ name: 'chainMarks', r: { ok: [
  BL.chainMarks(box.doc, box.id, [{ a: F(1), b: F(5) }, { a: F(1), b: F(3) }], [0, 0.3, 0.5, 1]),
  BL.chainMarks(box.doc, box.id, [{ a: F(1), b: F(5) }, { a: F(0), b: F(4) }], [0.5]),
] } });
console.log(JSON.stringify({ ids, cases }));

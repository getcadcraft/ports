// Oracle for cc-m3d nurbs_blend_edges: ModelCraft 0.17.0 nurbs/blend.js filletEdges at a notch (inside corner of three concave edges),
// with the sphere-by-trim retry and the inside-corner build, on the real manifold-3d 3.5.4 wasm.
//   node nurbs_fillet_inside_oracle.mjs <modelcraft-0.17.0 app folder> <manifold-3d folder> > data/nurbs_fillet_inside_oracle.json
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || './app'), MAN = path.resolve(process.argv[3] || './manifold-3d');
const load = (rel) => import(pathToFileURL(path.join(APP, rel)).href);
const M = await (await import(pathToFileURL(path.join(MAN, 'manifold.js')).href)).default();
M.setup?.();
await load('nurbs/step.js');
const D = await load('nurbs/doc.js'), B = await load('nurbs/solid.js'), BL = await load('nurbs/blend.js');
const grab = (f) => { try { return { ok: f() }; } catch (e) { return { err: e.code || String(e.message), vars: e.vars || {} }; } };
const sewOf = (doc, id) => { const s = B.sew(B.facesOf(doc, id), { tol: 0.05 }); return { closed: s.closed, volume: s.volume, area: s.area, tris: s.triangles }; };
const num = (x) => (x === undefined ? null : x);
const digest = (r) => {
  const sol = B.solid(r.doc, r.id), rp = r.report;
  return {
    faces: sol.faces.length, sew: sewOf(r.doc, r.id), method: rp.method ?? null, volume: num(rp.volume), edges: rp.edges,
    corners: (rp.corners || []).map((c) => ({ kind: c.kind, edges: c.edges, radius: c.radius, point: c.point, taken: num(c.taken), nface: c.face ? c.face.length : null,
      setbacks: c.setbacks || null, gap: num(c.gap), angle: num(c.angle), flat: num(c.flat), patches: num(c.patches), folded: num(c.folded) })),
    nfillets: (rp.fillets || []).length, topology: rp.topology ? { ok: rp.topology.ok, why: rp.topology.why ?? null } : null,
  };
};
const a = B.box(D.newDoc(), { corner: [0, 0, 0], size: [30, 30, 30], name: 'big' });
const b = B.box(a.doc, { corner: [-5, -5, 15], size: [20, 20, 20], name: 'cut' });
const nb = B.boolean(M, b.doc, a.id, b.id, 'subtract', {});
const F = B.solid(nb.doc, nb.id).faces;
// the notch's three faces (the last three): floor z=15, wall y=15, wall x=15
const [fz, fy, fx] = F.slice(-3);
const cases = [];
const run = (name, edges, o) => cases.push({ name, edges, o, r: grab(() => digest(BL.filletEdges(M, nb.doc, nb.id, edges.map(([i, j]) => ({ a: F[i], b: F[j] })), o))) });
const n = F.length;
run('one-inside', [[n - 3, n - 2]], { radius: 3 });
run('two-inside', [[n - 3, n - 2], [n - 3, n - 1]], { radius: 3 });
run('three-inside', [[n - 3, n - 2], [n - 3, n - 1], [n - 2, n - 1]], { radius: 3 });
run('three-inside-mitre', [[n - 3, n - 2], [n - 3, n - 1], [n - 2, n - 1]], { radius: 3, corners: false });
run('three-inside-chamfer', [[n - 3, n - 2], [n - 3, n - 1], [n - 2, n - 1]], { radius: 3, chamfer: true });
run('three-inside-setback', [[n - 3, n - 2], [n - 3, n - 1], [n - 2, n - 1]], { radius: 3, setbacks: [{ faces: [fz, fy, fx], distance: 6 }] });
console.log(JSON.stringify({ method: nb.report.method, n, sew: sewOf(nb.doc, nb.id), cases }));

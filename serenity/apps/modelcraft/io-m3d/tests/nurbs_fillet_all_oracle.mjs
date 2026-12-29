// Oracle for cc-m3d nurbs_blend_edges / nurbs_setback: ModelCraft 0.17.0 nurbs/blend.js filletEdges (corners, set-backs) on the real
// manifold-3d 3.5.4 wasm.
//   node nurbs_fillet_all_oracle.mjs <modelcraft-0.17.0 app folder> <manifold-3d folder> > data/nurbs_fillet_all_oracle.json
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
const cases = [];
const box = B.box(D.newDoc(), { corner: [0, 0, 0], size: [20, 20, 20], name: 'blk' });
const F = B.solid(box.doc, box.id).faces;
const run = (name, doc, sid, edges, o) => cases.push({ name, edges, o, r: grab(() => digest(BL.filletEdges(M, doc, sid, edges.map(([a, b]) => ({ a: sid === box.id ? F[a] : a, b: sid === box.id ? F[b] : b })), o))) });
// box faces: 0 bottom z0, 1 top z1, 2 front y0, 3 back y1, 4 left x0, 5 right x1
const TOP = [[1, 5], [1, 3], [3, 5]];
run('one', box.doc, box.id, [[1, 5]], { radius: 3 });
run('two-edges', box.doc, box.id, [[1, 5], [1, 3]], { radius: 3 });
run('three-sphere', box.doc, box.id, TOP, { radius: 3 });
run('three-mitre', box.doc, box.id, TOP, { radius: 3, corners: false });
run('three-chamfer', box.doc, box.id, TOP, { radius: 3, chamfer: true });
run('dup', box.doc, box.id, [[1, 5], [5, 1]], { radius: 3 });
run('none', box.doc, box.id, [], { radius: 3 });
run('too-big', box.doc, box.id, TOP, { radius: 11 });
run('setback', box.doc, box.id, TOP, { radius: 3, setbacks: [{ faces: [F[1], F[3], F[5]], distance: 6 }] });
run('setback-default', box.doc, box.id, TOP, { radius: 3, setbacks: [{ faces: [F[1], F[3], F[5]] }] });
run('setback-short', box.doc, box.id, TOP, { radius: 3, setbacks: [{ faces: [F[1], F[3], F[5]], distance: 0.5 }] });
run('setback-chamfer', box.doc, box.id, TOP, { radius: 3, chamfer: true, setbacks: [{ faces: [F[1], F[3], F[5]], distance: 6 }] });
run('setback-none', box.doc, box.id, TOP, { radius: 3, setbacks: [{ faces: [F[0], F[2], F[4]], distance: 6 }] });
run('chain-run', box.doc, box.id, [[1, 5], [1, 3]], { radius: 3, chain: true });
console.log(JSON.stringify({ ids: F, cases }));

// The Node oracle for kernel-smlib/convert.js toCcNurbs, fromCcNurbs and cutAtSeams (ModelCraft 0.17.0), with the cc-nurbs JS modules as `N`.
// The kernel topologies it starts from are the ones tests/data/smlib_convert_oracle.json holds (cyl, box, sph, cut), solids made by cc-nurbs
// itself and written back as the kernel's plain data, and edited copies (a face laid out as a NURBS patch, an edge fitted as a spline, an
// arc cut in two so that a spline edge crosses the seam of a cylinder). Run from anywhere:
//   node tests/smlib_to_cc_oracle.mjs <app folder of the 0.17.0 JS> tests/data/smlib_convert_oracle.json > tests/data/smlib_to_cc_oracle.json
import fs from 'node:fs'; import path from 'node:path'; import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2]);
const load = (rel) => import(pathToFileURL(path.join(APP, rel)).href);
const CV = await load('kernel-smlib/convert.js');
const N = {
  brep: await load('nurbs/brep.js'), analytic: await load('nurbs/analytic.js'), freeform: await load('nurbs/freeform.js'),
  curve: await load('nurbs/curve.js'), surface: await load('nurbs/surface.js'), ssi: await load('nurbs/ssi.js'),
  solid: await load('nurbs/solid.js'), doc: await load('nurbs/doc.js'),
};
await load('nurbs/step.js');
const src = JSON.parse(fs.readFileSync(process.argv[3], 'utf8')).topo;
const J = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const topos = { cyl: J(src.cyl.topo), box: J(src.box.topo), sph: J(src.sph.topo), cut: J(src.cut.topo) };
const sub = (a, b) => a.map((x, i) => x - b[i]), dot = (a, b) => a.reduce((s, x, i) => s + x * b[i], 0);
function nurbsPlane(topo, fi, bump = 0) {
  const f = topo.faces[fi], s = f.s, ids = new Set();
  for (const L of f.loops) for (const ce of L) { const e = topo.edges[Math.abs(ce) - 1]; ids.add(e.v[0]); ids.add(e.v[1]); }
  const pts = [...ids].map((i) => sub(topo.vertices[i], s.o)), us = pts.map((p) => dot(p, s.x)), vs = pts.map((p) => dot(p, s.y));
  const [u0, u1, v0, v1] = [Math.min(...us) - 0.5, Math.max(...us) + 0.5, Math.min(...vs) - 0.5, Math.max(...vs) + 0.5];
  const P = (u, v) => s.o.map((c, i) => c + s.x[i] * u + s.y[i] * v);
  if (bump) {
    const nz = s.x.map((_, i) => s.x[(i + 1) % 3] * s.y[(i + 2) % 3] - s.x[(i + 2) % 3] * s.y[(i + 1) % 3]), uu = [u0, (u0 + u1) / 2, u1], vv = [v0, (v0 + v1) / 2, v1], cps = [];
    for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) { const p = P(uu[i], vv[j]); const h = i === 1 && j === 1 ? bump : 0; cps.push(...p.map((c, k) => c + nz[k] * h)); }
    return { kind: 'nurbs', du: 2, dv: 2, nu: 3, nv: 3, ku: [0, 0, 0, 1, 1, 1], kv: [0, 0, 0, 1, 1, 1], cps };
  }
  return { kind: 'nurbs', du: 1, dv: 1, nu: 2, nv: 2, ku: [0, 0, 1, 1], kv: [0, 0, 1, 1], cps: [...P(u0, v0), ...P(u0, v1), ...P(u1, v0), ...P(u1, v1)] };
}
const fitLine = (topo, ei) => { const e = topo.edges[ei], c = e.c; const a = c.p.map((x, i) => x + c.d[i] * e.t[0]), b = c.p.map((x, i) => x + c.d[i] * e.t[1]); e.c = { kind: 'nurbs', degree: 1, knots: [0, 0, 1, 1], cps: [...a, ...b] }; e.t = [0, 1]; };
// an arc of a circle edge as a polyline spline of n pieces (degree 1)
const fitArc = (topo, ei, t0, t1, n = 360) => {
  const c = topo.edges[ei].c, cps = [], knots = [0];
  for (let k = 0; k <= n; k++) { const t = t0 + (t1 - t0) * k / n; cps.push(...[0, 1, 2].map((i) => c.c[i] + c.a * Math.cos(t) * c.x[i] + c.b * Math.sin(t) * c.y[i])); knots.push(k / n); }
  knots.push(1);
  return { kind: 'nurbs', degree: 1, knots, cps };
};
const D = N.doc, B = N.solid;
const asTopo = (r) => { const b = J(B.solid(r.doc, r.id).brep); return { vertices: b.vertices, edges: b.edges, faces: b.faces.map((f) => ({ s: b.surfaces[f.s], out: f.out, loops: f.loops })) }; };
topos.mbox = asTopo(B.box(D.newDoc(), { corner: [0, 0, 0], size: [4, 5, 6] }));
topos.mcyl = asTopo(B.cylinder(D.newDoc(), { base: [0, 0, 0], axis: [0, 0, 1], radius: 2, height: 5 }));
topos.msph = asTopo(B.sphere(D.newDoc(), { center: [1, 2, 3], radius: 2 }));
const named = { ...topos };
const add = (k, t) => { named[k] = t; };
{ const t = J(topos.mbox); const i = t.edges.findIndex((e) => e.c.kind === 'line'); fitLine(t, i); add('mbox-fitted-edge', t); }
{ const t = J(topos.mbox); const i = t.faces.findIndex((f) => f.s.kind === 'plane'); t.faces[i].s = nurbsPlane(t, i); add('mbox-nurbs-face', t); }
{ const t = J(topos.mbox); const i = t.faces.findIndex((f) => f.s.kind === 'plane'); t.faces[i].s = nurbsPlane(t, i, 0.0004); add('mbox-free-face', t); }
{ const t = J(topos.mbox); const i = t.faces.findIndex((f) => f.s.kind === 'plane'); t.faces[i].s = nurbsPlane(t, i, 0.0004); const ei = Math.abs(t.faces[i].loops[0][0]) - 1; if (t.edges[ei].c.kind === 'line') fitLine(t, ei); add('mbox-free-face-fitted', t); }
{ const t = J(topos.cyl); fitLine(t, 2); add('cyl-fitted-edge', t); }
{ const t = J(topos.mbox); t.faces[0].out = 0; add('bad-out', t); }
{ const t = J(topos.cyl); t.edges[2].c = { kind: 'ssi' }; add('bad-edge-kind', t); }
{ const t = J(topos.cyl); t.faces[2].s = { kind: 'torus', o: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1], R: 3, r: 1 }; add('torus-face', t); }
{ const t = J(topos.cyl); t.faces[0].s = { kind: 'nurbs', du: 1 }; add('bad-nurbs-record', t); }
// the cc-nurbs cylinder with its top circle cut in two arcs, both fitted as splines: the one through angle 0 crosses the seam
{
  const t = J(topos.mcyl);
  const ci = t.edges.map((e, i) => (e.c.kind === 'circle' ? i : -1)).filter((i) => i >= 0);
  const top = ci.find((i) => t.edges[i].c.c[2] > 1);
  if (top !== undefined) {
    const e = t.edges[top], c = e.c, at = (a) => [0, 1, 2].map((i) => c.c[i] + c.a * Math.cos(a) * c.x[i] + c.b * Math.sin(a) * c.y[i]);
    const va = t.vertices.length, vb = va + 1, h = Math.PI / 2;
    t.vertices.push(at(h), at(3 * h));
    const arc1 = fitArc(t, top, h, 3 * h), arc2 = fitArc(t, top, 3 * h, 5 * h);
    t.edges[top] = { c: arc1, t: [0, 1], v: [va, vb] };
    const a = t.edges.length;
    t.edges.push({ c: arc2, t: [0, 1], v: [vb, va] });
    for (const f of t.faces) for (const L of f.loops) { const k = L.findIndex((ce) => Math.abs(ce) - 1 === top); if (k >= 0) L.splice(k, 1, ...(L[k] > 0 ? [top + 1, a + 1] : [-(a + 1), -(top + 1)])); }
    add('mcyl-spline-arcs', t);
  }
}
const cases = [];
const keyify = (x) => J(x);
const plain = (p) => (p && p.vertices ? keyify(p) : p);
const refusal = (e) => ({ refused: e.why || String(e.message), vars: e.vars || null });
const one = (name, topo, opts = {}) => {
  const c = { name, topo, opts };
  try { const r = CV.toCcNurbs(N, topo, opts); c.to = keyify(r); } catch (e) { c.to = refusal(e); }
  if (c.to && c.to.doc) {
    try { c.from = plain(CV.fromCcNurbs(N, { doc: J(c.to.doc) })); } catch (e) { c.from = refusal(e); }
  }
  cases.push(c);
};
for (const [k, t] of Object.entries(named)) one(k, t, { name: 'part' });
one('mbox-tol', named.mbox, { name: 'b', tol: 0.5 });
one('mcyl-tol', named.mcyl, { name: 'c', tol: 0.05 });
// from the cc-nurbs side only
const froms = [];
const fromOnly = (name, data, opts) => { const c = { name, data, frames: opts && opts.frames ? [...opts.frames] : null }; try { c.out = plain(CV.fromCcNurbs(N, J(data), opts || {})); } catch (e) { c.out = refusal(e); } froms.push(c); };
fromOnly('no-solid', { doc: { solids: [] } }); fromOnly('no-doc', {}); 
{ const r = B.box(D.newDoc(), { corner: [0, 0, 0], size: [1, 2, 3] }); const d = J(r.doc); fromOnly('box-from-doc', { doc: d }); const e = J(d); delete e.solids[0].brep; fromOnly('no-topology', { doc: e }); }
{ const r = B.sphere(D.newDoc(), { center: [0, 0, 0], radius: 2 }); const d = J(r.doc); fromOnly('sphere-plain', { doc: d }); fromOnly('sphere-frames', { doc: d }, { frames: new Map([[0, { z: [1, 1, 0.5], turn: 1 }]]) }); fromOnly('sphere-frames-bad', { doc: d }, { frames: new Map([[0, { z: 'x' }], [9, { z: [0, 0, 1] }]]) }); }
{ const r = B.cylinder(D.newDoc(), { base: [0, 0, 0], axis: [0, 0, 1], radius: 2, height: 5 }); fromOnly('cylinder-plain', { doc: J(r.doc) }); }
console.log(JSON.stringify({ cases, froms }));

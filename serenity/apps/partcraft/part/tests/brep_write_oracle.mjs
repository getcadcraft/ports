// The Node oracle for brep-file/write.js and brep-file/from-topo.js (PartCraft 0.17.0): writeBrep over hand-made models (a
// box; a cylinder, cone, cone frustum, sphere, hemisphere, whole sphere and whole torus; a box with a round hole; B-spline
// and ellipse edges, a fitted pcurve on a cylinder; two outer loops on one plane; several solids; a solid with a void) and
// hostile ones (no solid, an unreadable edge, an unknown edge kind, a missing face edge, a number that is not finite), and
// modelFromTopo over the Exact Solids kernel's plain topology. The JS is imported as shipped. Writes
// tests/data/brep_write_oracle.json; tests/brep_write_oracle.rs reads it, writes the same models and compares the text token
// by token (numbers at 1e-9 relative), the counts and the notes.
//   node tests/brep_write_oracle.mjs /path/to/partcraft-0.17.0/app tests/data/brep_write_oracle.json
import { writeFileSync } from 'node:fs';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node brep_write_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const W = await import(new URL('brep-file/write.js', appDir).href);
const T = await import(new URL('brep-file/from-topo.js', appDir).href);
const FIT = await import(new URL('nurbs/fit.js', appDir).href);
const TAU = 2 * Math.PI;

const jsonModel = (m) => JSON.parse(JSON.stringify({ vertices: m.vertices, edges: [...m.edges], faces: m.faces, solids: m.solids }, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? { nonfinite: String(v) } : v)));
const cases = [];
const run = (name, model, extra = {}) => {
  const input = jsonModel(model);
  let out;
  try { const r = W.writeBrep(model); out = { ok: { text: r.text, counts: r.counts, notes: r.notes } }; } catch (e) { out = { error: e.code ?? String(e.message), detail: e.detail ?? null, name: e.constructor?.name }; }
  cases.push({ name, kind: 'write', input, out: JSON.parse(JSON.stringify(out)), ...extra });
};

// ---- the box
function box(w, h, d, o = [0, 0, 0]) {
  const [x, y, z] = o;
  const P = [[x, y, z], [x + w, y, z], [x + w, y + h, z], [x, y + h, z], [x, y, z + d], [x + w, y, z + d], [x + w, y + h, z + d], [x, y + h, z + d]];
  const edges = new Map(), idOf = new Map();
  const line = (a, b) => {
    const k = a < b ? a + '-' + b : b + '-' + a;
    if (!idOf.has(k)) { const lo = Math.min(a, b), hi = Math.max(a, b); const dv = P[hi].map((c, i) => c - P[lo][i]); const L = Math.hypot(...dv); idOf.set(k, edges.size); edges.set(edges.size, { kind: 'line', v0: lo, v1: hi, p: P[lo], d: dv.map((c) => c / L), len: L }); }
    return [idOf.get(k), a < b];
  };
  const quad = (vs, n, o2) => ({ surf: { type: 'plane', o: o2, n }, same: true, loops: [vs.map((v, i) => line(v, vs[(i + 1) % 4]))] });
  const faces = [quad([0, 3, 2, 1], [0, 0, -1], P[0]), quad([4, 5, 6, 7], [0, 0, 1], P[4]), quad([0, 1, 5, 4], [0, -1, 0], P[0]), quad([2, 3, 7, 6], [0, 1, 0], P[2]), quad([0, 4, 7, 3], [-1, 0, 0], P[0]), quad([1, 2, 6, 5], [1, 0, 0], P[1])];
  return { vertices: P, edges, faces, solids: [{ faces: [0, 1, 2, 3, 4, 5], voids: [] }] };
}
run('box', box(4, 3, 2));
run('box offset', box(1.5, 2.25, 0.125, [10, -3, 7]));
{ const m = box(2, 2, 2); m.faces[2].same = false; run('box one face against its normal', m); }
{ const m = box(2, 2, 2); m.faces[0].loops = [m.faces[0].loops[0].slice().reverse().map(([e, f]) => [e, !f])]; run('box face loop reversed', m); }
{ const m = box(2, 2, 2); m.solids = [{ faces: [0, 1, 2, 3, 4], voids: [] }]; run('box open shell', m); }
{ const a = box(1, 1, 1), b = box(1, 1, 1, [5, 0, 0]); const nv = a.vertices.length, ne = a.edges.size, nf = a.faces.length; const m = { vertices: [...a.vertices, ...b.vertices], edges: new Map([...a.edges, ...[...b.edges].map(([i, e]) => [i + ne, { ...e, v0: e.v0 + nv, v1: e.v1 + nv }])]), faces: [...a.faces, ...b.faces.map((f) => ({ ...f, loops: f.loops.map((l) => l.map(([e, fw]) => [e + ne, fw])) }))], solids: [{ faces: [0, 1, 2, 3, 4, 5], voids: [] }, { faces: [6, 7, 8, 9, 10, 11].map((x) => x), voids: [] }] }; run('two boxes', m); }
{ const a = box(6, 6, 6), b = box(2, 2, 2, [2, 2, 2]); const nv = a.vertices.length, ne = a.edges.size, nf = a.faces.length;
  const bf = b.faces.map((f) => ({ surf: { ...f.surf, n: f.surf.n.map((c) => -c) }, same: true, loops: [f.loops[0].slice().reverse().map(([e, fw]) => [e + ne, !fw])] }));
  const m = { vertices: [...a.vertices, ...b.vertices], edges: new Map([...a.edges, ...[...b.edges].map(([i, e]) => [i + ne, { ...e, v0: e.v0 + nv, v1: e.v1 + nv }])]), faces: [...a.faces, ...bf], solids: [{ faces: [0, 1, 2, 3, 4, 5], voids: [[6, 7, 8, 9, 10, 11]] }] }; run('box with a void', m); }

// ---- round solids
const circ = (c, x, y, a, v0, v1, t0 = 0, t1 = TAU) => ({ kind: 'circle', v0, v1, c, x, y, a, b: a, t0, t1 });
function cylinder(r, h, opts = {}) {
  const { turn = 0, flipSide = false, noTop = false } = opts;
  const x = [Math.cos(turn), Math.sin(turn), 0], y = [-Math.sin(turn), Math.cos(turn), 0];
  const V = [mulAdd([0, 0, 0], x, r), mulAdd([0, 0, h], x, r)];
  const edges = new Map([[0, circ([0, 0, 0], x, y, r, 0, 0)], [1, circ([0, 0, h], x, y, r, 1, 1)]]);
  const faces = [
    { surf: { type: 'cylinder', o: [0, 0, 0], d: [0, 0, 1], r }, same: true, loops: flipSide ? [[[0, false]], [[1, true]]] : [[[0, true]], [[1, false]]] },
    { surf: { type: 'plane', o: [0, 0, 0], n: [0, 0, -1] }, same: true, loops: [[[0, false]]] },
    { surf: { type: 'plane', o: [0, 0, h], n: [0, 0, 1] }, same: true, loops: [[[1, true]]] },
  ];
  return { vertices: V, edges, faces: noTop ? faces.slice(0, 2) : faces, solids: [{ faces: noTop ? [0, 1] : [0, 1, 2], voids: [] }] };
}
function mulAdd(a, d, s) { return [a[0] + d[0] * s, a[1] + d[1] * s, a[2] + d[2] * s]; }
run('cylinder', cylinder(2, 5));
run('cylinder turned', cylinder(1.25, 0.75, { turn: 0.7 }));
run('cylinder side loops swapped', cylinder(2, 5, { flipSide: true }));
run('cylinder without a top', cylinder(2, 5, { noTop: true }));
{ const m = cylinder(2, 5); m.faces[0].same = false; run('cylinder side against its surface', m); }
{ const m = cylinder(2, 5); m.vertices[0] = [2, 0, 0]; m.edges.set(0, circ([0, 0, 0], [0, 1, 0], [-1, 0, 0], 2, 0, 0)); run('cylinder seam not at a vertex', m); }
{ const m = cylinder(2, 5); const e0 = m.edges.get(0); m.vertices.push([0, 2, 0]); m.edges.set(0, circ([0, 0, 0], [1, 0, 0], [0, 1, 0], 2, 2, 2, Math.PI / 2, Math.PI / 2 + TAU)); m.edges.set(1, circ([0, 0, 5], [1, 0, 0], [0, 1, 0], 2, 1, 1, 0, TAU)); run('cylinder circle starting off the seam', m); }
// half cylinder: two arcs bounding a patch (not wrapping)
{ const r = 2, h = 3; const V = [[r, 0, 0], [-r, 0, 0], [-r, 0, h], [r, 0, h]];
  const edges = new Map([[0, circ([0, 0, 0], [1, 0, 0], [0, 1, 0], r, 0, 1, 0, Math.PI)], [1, { kind: 'line', v0: 1, v1: 2, p: V[1], d: [0, 0, 1], len: h }], [2, circ([0, 0, h], [1, 0, 0], [0, 1, 0], r, 3, 2, 0, Math.PI)], [3, { kind: 'line', v0: 0, v1: 3, p: V[0], d: [0, 0, 1], len: h }]]);
  run('cylinder patch', { vertices: V, edges, faces: [{ surf: { type: 'cylinder', o: [0, 0, 0], d: [0, 0, 1], r }, same: true, loops: [[[0, true], [1, true], [2, false], [3, false]]] }], solids: [{ faces: [0], voids: [] }] }); }
// a spline on a cylinder: the top edge of a patch (the fitted pcurve)
{ const r = 2, h = 3; const pts = Array.from({ length: 9 }, (_, i) => { const u = i * Math.PI / 8; return [r * Math.cos(u), r * Math.sin(u), h + 0.2 * Math.sin(3 * u)]; });
  const cv = FIT.interpolate(pts, 3);
  const V = [[r, 0, 0], [-r, 0, 0], [-r, 0, h + 0.2 * Math.sin(3 * Math.PI)], [r, 0, h]];
  const edges = new Map([[0, circ([0, 0, 0], [1, 0, 0], [0, 1, 0], r, 0, 1, 0, Math.PI)], [1, { kind: 'line', v0: 1, v1: 2, p: V[1], d: [0, 0, 1], len: V[2][2] }], [2, { kind: 'spline', v0: 3, v1: 2, deg: cv.deg, cvs: cv.cvs, knots: cv.knots, w: null, t0: cv.knots[0], t1: cv.knots[cv.knots.length - 1] }], [3, { kind: 'line', v0: 0, v1: 3, p: V[0], d: [0, 0, 1], len: h }]]);
  run('cylinder patch with a spline edge', { vertices: V, edges, faces: [{ surf: { type: 'cylinder', o: [0, 0, 0], d: [0, 0, 1], r }, same: true, loops: [[[0, true], [1, true], [2, false], [3, false]]] }], solids: [{ faces: [0], voids: [] }] }); }
// a planar face bounded by lines, a spline (rational and not), an ellipse arc
{ const cv = { deg: 2, knots: [0, 0, 0, 1, 1, 1], cvs: [[4, 0, 0], [4, 3, 0], [0, 3, 0]], w: [1, 0.7071067811865476, 1] };
  for (const rat of [false, true]) {
    const c2 = rat ? cv : { ...cv, w: null };
    const V = [[0, 0, 0], [4, 0, 0], [0, 3, 0]];
    const edges = new Map([[0, { kind: 'line', v0: 0, v1: 1, p: V[0], d: [1, 0, 0], len: 4 }], [1, { kind: 'spline', v0: 1, v1: 2, deg: c2.deg, cvs: c2.cvs, knots: c2.knots, w: c2.w, t0: 0, t1: 1 }], [2, { kind: 'line', v0: 2, v1: 0, p: V[2], d: [0, -1, 0], len: 3 }]]);
    run('plane with a spline edge ' + (rat ? 'rational' : 'polynomial'), { vertices: V, edges, faces: [{ surf: { type: 'plane', o: [0, 0, 0], n: [0, 0, 1] }, same: true, loops: [[[0, true], [1, true], [2, true]]] }], solids: [{ faces: [0], voids: [] }] });
  }
  const V = [[3, 0, 0], [-3, 0, 0]];
  const edges = new Map([[0, { kind: 'ellipse', v0: 0, v1: 1, c: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], a: 3, b: 2, t0: 0, t1: Math.PI }], [1, { kind: 'line', v0: 1, v1: 0, p: V[1], d: [1, 0, 0], len: 6 }]]);
  run('plane with an ellipse arc', { vertices: V, edges, faces: [{ surf: { type: 'plane', o: [0, 0, 0], n: [0, 0, 1] }, same: true, loops: [[[0, true], [1, true]]] }], solids: [{ faces: [0], voids: [] }] });
  // the ellipse tilted out of the plane: no planar pcurve (fitted)
  const edges2 = new Map([[0, { kind: 'ellipse', v0: 0, v1: 1, c: [0, 0, 0], x: [1, 0, 0], y: [0, 0.8, 0.6], a: 3, b: 2, t0: 0, t1: Math.PI }], [1, { kind: 'line', v0: 1, v1: 0, p: V[1], d: [1, 0, 0], len: 6 }]]);
  run('plane with an ellipse arc out of its plane', { vertices: V, edges: edges2, faces: [{ surf: { type: 'plane', o: [0, 0, 0], n: [0, 0, 1] }, same: true, loops: [[[0, true], [1, true]]] }], solids: [{ faces: [0], voids: [] }] });
}

// cones
function cone(opts = {}) {
  const { frustum = false, flip = false, base = 3, h = 4, k = 0.75 } = opts; // apex at the origin, axis +z, radius k*z
  const r1 = k * h, r0 = frustum ? k * (h / 2) : 0;
  const V = [[r1, 0, h], ...(frustum ? [[r0, 0, h / 2]] : [])];
  const edges = new Map([[0, circ([0, 0, h], [1, 0, 0], [0, 1, 0], r1, 0, 0)]]);
  if (frustum) edges.set(1, circ([0, 0, h / 2], [1, 0, 0], [0, 1, 0], r0, 1, 1));
  const side = frustum ? [[[0, !flip]], [[1, flip]]] : [[[0, flip]]];
  const faces = [{ surf: { type: 'cone', o: [0, 0, 0], d: [0, 0, 1], k, h0: h / 2 }, same: true, loops: side }, { surf: { type: 'plane', o: [0, 0, h], n: [0, 0, 1] }, same: true, loops: [[[0, true]]] }];
  if (frustum) faces.push({ surf: { type: 'plane', o: [0, 0, h / 2], n: [0, 0, -1] }, same: true, loops: [[[1, false]]] });
  return { vertices: V, edges, faces, solids: [{ faces: faces.map((_, i) => i), voids: [] }] };
}
run('cone to its apex', cone());
run('cone to its apex, loop reversed', cone({ flip: true }));
run('cone frustum', cone({ frustum: true }));
run('cone frustum loops swapped', cone({ frustum: true, flip: true }));
{ const m = cone(); m.faces[0].spec; m.faces[0].surf.h0 = 0; run('cone with h0 0', m); }
{ const m = cone({ frustum: true }); m.faces[0].surf.h0 = -3; run('cone with a negative h0', m); }
// spheres
function sphere(r, kind) {
  if (kind === 'whole') return { vertices: [], edges: new Map(), faces: [{ surf: { type: 'sphere', o: [1, 2, 3], r }, same: true, loops: [] }], solids: [{ faces: [0], voids: [] }] };
  const z = kind === 'cap' ? r * 0.6 : 0;
  const rc = Math.sqrt(r * r - z * z);
  const V = [[rc, 0, z]];
  const edges = new Map([[0, circ([0, 0, z], [1, 0, 0], [0, 1, 0], rc, 0, 0)]]);
  const loops = kind === 'cap' ? [[[0, true]]] : kind === 'capflip' ? [[[0, false]]] : [[[0, true]]];
  return { vertices: V, edges, faces: [{ surf: { type: 'sphere', o: [0, 0, 0], r }, same: true, loops }, { surf: { type: 'plane', o: [0, 0, z], n: [0, 0, -1] }, same: true, loops: [[[0, false]]] }], solids: [{ faces: [0, 1], voids: [] }] };
}
for (const k of ['whole', 'cap', 'capflip', 'hemi']) run('sphere ' + k, sphere(2.5, k));
// two circles on a sphere (a zone)
{ const r = 3, za = -1, zb = 1.5; const ra = Math.sqrt(r * r - za * za), rb = Math.sqrt(r * r - zb * zb);
  const V = [[ra, 0, za], [rb, 0, zb]];
  const edges = new Map([[0, circ([0, 0, za], [1, 0, 0], [0, 1, 0], ra, 0, 0)], [1, circ([0, 0, zb], [1, 0, 0], [0, 1, 0], rb, 1, 1)]]);
  run('sphere zone', { vertices: V, edges, faces: [{ surf: { type: 'sphere', o: [0, 0, 0], r }, same: true, loops: [[[0, true]], [[1, false]]] }], solids: [{ faces: [0], voids: [] }] }); }
// a small sphere patch (an octant) bounded by three great-circle arcs
{ const r = 2; const V = [[r, 0, 0], [0, r, 0], [0, 0, r]];
  const edges = new Map([[0, circ([0, 0, 0], [1, 0, 0], [0, 1, 0], r, 0, 1, 0, Math.PI / 2)], [1, circ([0, 0, 0], [0, 1, 0], [0, 0, 1], r, 1, 2, 0, Math.PI / 2)], [2, circ([0, 0, 0], [0, 0, 1], [1, 0, 0], r, 2, 0, 0, Math.PI / 2)]]);
  run('sphere octant', { vertices: V, edges, faces: [{ surf: { type: 'sphere', o: [0, 0, 0], r }, same: true, loops: [[[0, true], [1, true], [2, true]]] }], solids: [{ faces: [0], voids: [] }] }); }
// torus
run('torus whole', { vertices: [], edges: new Map(), faces: [{ surf: { type: 'torus', o: [0, 0, 0], d: [0, 0, 1], R: 5, r: 1.5 }, same: true, loops: [] }], solids: [{ faces: [0], voids: [] }] });
{ const V = [[6.5, 0, 0]]; const edges = new Map([[0, circ([0, 0, 0], [1, 0, 0], [0, 1, 0], 6.5, 0, 0)]]);
  run('torus with a loop', { vertices: V, edges, faces: [{ surf: { type: 'torus', o: [0, 0, 0], d: [0, 0, 1], R: 5, r: 1.5 }, same: true, loops: [[[0, true]]] }], solids: [{ faces: [0], voids: [] }] }); }

// a box with a round hole: the hole's wall is a cylinder, the top face has a hole loop
{ const w = 8, d = 8, h = 4, r = 1.5, cx = 4, cy = 4;
  const m = box(w, d, h);
  const V = [...m.vertices, [cx + r, cy, 0], [cx + r, cy, h]];
  const ne = m.edges.size;
  m.edges.set(ne, circ([cx, cy, 0], [1, 0, 0], [0, 1, 0], r, 8, 8));
  m.edges.set(ne + 1, circ([cx, cy, h], [1, 0, 0], [0, 1, 0], r, 9, 9));
  m.faces[0].loops.push([[ne, true]]); // the bottom face: the hole loop runs clockwise about the outward normal -z, i.e. counter-clockwise seen from above
  m.faces[1].loops.push([[ne + 1, false]]);
  m.faces.push({ surf: { type: 'cylinder', o: [cx, cy, 0], d: [0, 0, 1], r }, same: false, loops: [[[ne, true]], [[ne + 1, false]]] });
  m.vertices = V; m.solids[0].faces.push(6);
  run('box with a round hole', m);
  const m2 = { ...m, faces: m.faces.map((f, i) => (i === 6 ? { ...f, same: true } : f)) };
  run('box with a round hole, wall same', m2);
}
// two outer loops in one plane (two patches): the writer splits the face
{ const a = box(2, 2, 1), b = box(2, 2, 1, [5, 0, 0]); const nv = a.vertices.length, ne = a.edges.size;
  const m = { vertices: [...a.vertices, ...b.vertices], edges: new Map([...a.edges, ...[...b.edges].map(([i, e]) => [i + ne, { ...e, v0: e.v0 + nv, v1: e.v1 + nv }])]), faces: [a.faces[1], b.faces[1]], solids: [] };
  const merged = { surf: a.faces[1].surf, same: true, loops: [a.faces[1].loops[0], b.faces[1].loops[0].map(([e, f]) => [e + ne, f])] };
  run('one plane, two outer loops', { ...m, faces: [merged], solids: [{ faces: [0], voids: [] }] }); }

// hostile
const base = box(1, 1, 1);
run('no solids', { ...base, solids: [] });
run('no model solids key', { ...base, solids: undefined });
{ const m = box(1, 1, 1); m.edges.set(3, null); run('unreadable edge', m); }
{ const m = box(1, 1, 1); m.edges.set(3, { ...m.edges.get(3), kind: 'parabola' }); run('edge kind parabola', m); }
{ const m = box(1, 1, 1); m.faces[0].loops[0][0] = [99, true]; run('missing face edge', m); }
{ const m = box(1, 1, 1); m.vertices[0] = [NaN, 0, 0]; run('vertex NaN', m); }
{ const m = box(1, 1, 1); m.faces[1].surf.o = [Infinity, 0, 0]; run('plane origin infinite', m); }
{ const m = box(1, 1, 1); m.faces[1].surf.type = 'blob'; run('unknown surface', m); }
{ const m = box(1, 1, 1); m.faces[1].loops = []; run('plane without loops', m); }
{ const m = box(1, 1, 1); m.faces[1].loops = [[]]; run('plane with an empty loop', m); }
{ const m = box(1, 1, 1); m.solids = [{ faces: [0, 1, 2, 3, 4, 5, 6], voids: [] }]; run('solid names a face that is not there', m); }
{ const m = cylinder(2, 5); m.edges.get(0).t1 = undefined; run('edge without t1', m); }
{ const m = cylinder(0, 5); run('cylinder of radius 0', m); }
{ const m = cylinder(2, 0); run('cylinder of height 0', m); }
{ const m = cylinder(2, 5); m.faces[0].surf.d = [0, 0, 0]; run('cylinder with a zero axis', m); }

// modelFromTopo
const topos = [];
{ // a box as the Exact Solids kernel builds it
  const m = box(3, 2, 1);
  const edges = [...m.edges.values()].map((e) => ({ v: [e.v0, e.v1], t: [0, e.len], c: { kind: 'line', p: e.p, d: e.d } }));
  const faces = m.faces.map((f) => ({ s: { kind: 'plane', o: f.surf.o, n: f.surf.n }, out: 1, loops: f.loops.map((l) => l.map(([e, fw]) => (fw ? e + 1 : -(e + 1)))) }));
  topos.push({ name: 'box topology', topo: { vertices: m.vertices, edges, faces } });
  topos.push({ name: 'box topology, one face inward', topo: { vertices: m.vertices, edges, faces: faces.map((f, i) => (i === 2 ? { ...f, out: -1 } : f)) } });
}
{ const r = 2, h = 5;
  const edges = [{ v: [0, 0], t: [0, TAU], c: { kind: 'circle', c: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], a: r } }, { v: [1, 1], t: [0.5, 0.5], c: { kind: 'circle', c: [0, 0, h], x: [1, 0, 0], y: [0, 2, 0], a: r } }, { v: [0, 1], t: [0, h], c: { kind: 'line', p: [r, 0, 0], d: [0, 0, 2] } }];
  const faces = [{ s: { kind: 'cylinder', o: [0, 0, 0], z: [0, 0, 2], r }, out: 1, loops: [[1], [-2]] }, { s: { kind: 'plane', o: [0, 0, 0], n: [0, 0, -3] }, out: 1, loops: [[-1]] }];
  topos.push({ name: 'cylinder topology', topo: { vertices: [[r, 0, 0], [r, 0, h]], edges, faces } });
  const cone = { kind: 'cone', o: [0, 0, 0], z: [0, 0, 1], a: 0.4 };
  topos.push({ name: 'cone topology', topo: { vertices: [[r, 0, 0], [r, 0, h]], edges, faces: [{ s: cone, out: 1, loops: [[1], [-2]] }] } });
  topos.push({ name: 'cone topology, axis away', topo: { vertices: [[r, 0, 0], [r, 0, h]], edges, faces: [{ s: { ...cone, z: [0, 0, -1] }, out: 1, loops: [[1], [-2]] }] } });
  topos.push({ name: 'cone topology, no loops', topo: { vertices: [], edges, faces: [{ s: cone, out: 1, loops: [] }] } });
  topos.push({ name: 'sphere and torus topology', topo: { vertices: [], edges: [], faces: [{ s: { kind: 'sphere', o: [0, 0, 0], r: 3 }, out: 1, loops: [] }, { s: { kind: 'torus', o: [0, 0, 0], z: [0, 0, 1], R: 5, r: 1 }, out: 1, loops: [] }] } });
  topos.push({ name: 'two shells', topo: { vertices: [[r, 0, 0], [r, 0, h]], edges: edges.slice(0, 1), faces: [{ s: { kind: 'plane', o: [0, 0, 0], n: [0, 0, 1] }, out: 1, loops: [[1]] }, { s: { kind: 'plane', o: [0, 0, 0], n: [0, 0, 1] }, out: 1, loops: [[-1]] }, { s: { kind: 'sphere', o: [0, 0, 0], r: 3 }, out: 1, loops: [] }] } });
}
topos.push({ name: 'a spline edge', topo: { vertices: [[0, 0, 0], [1, 0, 0]], edges: [{ v: [0, 1], t: [0, 1], c: { kind: 'spline' } }], faces: [] } });
topos.push({ name: 'a ruled surface', topo: { vertices: [], edges: [], faces: [{ s: { kind: 'ruled' }, out: 1, loops: [] }] } });
topos.push({ name: 'not a topology', topo: { vertices: [] } });
topos.push({ name: 'null', topo: null });
topos.push({ name: 'empty', topo: { vertices: [], edges: [], faces: [] } });
for (const { name, topo } of topos) {
  let model, out;
  try { model = T.modelFromTopo(topo); out = { ok: jsonModel(model) }; } catch (e) { out = { error: e.code ?? String(e.message), detail: e.detail ?? null }; }
  let written = null;
  if (model) { try { const r = W.writeBrep(model); written = { ok: { text: r.text, counts: r.counts, notes: r.notes } }; } catch (e) { written = { error: e.code ?? String(e.message), detail: e.detail ?? null }; } }
  cases.push({ name, kind: 'topo', topo, out: JSON.parse(JSON.stringify(out)), written: written ? JSON.parse(JSON.stringify(written)) : null });
}
writeFileSync(outArg, JSON.stringify({ app: 'partcraft-0.17.0', cases }));
const errs = cases.filter((c) => c.out.error || c.out.ok === undefined).length;
console.log('ok', cases.length, 'cases,', errs, 'errors');
for (const c of cases) if (c.kind === 'write') console.log(c.name.padEnd(48), c.out.error ? 'ERR ' + c.out.error + ' ' + (c.out.detail ?? '') : JSON.stringify(c.out.ok.counts) + ' ' + JSON.stringify(c.out.ok.notes));

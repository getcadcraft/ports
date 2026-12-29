// Node oracle for corner-cut.js and hole-far.js (0.17.0): the corner finder, shape and tool; the far side of a hole and its ray test.
//   node tests/corner_far_oracle.mjs <partcraft-0.17.0>/app > tests/data/corner_far_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const CC = await import(url('corner-cut.js'));
const HF = await import(url('hole-far.js'));

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn, name) => cases.push({ op, name, args: J(args), out: run(() => fn(J(args))) });

// a box [0,a]x[0,b]x[0,c]: six named planes, twelve line edges, the mesh with each triangle's face
const box = (a = 10, b = 8, c = 6, mesh = true) => {
  const P = [[0, 0, 0], [a, 0, 0], [a, b, 0], [0, b, 0], [0, 0, c], [a, 0, c], [a, b, c], [0, b, c]];
  const F = [['x0', [-1, 0, 0], [0, 3, 7, 4]], ['x1', [1, 0, 0], [1, 2, 6, 5]], ['y0', [0, -1, 0], [0, 1, 5, 4]], ['y1', [0, 1, 0], [3, 2, 6, 7]], ['z0', [0, 0, -1], [0, 1, 2, 3]], ['z1', [0, 0, 1], [4, 5, 6, 7]]];
  const faces = F.map(([name, n]) => ({ name, type: 'plane', n }));
  const E = [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6], [6, 7], [7, 4], [0, 4], [1, 5], [2, 6], [3, 7]];
  const on = (fi, i) => F[fi][2].includes(i);
  const edges = E.map(([i, j]) => { const fs = F.map(([n], fi) => [n, fi]).filter(([, fi]) => on(fi, i) && on(fi, j)).map(([n]) => n).sort(); return { faces: fs, key: fs.join('|'), type: 'line', a: P[i], b: P[j] }; });
  const positions = P.flat(), indices = [], triFace = [];
  F.forEach(([, , q], fi) => { indices.push(q[0], q[1], q[2], q[0], q[2], q[3]); triFace.push(fi, fi); });
  return { faces, edges, ...(mesh ? { mesh: { positions, indices, triFace } } : {}) };
};
const viewOf = (body) => ({ faces: body.faces, edges: body.edges, ...(body.mesh ? { mesh: { positions: body.mesh.positions, indices: body.mesh.indices }, triFace: body.mesh.triFace } : {}) });
const pointsOf = (body) => CC.cornerPoints(body.edges);
const slim = (pts) => pts.map((v) => ({ p: v.p, ends: v.ends.map((x) => ({ ei: x.ei, other: x.other })) }));

const B = box();
K('points', { body: B }, (a) => slim(pointsOf(a.body)), 'box');
K('points', { body: box(1000, 1000, 1000) }, (a) => slim(pointsOf(a.body)), 'big box (tolerance scales)');
for (const at of [0, 3, 5, 7]) K('shape', { body: B, at }, (a) => CC.cornerShape(viewOf(a.body), pointsOf(a.body)[a.at]), `box corner ${at} with mesh`);
const Bn = box(10, 8, 6, false);
K('shape', { body: Bn, at: 2 }, (a) => CC.cornerShape(viewOf(a.body), pointsOf(a.body)[a.at]), 'box corner without mesh');
{ const c = JSON.parse(JSON.stringify(B)); c.edges[0].type = 'arc'; K('shape', { body: c, at: 0 }, (a) => CC.cornerShape(viewOf(a.body), pointsOf(a.body)[a.at]), 'curved edge'); }
{ const c = JSON.parse(JSON.stringify(B)); c.faces[0].type = 'cylinder'; K('shape', { body: c, at: 0 }, (a) => CC.cornerShape(viewOf(a.body), pointsOf(a.body)[a.at]), 'curved face'); }
{ const c = JSON.parse(JSON.stringify(B)); c.edges.push({ faces: ['x0', 'y0'], key: 'x0|y0', type: 'line', a: [0, 0, 0], b: [-3, -3, -3] }); K('shape', { body: c, at: 0 }, (a) => CC.cornerShape(viewOf(a.body), pointsOf(a.body)[a.at]), 'four edges'); }
{ const c = JSON.parse(JSON.stringify(B)); c.faces.forEach((f) => { f.n = f.n.map((x) => -x); }); K('shape', { body: c, at: 0 }, (a) => CC.cornerShape(viewOf(a.body), pointsOf(a.body)[a.at]), 'normals turned (concave)'); }
{ const c = JSON.parse(JSON.stringify(B)); c.faces[2].n = [0, 1, 0]; K('shape', { body: c, at: 0 }, (a) => CC.cornerShape(viewOf(a.body), pointsOf(a.body)[a.at]), 'one face turned'); }
{ const c = JSON.parse(JSON.stringify(B)); c.mesh.triFace = c.mesh.triFace.map(() => 0); K('shape', { body: c, at: 0 }, (a) => CC.cornerShape(viewOf(a.body), pointsOf(a.body)[a.at]), 'mesh without the faces'); }
K('into', { body: B, fi: 4, at: [0, 0, 0], d: [1, 0, 0], L: 10 }, (a) => CC.into({ mesh: { positions: a.body.mesh.positions, indices: a.body.mesh.indices }, triFace: a.body.mesh.triFace }, a.fi, a.body.faces[a.fi].n, a.at, a.d, a.L), 'floor along x');
K('into', { body: B, fi: 2, at: [0, 0, 0], d: [0, 0, 1], L: 6 }, (a) => CC.into({ mesh: { positions: a.body.mesh.positions, indices: a.body.mesh.indices }, triFace: a.body.mesh.triFace }, a.fi, a.body.faces[a.fi].n, a.at, a.d, a.L), 'front along z');
K('into', { body: B, fi: 4, at: [3, 3, 0], d: [1, 0, 0], L: 10 }, (a) => CC.into({ mesh: { positions: a.body.mesh.positions, indices: a.body.mesh.indices }, triFace: a.body.mesh.triFace }, a.fi, a.body.faces[a.fi].n, a.at, a.d, a.L), 'off every edge');
K('near', { body: B, p: [10, 8, 6], tol: 1e-4 }, (a) => { const v = CC.cornerNear(pointsOf(a.body), a.p, a.tol); return v ? slim([v])[0] : null; }, 'near hit');
K('near', { body: B, p: [10.1, 8, 6], tol: 1e-4 }, (a) => { const v = CC.cornerNear(pointsOf(a.body), a.p, a.tol); return v ? slim([v])[0] : null; }, 'near miss');
K('near', { body: B, p: [10.1, 8, 6], tol: 0.5 }, (a) => { const v = CC.cornerNear(pointsOf(a.body), a.p, a.tol); return v ? slim([v])[0] : null; }, 'near wide');
K('ref', { body: B, at: 6 }, (a) => CC.cornerRef(pointsOf(a.body)[a.at]), 'ref');
{ const c = box(10.123456789, 8, 6); K('ref', { body: c, at: 1 }, (a) => CC.cornerRef(pointsOf(a.body)[a.at]), 'ref rounds to 6 places'); }
K('find', { body: B, ref: { faces: ['z1', 'x1', 'y1'], at: [10, 8, 6] } }, (a) => { const v = CC.findCornerPoint(pointsOf(a.body), a.ref); return v ? slim([v])[0] : null; }, 'find by faces');
K('find', { body: B, ref: { faces: ['z1', 'x1', 'y1'] } }, (a) => { const v = CC.findCornerPoint(pointsOf(a.body), a.ref); return v ? slim([v])[0] : null; }, 'find without a position');
K('find', { body: B, ref: { faces: ['z1', 'x1', 'q'], at: [10, 8, 6] } }, (a) => { const v = CC.findCornerPoint(pointsOf(a.body), a.ref); return v ? slim([v])[0] : null; }, 'find gone');
{ const c = JSON.parse(JSON.stringify(B)); c.edges.push({ faces: ['x1', 'q'], key: 'q|x1', type: 'line', a: [10, 8, 6], b: [12, 9, 9] }); K('find', { body: c, ref: { faces: ['z1', 'x1', 'y1'], at: [10, 8, 6] } }, (a) => { const v = CC.findCornerPoint(pointsOf(a.body), a.ref); return v ? { n: v.ends.length, p: v.p } : null; }, 'find where more faces meet'); }
K('dist', { f: { d: 2 } }, (a) => CC.cornerDistances(a.f), 'one distance');
K('dist', { f: { d: 2, three: true, d2: 3, d3: 4 } }, (a) => CC.cornerDistances(a.f), 'three distances');
K('dist', { f: { d: 2, three: true } }, (a) => CC.cornerDistances(a.f), 'three, missing');
for (const [at, dist] of [[6, [2, 2, 2]], [0, [1, 2, 3]], [3, [0.5, 0.25, 4]]]) K('tool', { body: B, at, dist }, (a) => { const c = CC.cornerShape(viewOf(a.body), pointsOf(a.body)[a.at]); return CC.cornerTool(c, a.dist); }, `tool ${at}`);

// ---- hole-far.js
K('sink', { D: 12, d: 6, angle: 90 }, (a) => HF.sinkDepth(a.D, a.d, a.angle), 'sink 90');
K('sink', { D: 12, d: 6, angle: 82 }, (a) => HF.sinkDepth(a.D, a.d, a.angle), 'sink 82');
K('sink', { D: 5, d: 6, angle: 90 }, (a) => HF.sinkDepth(a.D, a.d, a.angle), 'sink narrower');
for (const f of [{ far: 'cbore', kind: 'plain' }, { far: 'csink', kind: 'cbore' }, { far: 'csink', kind: 'tapped' }, { far: 'none' }, {}, { far: 'cbore', kind: 'tapped' }]) K('applies', { f }, (a) => HF.farApplies(a.f), 'applies ' + JSON.stringify(f));
K('uses', { part: { features: [{ type: 'hole', far: 'cbore' }] } }, (a) => HF.usesFarSide(a.part), 'uses yes');
K('uses', { part: { features: [{ type: 'extrude', far: 'cbore' }, { type: 'hole' }] } }, (a) => HF.usesFarSide(a.part), 'uses no');
const rd = (f) => { const g = {}; const bad = []; try { HF.readFar(f, g, (ok, key) => { if (!ok) throw new Error(key); }); } catch (e) { return { err: e.message }; } return g; };
for (const f of [{ far: 'cbore' }, { far: 'cbore', farD: 9, farDepth: 3 }, { far: 'csink' }, { far: 'csink', farD: 10, farAngle: 82 }, { far: 'csink', farAngle: 60 }, { far: 'ring' }, { far: 'cbore', farD: 0 }, { far: 'cbore', farD: 'x' }, { far: 'cbore', farDepth: 2e6 }, { far: 'cbore', farD: null }, { farD: 4 }, {}, { far: 'none' }, { far: 'csink', farAngle: null, farD: null }]) K('read', { f }, (a) => rd(a.f), 'read ' + JSON.stringify(f));
for (const [f, kind] of [[{ d: 6, cboreD: 10, cboreDepth: 3 }, 'cbore'], [{ d: 6, cboreD: 5 }, 'cbore'], [{ d: 6, farD: 8, cboreD: 10 }, 'cbore'], [{ d: 6, farDepth: 2, farD: 9, farAngle: 82 }, 'cbore'], [{ d: 6, csinkD: 12, csinkAngle: 82 }, 'csink'], [{ d: 6 }, 'csink'], [{ d: 6, farAngle: 90, farDepth: 3 }, 'csink'], [{ d: 6.12345, far: 'cbore', farD: 9, farDepth: 3, farAngle: 82 }, 'none'], [{ d: 6.12345 }, 'cbore'], [{ d: 6, cboreDepth: -2, cboreD: 9 }, 'cbore']]) K('set', { f, kind }, (a) => HF.setFar(a.f, a.kind), `set ${kind} ${JSON.stringify(f)}`);

// a box body mesh wound outward (manifold gives vertProperties + triVerts), moved and cut for the ray test
const shape = (P, quads) => { const tv = []; for (const q of quads) tv.push(q[0], q[1], q[2], q[0], q[2], q[3]); return { vertProperties: P.flat().map((x) => Math.fround(x)), numProp: 3, triVerts: tv }; };
const solid = (a, b, c) => shape([[0, 0, 0], [a, 0, 0], [a, b, 0], [0, b, 0], [0, 0, c], [a, 0, c], [a, b, c], [0, b, c]], [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [3, 7, 6, 2], [0, 4, 7, 3], [1, 2, 6, 5]]);
const SOL = solid(20, 20, 10);
const EX = [1, 0, 0], EY = [0, 1, 0], DIN = [0, 0, 1];
const exit = (a) => HF.farExit(a.mesh, a.o, a.ex, a.ey, a.din, a.radii, a.box ?? null);
K('exit', { mesh: SOL, o: [10, 10, -5], ex: EX, ey: EY, din: DIN, radii: [2, 3], box: 10 }, exit, 'through the middle');
K('exit', { mesh: SOL, o: [10, 10, -5], ex: EX, ey: EY, din: DIN, radii: [2, 3] }, exit, 'no box');
K('exit', { mesh: SOL, o: [10, 10, -5], ex: EX, ey: EY, din: DIN, radii: [2, 3], box: 10.0000001 }, exit, 'box snaps');
K('exit', { mesh: SOL, o: [1, 10, -5], ex: EX, ey: EY, din: DIN, radii: [2, 3], box: 10 }, exit, 'circle runs off the part');
K('exit', { mesh: SOL, o: [50, 50, -5], ex: EX, ey: EY, din: DIN, radii: [2, 3], box: 10 }, exit, 'nothing there');
K('exit', { mesh: SOL, o: [10, 10, 15], ex: EX, ey: EY, din: [0, 0, -1], radii: [2], box: 15 }, (a) => HF.farExit(a.mesh, a.o, [0, 1, 0], [1, 0, 0], a.din, a.radii, a.box), 'from above');
// a sloped top: z = 10 + x/10 (a wedge), so the circle's exits differ from the axis'
const WEDGE = shape([[0, 0, 0], [20, 0, 0], [20, 20, 0], [0, 20, 0], [0, 0, 10], [20, 0, 12], [20, 20, 12], [0, 20, 10]], [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [3, 7, 6, 2], [0, 4, 7, 3], [1, 2, 6, 5]]);
K('exit', { mesh: WEDGE, o: [10, 10, -5], ex: EX, ey: EY, din: DIN, radii: [2, 3], box: 12 }, exit, 'sloped top');
K('exit', { mesh: WEDGE, o: [10, 10, -5], ex: EX, ey: EY, din: DIN, radii: [5], box: 12 }, exit, 'sloped top wide');
// a plate with a hole through it: the axis meets nothing, the circle round it does
const RING4 = [[0, 0], [20, 0], [20, 20], [0, 20]];
const plateHole = () => {
  const P = [], tv = [], h = 3, z0 = 0, z1 = 5, cx = 10, cy = 10, n = 16;
  const outer = RING4.map(([x, y]) => [x, y]);
  // outer box
  const A = (x, y, z) => { P.push([x, y, z]); return P.length - 1; };
  const o0 = outer.map(([x, y]) => A(x, y, z0)), o1 = outer.map(([x, y]) => A(x, y, z1));
  const i0 = [], i1 = [];
  for (let k = 0; k < n; k++) { const a = 2 * Math.PI * k / n; i0.push(A(cx + h * Math.cos(a), cy + h * Math.sin(a), z0)); i1.push(A(cx + h * Math.cos(a), cy + h * Math.sin(a), z1)); }
  const quad = (a, b, c, d) => tv.push(a, b, c, a, c, d);
  for (let k = 0; k < 4; k++) { const k2 = (k + 1) % 4; quad(o0[k], o1[k], o1[k2], o0[k2]); }
  // top and bottom: fan from each outer corner to the hole ring (a thin annulus-ish fan, closed by pairing)
  const tri = (a, b, c) => tv.push(a, b, c);
  // bottom (normal -z): outer ring to inner ring, quads joined at the nearest ring points
  const link = (O, I, up) => {
    const ring = [];
    for (let k = 0; k < n; k++) ring.push(k);
    // assign each ring point to the nearest corner by angle quadrant
    const corner = (k) => Math.floor(((k + n / 8) % n) / (n / 4)) % 4;
    for (let k = 0; k < n; k++) { const k2 = (k + 1) % n, c1 = corner(k), c2 = corner(k2); if (c1 === c2) up ? tri(O[c1], I[k], I[k2]) : tri(O[c1], I[k2], I[k]); else { const m = [O[c1], O[c2]]; up ? (tri(O[c1], I[k], I[k2]), tri(O[c1], I[k2], O[c2])) : (tri(O[c1], I[k2], I[k]), tri(O[c1], O[c2], I[k2])); } }
    for (let c = 0; c < 4; c++) { const c2 = (c + 1) % 4; const ks = []; for (let k = 0; k < n; k++) if (corner(k) === c) ks.push(k); }
  };
  link(o0, i0, false); link(o1, i1, true);
  // the corner gaps between neighbouring outer corners are closed by triangles from the ring points where the quadrant changes
  for (let k = 0; k < n; k++) { const k2 = (k + 1) % n; tri(i0[k], i1[k], i1[k2]); tri(i0[k], i1[k2], i0[k2]); }
  return { vertProperties: P.flat().map((x) => Math.fround(x)), numProp: 3, triVerts: tv };
};
K('exit', { mesh: plateHole(), o: [10, 10, -5], ex: EX, ey: EY, din: DIN, radii: [2, 4], box: 5 }, exit, 'plate with a hole (not closed: the hits still count)');
// three properties and extra columns (numProp 5)
{ const m = JSON.parse(JSON.stringify(SOL)); const vp = []; for (let i = 0; i < m.vertProperties.length; i += 3) vp.push(m.vertProperties[i], m.vertProperties[i + 1], m.vertProperties[i + 2], 7, 9); K('exit', { mesh: { vertProperties: vp, numProp: 5, triVerts: m.triVerts }, o: [10, 10, -5], ex: EX, ey: EY, din: DIN, radii: [2], box: 10 }, exit, 'five properties'); }
K('exit', { mesh: SOL, o: [10, 10, -5], ex: EX, ey: EY, din: DIN, radii: [0] }, exit, 'zero radius');
// rayHits through the returned function
K('hits', { mesh: SOL, o: [10, 10, -5], uv: [[0, 0], [30, 0], [-9.999, 9.999]], R: 4 }, (a) => { const f = HF.rayHits(a.mesh, a.o, EX, EY, DIN, a.R); return a.uv.map(([u, v]) => f(u, v)); }, 'rayHits');

process.stdout.write(JSON.stringify({ cases }));

// Node oracle for mesh-solid.js (0.17.0): meshFacts, the feature reading (readFeatures with planesOf / frameOf / cylindersOf), planeRef, faceText.
//   node tests/oracle_js/mesh_solid.mjs <partcraft-0.17.0>/app > tests/data/mesh_solid_oracle.json
// The module keeps its readers private: a copy with an export line added is written to the temp folder and imported (it imports nothing).
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';
import os from 'node:os';
const appDir = path.resolve(process.argv[2] || '.');
const src = fs.readFileSync(path.join(appDir, 'mesh-solid.js'), 'utf8') + '\nexport { readFeatures, cylindersOf, planeRef, frameOf, planesOf };\n';
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'ms-'));
fs.writeFileSync(path.join(tmp, 'mesh-solid-x.mjs'), src);
const M = await import(pathToFileURL(path.join(tmp, 'mesh-solid-x.mjs')).href);
fs.rmSync(tmp, { recursive: true, force: true });
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));

// ---- a tiny mesh builder: triangles as [a, b, c] points, a turn about Y then about X applied at the end
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
function turn(p, ay, ax) {
  const cy = Math.cos(ay), sy = Math.sin(ay), cx = Math.cos(ax), sx = Math.sin(ax);
  let [x, y, z] = p; [x, z] = [cy * x + sy * z, -sy * x + cy * z]; [y, z] = [cx * y - sx * z, sx * y + cx * z]; return [x, y, z];
}
// a quad (a b c d, counter-clockwise seen from the side the normal looks to)
const quad = (a, b, c, d) => [[a, b, c], [a, c, d]];
function boxTris(lo, hi, drop = []) {
  const [x0, y0, z0] = lo, [x1, y1, z1] = hi, out = [];
  const faces = { '2-': [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]], '2+': [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
    '0-': [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], '0+': [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
    '1-': [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], '1+': [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]] };
  for (const [k, q] of Object.entries(faces)) if (!drop.includes(k)) out.push(...quad(...q));
  return out;
}
// a cylinder wall about axis k (0 x, 1 y, 2 z) through c, from z0 to z1 along it; outward = normals away from the axis; span in degrees from angle 0
function wall(k, c, r, z0, z1, outward, span = 360, n = 16) {
  const [i, j] = [[1, 2], [2, 0], [0, 1]][k], out = [];
  const pt = (a, z) => { const p = c.slice(); p[i] += r * Math.cos(a); p[j] += r * Math.sin(a); p[k] = c[k] + z; return p; };
  for (let s = 0; s < n; s++) {
    const a0 = span * Math.PI / 180 * s / n, a1 = span * Math.PI / 180 * (s + 1) / n;
    const q = [pt(a0, z0), pt(a1, z0), pt(a1, z1), pt(a0, z1)];
    out.push(...(outward ? quad(q[0], q[1], q[2], q[3]) : quad(q[0], q[3], q[2], q[1])));
  }
  return out;
}
// a flat disk about axis k at height z, looking toward +k (up = true) or -k
function disk(k, c, r, z, up, n = 16) {
  const [i, j] = [[1, 2], [2, 0], [0, 1]][k], out = [], mid = c.slice(); mid[k] = z;
  const pt = (a) => { const p = mid.slice(); p[i] += r * Math.cos(a); p[j] += r * Math.sin(a); return p; };
  for (let s = 0; s < n; s++) { const a0 = 2 * Math.PI * s / n, a1 = 2 * Math.PI * (s + 1) / n; out.push(up ? [mid, pt(a0), pt(a1)] : [mid, pt(a1), pt(a0)]); }
  return out;
}
// the sign of the winding normal along k, to check the builders: (the quad order above gives +i x +j = +k for disk up)
const mesh = (tris, ay = 0, ax = 0, jitter = 0) => {
  const positions = [], indices = []; let seed = 7;
  const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648 - 0.5; };
  for (const t of tris) for (const p of t) { const q = turn(p, ay, ax); indices.push(positions.length / 3); positions.push(q[0] + jitter * rnd(), q[1] + jitter * rnd(), q[2] + jitter * rnd()); }
  return { positions, indices };
};
const planeP = (n, o, ay, ax) => ({ kind: 'plane', area: 1, model: { n: turn(n, ay, ax), o: turn(o, ay, ax) } });
function boxPlanes(lo, hi, ay = 0, ax = 0) {
  const A = (x, y) => (x * y);
  const [dx, dy, dz] = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
  return [
    { ...planeP([1, 0, 0], [hi[0], lo[1], lo[2]], ay, ax), area: dy * dz }, { ...planeP([-1, 0, 0], lo, ay, ax), area: dy * dz },
    { ...planeP([0, 1, 0], [lo[0], hi[1], lo[2]], ay, ax), area: dx * dz }, { ...planeP([0, -1, 0], lo, ay, ax), area: dx * dz },
    { ...planeP([0, 0, 1], [lo[0], lo[1], hi[2]], ay, ax), area: dx * dy }, { ...planeP([0, 0, -1], lo, ay, ax), area: dx * dy }];
}
const cylP = (k, c, r, z0, z1, ay = 0, ax = 0, span = 360, area = null) => {
  const a = [0, 0, 0]; a[k] = 1;
  return { kind: 'cylinder', area: area ?? (2 * Math.PI * r * (z1 - z0) * span / 360), model: { a: turn(a, ay, ax), c: turn(c, ay, ax), z0, z1, r, spanDeg: span } };
};

const cases = [];
function add(name, tris, patches, tol, ay = 0, ax = 0, jitter = 0) {
  const m = mesh(tris, ay, ax, jitter), F = M.meshFacts(m);
  let r;
  try { r = { ok: jn(M.readFeatures(F, patches, tol)) }; } catch (e) { r = { why: e.why ?? null, err: e.why ? null : String(e.message) }; }
  cases.push({ name, positions: m.positions, indices: m.indices, patches: jn(patches), tol, out: r });
}
const lo = [-20, 0, -15], hi = [20, 30, 15];
for (const [ay, ax, jit] of [[0, 0, 0], [0.5, 0.3, 0], [1.2, -0.4, 1e-4], [Math.PI / 2, 0, 0], [0.05, 0.02, 1e-3]]) {
  const tag = ` ay=${ay} ax=${ax} j=${jit}`, T = (t) => t, P = (x, y, z) => [x, y, z];
  add('box' + tag, boxTris(lo, hi), boxPlanes(lo, hi, ay, ax), 0.01, ay, ax, jit);
  // through hole along y
  const hy = [5, 0, 3];
  add('through hole' + tag, [...boxTris(lo, hi), ...wall(1, hy, 4, 0, 30, false)], [...boxPlanes(lo, hi, ay, ax), cylP(1, hy, 4, 0, 30, ay, ax)], 0.01, ay, ax, jit);
  // blind hole from the top (+y face), floor looking up
  add('blind hole' + tag, [...boxTris(lo, hi), ...wall(1, [5, 30, 3], 4, -12, 0, false), ...disk(1, [5, 30, 3], 4, 18, true)], [...boxPlanes(lo, hi, ay, ax), cylP(1, [5, 30, 3], 4, -12, 0, ay, ax)], 0.01, ay, ax, jit);
  // boss on the +x face
  add('boss' + tag, [...boxTris(lo, hi), ...wall(0, [20, 10, 0], 5, 0, 8, true), ...disk(0, [20, 10, 0], 5, 28, true)], [...boxPlanes(lo, hi, ay, ax), cylP(0, [20, 10, 0], 5, 0, 8, ay, ax)], 0.01, ay, ax, jit);
  // a quarter round on the edge along z at x = +20, y = +30
  add('round' + tag, [...boxTris(lo, hi), ...wall(2, [17, 27, 0], 3, -15, 15, true, 90, 12)], [...boxPlanes(lo, hi, ay, ax), cylP(2, [17, 27, 0], 3, -15, 15, ay, ax, 90)], 0.01, ay, ax, jit);
  // round bar along y
  add('bar' + tag, [...wall(1, [2, 0, 1], 9, 0, 40, true), ...disk(1, [2, 0, 1], 9, 0, false), ...disk(1, [2, 0, 1], 9, 40, true)], [cylP(1, [2, 0, 1], 9, 0, 40, ay, ax), planeP([0, -1, 0], [2, 0, 1], ay, ax), planeP([0, 1, 0], [2, 40, 1], ay, ax)], 0.01, ay, ax, jit);
  // bar with a through hole
  add('bar hole' + tag, [...wall(1, [0, 0, 0], 9, 0, 40, true), ...disk(1, [0, 0, 0], 9, 0, false), ...disk(1, [0, 0, 0], 9, 40, true), ...wall(1, [0, 0, 0], 3, 0, 40, false)], [cylP(1, [0, 0, 0], 9, 0, 40, ay, ax), cylP(1, [0, 0, 0], 3, 0, 40, ay, ax)], 0.01, ay, ax, jit);
}
const a0 = [], ay = 0;
// refusals and corner cases
add('no patches', boxTris(lo, hi), [], 0.01);
add('parallel planes only', boxTris(lo, hi), boxPlanes(lo, hi).filter((p) => p.model.n[0] !== 0), 0.01);
add('one plane', boxTris(lo, hi), boxPlanes(lo, hi).slice(0, 1), 0.01);
add('missing face (open box)', boxTris(lo, hi, ['1-']), boxPlanes(lo, hi).filter((_, i) => i !== 3), 0.01);
add('step', [...boxTris(lo, hi), ...boxTris([-20, 29, -15], [20, 29.9, 15], ['1-'])], [...boxPlanes(lo, hi), ...boxPlanes([-20, 29, -15], [20, 29.9, 15]).slice(2, 3)], 0.01);
add('tilted hole', [...boxTris(lo, hi), ...wall(1, [0, 0, 0], 4, 0, 30, false)], [...boxPlanes(lo, hi), { ...cylP(1, [0, 0, 0], 4, 0, 30), model: { a: [0, Math.cos(0.5), Math.sin(0.5)], c: [0, 0, 0], z0: 0, z1: 30, r: 4, spanDeg: 360 } }], 0.01);
add('hole not on a face', [...boxTris(lo, hi), ...wall(1, [0, 0, 0], 4, 5, 20, false)], [...boxPlanes(lo, hi), cylP(1, [0, 0, 0], 4, 5, 20)], 0.01);
add('hole floorless', [...boxTris(lo, hi), ...wall(1, [5, 30, 3], 4, -12, 0, false)], [...boxPlanes(lo, hi), cylP(1, [5, 30, 3], 4, -12, 0)], 0.01);
add('cylinder without triangles', boxTris(lo, hi), [...boxPlanes(lo, hi), cylP(1, [5, 15, 3], 4, 0, 30)], 0.01);
add('hole in two halves', [...boxTris(lo, hi), ...wall(1, [5, 0, 3], 4, 0, 30, false)], [...boxPlanes(lo, hi), cylP(1, [5, 0, 3], 4, 0, 30, 0, 0, 180), cylP(1, [5, 0, 3], 4, 0, 30, 0, 0, 180)], 0.01);
add('torus left over', boxTris(lo, hi), [...boxPlanes(lo, hi), { kind: 'torus', area: 3, model: {} }], 0.01);
add('free sphere with a round', [...boxTris(lo, hi), ...wall(2, [17, 27, 0], 3, -15, 15, true, 90, 12)], [...boxPlanes(lo, hi), cylP(2, [17, 27, 0], 3, -15, 15, 0, 0, 90), { kind: 'sphere', area: 0.5, model: { r: 3 } }, { kind: 'cone', area: 0.1, model: {} }], 0.01);
add('free sphere no rounds', boxTris(lo, hi), [...boxPlanes(lo, hi), { kind: 'sphere', area: 0.5, model: { r: 3 } }], 0.01);
add('two radii', [...boxTris(lo, hi), ...wall(2, [17, 27, 0], 3, -15, 15, true, 90, 12), ...wall(2, [-14, 24, 0], 6, -15, 15, true, 90, 12)], [...boxPlanes(lo, hi), cylP(2, [17, 27, 0], 3, -15, 15, 0, 0, 90), cylP(2, [-14, 24, 0], 6, -15, 15, 0, 0, 90)], 0.01);
add('round on no edge', [...boxTris(lo, hi), ...wall(2, [0, 15, 0], 3, -15, 15, true, 90, 12)], [...boxPlanes(lo, hi), cylP(2, [0, 15, 0], 3, -15, 15, 0, 0, 90)], 0.01);
add('thin box', boxTris([0, 0, 0], [10, 0.02, 10]), boxPlanes([0, 0, 0], [10, 0.02, 10]), 0.01);
add('big tolerance', boxTris(lo, hi), boxPlanes(lo, hi), 5);
add('two boss pieces on a bar', [...wall(1, [0, 0, 0], 9, 0, 40, true), ...disk(1, [0, 0, 0], 9, 0, false), ...disk(1, [0, 0, 0], 9, 40, true), ...wall(1, [0, 0, 0], 4, 0, 40, true)], [cylP(1, [0, 0, 0], 9, 0, 40), cylP(1, [0, 0, 0], 4, 0, 40)], 0.01);
add('bar missing an end', [...wall(1, [0, 0, 0], 9, 0, 40, true), ...disk(1, [0, 0, 0], 9, 40, true)], [cylP(1, [0, 0, 0], 9, 0, 40)], 0.01);
add('bar with a flat beside it', [...wall(1, [0, 0, 0], 9, 0, 40, true), ...disk(1, [0, 0, 0], 9, 0, false), ...disk(1, [0, 0, 0], 9, 40, true), ...boxTris([20, 0, 0], [30, 40, 10])], [cylP(1, [0, 0, 0], 9, 0, 40), ...boxPlanes([20, 0, 0], [30, 40, 10])], 0.01);

// ---- meshFacts on its own
const facts = [];
function fact(name, positions, indices) {
  let r; try { r = jn(M.meshFacts({ positions, indices })); } catch (e) { r = { threw: String(e.constructor.name) }; }
  facts.push({ name, positions, indices, out: r });
}
for (const [name, tris, ay2, ax2] of [['box', boxTris(lo, hi), 0, 0], ['turned box', boxTris(lo, hi), 0.6, 0.2], ['box with hole', [...boxTris(lo, hi), ...wall(1, [0, 0, 0], 4, 0, 30, false, 360, 8)], 0, 0], ['open box', boxTris(lo, hi, ['1+']), 0, 0]]) {
  const m = mesh(tris, ay2, ax2); fact(name + ' soup', m.positions, m.indices);
}
{ // a welded box (8 points, 12 triangles) and its inside-out copy, a degenerate and a doubled triangle
  const P = [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]].flat();
  const I = [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3, 1, 2, 6, 1, 6, 5];
  fact('welded box', P, I);
  fact('welded box inside out', P, I.slice().reverse());
  fact('with a degenerate', P, [...I, 0, 0, 1, 1, 1, 1]);
  fact('with a repeated triangle', P, [...I, 0, 2, 1]);
  fact('collinear', [0, 0, 0, 1, 0, 0, 2, 0, 0], [0, 1, 2]);
  fact('empty', [], []);
  fact('one point', [3, 4, 5], []);
  fact('index outside', P, [0, 1, 99]);
  fact('nan', [NaN, 0, 0, 1, 0, 0, 0, 1, 0], [0, 1, 2]);
  fact('tiny', P.map((v) => v * 1e-9), I);
  fact('huge', P.map((v) => v * 1e9), I);
  fact('almost welded', P.map((v, i) => v + (i === 5 ? 1e-9 : 0)), I);
  fact('two cubes apart', [...P, ...P.map((v, i) => v + (i % 3 === 0 ? 5 : 0))], [...I, ...I.map((i) => i + 8)]);
}

// ---- planeRef and faceText
const refs = [];
for (const [n, p] of [[[0, 1, 0], [3, 0, 4]], [[0, 1, 0], [3, 0.5, 4]], [[0, 1, 0], [3, 0.0001, 4]], [[0, -1, 0], [0, 0, 0]], [[1, 0, 0], [5.123456789, 2, 3]], [[0.6, 0.8, 0], [1, 2, 3]], [[0, 1 - 1e-13, 0], [1, 0, 3]], [[0, 0, 1], [0.00004, -0.00004, 2.00005]], [[0.57735026919, 0.57735026919, 0.57735026919], [1.23456789, 2, -3]]])
  refs.push({ n, p, r: jn(M.planeRef(n, p)) });
const tt = (key, vars) => key + '|' + JSON.stringify(vars ?? {});
const fits = [{ list: [{ name: 'F1', kind: 'plane', radius: null, max: 0.00123456 }, { name: 'F2', kind: 'cylinder', radius: 4.0004999, max: 0.1 }, { name: 'F3', kind: 'sphere', radius: 12.34549, max: 0 }, { name: 'F4', kind: 'cone', radius: 0, max: 2.00005 }] }, { list: [] }, {}];
const texts = fits.map((f) => ({ fit: f, out: M.faceText({ fit: f }, tt) }));
texts.push({ fit: null, out: M.faceText({}, tt) });
console.log(JSON.stringify({ cases, facts, refs, texts }));

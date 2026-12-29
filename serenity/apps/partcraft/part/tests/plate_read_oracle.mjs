// The Node oracle for plate-read.js (0.17.0): readPlate on plate meshes built here (outline + holes, optionally rotated or noisy),
// plus fitCircle, segmentLoop and groupHoles on fixed inputs. Saves each case's input (mesh) and the JS answer.
//   node plate_oracle.mjs <partcraft-0.17.0>/app > tests/data/plate_read_oracle.json
import { readFileSync } from 'node:fs';
import { plateMesh, roundedRect, slot, circle } from './plate_read_mesh.mjs';
const appDir = new URL((process.argv[2] || '.') .replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(new URL('lang/en.json', appDir), 'utf8')) });
const R = await import(new URL('plate-read.js', appDir).href);
const P = await import(new URL('part.js', appDir).href);

const grid = (nx, ny, step) => Array.from({ length: nx * ny }, (_, k) => [(k % nx - (nx - 1) / 2) * step, (Math.floor(k / nx) - (ny - 1) / 2) * step]);
const ring = (n, d, from = 30, to = 360) => Array.from({ length: n }, (_, i) => { const a = (from + i * to / n) * Math.PI / 180; return [d / 2 * Math.cos(a), d / 2 * Math.sin(a)]; });
const round6 = (v) => v;
const noisy = (m, sigma, seed = 7) => {
  let a = seed; const rnd = () => { a = (a * 1664525 + 1013904223) >>> 0; return (a + 1) / 4294967297; };
  const P = Array.from(m.positions);
  for (let i = 0; i < P.length; i++) P[i] += sigma * Math.sqrt(-2 * Math.log(rnd())) * Math.cos(2 * Math.PI * rnd());
  return { positions: Float64Array.from(P), indices: m.indices };
};
const turn = (m, ax, ay, az, t = [0, 0, 0]) => {
  const cx = Math.cos(ax), sx = Math.sin(ax), cy = Math.cos(ay), sy = Math.sin(ay), cz = Math.cos(az), sz = Math.sin(az);
  const P = Array.from(m.positions);
  for (let i = 0; i < P.length; i += 3) {
    let [x, y, z] = [P[i], P[i + 1], P[i + 2]];
    [y, z] = [cx * y - sx * z, sx * y + cx * z]; [x, z] = [cy * x + sy * z, -sy * x + cy * z]; [x, y] = [cz * x - sz * y, sz * x + cz * y];
    P[i] = x + t[0]; P[i + 1] = y + t[1]; P[i + 2] = z + t[2];
  }
  return { positions: Float64Array.from(P), indices: m.indices };
};
const box = (w, d, h) => plateMesh({ outline: [[-w / 2, -d / 2], [w / 2, -d / 2], [w / 2, d / 2], [-w / 2, d / 2]], T: h, holes: [] });
const brief = () => plateMesh({
  outline: roundedRect(120, 80, 10, 8), T: 6,
  holes: [...grid(4, 3, 25).map(([x, y]) => ({ x, y, d: 5, n: 16 })), ...ring(6, 50).map(([x, y]) => ({ x, y, d: 6.6, kind: 'cbore', cboreD: 11, cboreDepth: 3, n: 16 }))],
  windows: [slot(0, 0, 12, 5, 6)],
});
const brief0 = brief();
const slotted = plateMesh({ outline: roundedRect(120, 80, 10, 8), T: 6, holes: grid(4, 3, 25).map(([x, y]) => ({ x, y, d: 5, n: 16 })) });

const cases = [], reads = new Map();
const sum = (a) => Array.from(a).reduce((s, v) => s + v, 0);
const clean = (r) => {
  if (!r.ok) return { ok: false, why: r.why, vars: r.vars };
  const o = { ...r, points: r.points.length, mesh: r.mesh };
  o.groups = r.groups.map((g) => ({ ...g, holes: g.holes.map((h) => r.holes.indexOf(h)) }));
  return JSON.parse(JSON.stringify(o));
};
const add = (name, mesh, extra = {}) => {
  const read = R.readPlate(mesh, extra.surfs ? { surfs: extra.surfs, triSurf: [] } : {});
  const keep = mesh.indices.length / 3 <= 4000;
  reads.set(name, read);
  cases.push({ name, op: 'read', positions: Array.from(mesh.positions), indices: Array.from(mesh.indices), surfs: extra.surfs || null, out: clean(read) });
  void keep;
};
add('brief', brief0);
add('slotted_rect', slotted);
add('cbore_csink_blind', plateMesh({
  outline: [[-30, -20], [30, -20], [30, 20], [-30, 20]], T: 8,
  holes: [{ x: -15, y: 0, d: 5, kind: 'csink', csinkD: 10, csinkAngle: 90, n: 24 }, { x: 0, y: 0, d: 4, depth: 5, side: -1, n: 24 }, { x: 15, y: 0, d: 4, depth: 5, n: 24 }, { x: 15, y: 12, d: 5, kind: 'cbore', cboreD: 9, cboreDepth: 3, side: -1, n: 24 }],
}));
add('disc_boltcircle', plateMesh({ outline: circle(0, 0, 40, 48), T: 4, holes: ring(5, 50, 18).map(([x, y]) => ({ x, y, d: 6, n: 24 })) }));
add('row_and_partial_arc', plateMesh({ outline: roundedRect(160, 50, 5, 6), T: 5, holes: [...[-60, -30, 0, 30, 60].map((x) => ({ x, y: 0, d: 8, n: 24 })), ...ring(5, 24, 0, 100).map(([x, y]) => ({ x: x + 0, y: y + 14 + 0, d: 3, n: 24 })).slice(0, 0)] }));
add('rotated', turn(brief0, 0.3, 0.5, 0.2, [10, -5, 3]));
add('noisy_brief', noisy(brief0, 0.01));
add('slotted_noisy_rotated', turn(noisy(slotted, 0.005, 3), 0, 0, 0.7));
add('exact_surfs', slotted, { surfs: [{ type: 'plane', n: [0, 1, 0], o: [0, 0, 0] }, ...grid(4, 3, 25).map(([x, y]) => ({ type: 'cylinder', d: [0, 1, 0], o: [x + 0.001, 0, -y], r: 2.5 }))] });
// refusals
add('cube', box(20, 20, 20));
add('thin', box(100, 80, 0.2));
add('thick', box(30, 20, 12));
add('tiny', { positions: Float64Array.from([0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1]), indices: Uint32Array.from([0, 1, 2, 0, 1, 3, 0, 2, 3, 1, 2, 3]) });
{ // a plate with a bump on top: steps
  const m = plateMesh({ outline: roundedRect(60, 40, 4, 4), T: 5, holes: [] });
  const b = box(10, 10, 4); const P = Array.from(m.positions), Ix = Array.from(m.indices);
  const base = P.length / 3; for (let i = 0; i < b.positions.length; i += 3) P.push(b.positions[i], b.positions[i + 1] + 5, b.positions[i + 2]);
  for (const k of b.indices) Ix.push(base + k);
  add('bump', { positions: Float64Array.from(P), indices: Uint32Array.from(Ix) });
}
add('open_missing_face', (() => { const m = brief0; const keep = []; for (let i = 0; i < m.indices.length; i += 3) { const ys = [0, 1, 2].map((k) => m.positions[3 * m.indices[i + k] + 1]); if (ys.every((y) => y === 0) && (i / 3) % 2 === 0) continue; keep.push(m.indices[i], m.indices[i + 1], m.indices[i + 2]); } return { positions: m.positions, indices: Uint32Array.from(keep) }; })());

// fitCircle / segmentLoop / groupHoles on fixed inputs
const polyAt = (pts) => pts.map((p) => [p[0], p[1]]);
const fits = [
  polyAt(circle(3, 4, 10, 12)),
  polyAt(circle(0, 0, 5, 6).slice(0, 3)),
  [[0, 0], [1, 1], [2, 2], [3, 3.0001]],
  [[0, 0], [1, 0], [2, 0]],
  polyAt(circle(-7, 2, 100, 30, 1).slice(0, 10)),
  [[1, 1], [1, 1], [1, 1]],
];
for (const pts of fits) cases.push({ name: 'fitCircle', op: 'fitCircle', pts, out: R.fitCircle(pts) });
const seg = (name, loop, tol) => { let out; try { out = R.segmentLoop(loop, tol).map((p) => ({ type: p.type, i: p.i, j: p.j, f: p.f, from: p.from, to: p.to, n: p.pts.length })); } catch (e) { out = { why: e.why ?? String(e) }; } cases.push({ name, op: 'segmentLoop', loop, tol, out }); };
seg('rect', [[0, 0], [5, 0], [10, 0], [10, 5], [10, 10], [5, 10], [0, 10], [0, 5]], 0.004);
seg('rounded', roundedRect(80, 50, 8, 10), 0.004);
seg('slot', slot(0, 0, 30, 10, 12), 0.004);
seg('circle_poly', circle(0, 0, 20, 40), 0.004);
seg('scan_rounded', noisy({ positions: Float64Array.from(roundedRect(80, 50, 8, 12).flatMap((p) => [p[0], p[1], 0])), indices: [] }, 0.01).positions.reduce((a, v, i) => { if (i % 3 === 0) a.push([v]); else if (i % 3 === 1) a[a.length - 1].push(v); return a; }, []), 0.03);
seg('two_points', [[0, 0], [1, 0]], 0.004);
{
  const mk = (x, y, d = 5, kind = 'simple', extra = {}) => ({ kind, x, y, d, depth: 6, through: true, side: 1, spread: 0, ...extra });
  const sets = {
    grid: grid(4, 3, 25).map(([x, y]) => mk(x, y)),
    grid_gap: grid(4, 3, 25).filter((_, i) => i !== 5).map(([x, y]) => mk(x, y)),
    row_circle: [...[0, 1, 2, 3].map((i) => mk(-40 + 20 * i, -30)), ...ring(6, 40, 10).map(([x, y]) => mk(x, y))],
    partial_arc: ring(5, 60, 0, 120).map(([x, y]) => mk(x, y)),
    mixed_sizes: [mk(0, 0, 5), mk(10, 0, 5.02), mk(20, 0, 4.99), mk(0, 10, 8), mk(10, 10, 8, 'cbore', { cboreD: 12, cboreDepth: 3 })],
    two: [mk(0, 0), mk(10, 5)],
    empty: [],
  };
  for (const [name, holes] of Object.entries(sets)) {
    const h = holes.map((x) => ({ ...x }));
    const groups = R.groupHoles(h, 0.06, 0.051);
    cases.push({ name, op: 'groupHoles', holes, out: { holes: h, groups: groups.map((g) => ({ ...g, holes: g.holes.map((x) => h.indexOf(x)) })) } });
  }
}

// buildPlate into a fresh part: the features, the freedom, the conflicts; plateFacts; plateText with a stand-in t
for (const name of ['brief', 'rotated', 'disc_boltcircle', 'cbore_csink_blind', 'exact_surfs', 'row_and_partial_arc', 'noisy_brief']) {
  const read = reads.get(name), part = P.newPart('Plate'); part.resolution = 256;
  const made = R.buildPlate(P, part, read);
  cases.push({ name, op: 'build', out: JSON.parse(JSON.stringify({ features: part.features, dof: made.dof, conflicts: made.conflicts, seq: part.seq })) });
}
const tt = (key, vars) => key + '|' + Object.entries(vars || {}).map(([k, v]) => k + '=' + v).join(';');
for (const name of ['brief', 'rotated', 'disc_boltcircle', 'cbore_csink_blind', 'open_missing_face', 'cube', 'bump', 'thin']) {
  const read = reads.get(name);
  for (const [tag, made, check] of [['a', { dof: 0 }, { max: 0.01234567, mean: 0.0012, volumeDiff: 0.00123456 }], ['b', { dof: 4 }, null], ['c', null, { max: 0.5, mean: 0.25, volumeDiff: null }]]) {
    cases.push({ name: name + '_' + tag, op: 'facts', dof: made ? made.dof : null, hasCheck: !!check, check, out: JSON.parse(JSON.stringify(R.plateFacts({ read, made, check }))) });
    cases.push({ name: name + '_' + tag, op: 'text', dof: made ? made.dof : null, hasCheck: !!check, check, out: R.plateText({ read, made, check }, tt) });
  }
}
console.log(JSON.stringify({ cases }, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));

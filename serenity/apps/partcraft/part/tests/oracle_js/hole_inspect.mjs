// Node oracle for hole-inspect.js (0.17.0): the geometry helpers, measureHand, tappedThread, mirrorPlaneOf and holeCsv.
//   node tests/oracle_js/hole_inspect.mjs <partcraft-0.17.0>/app > tests/data/hole_inspect_oracle.json
// The private helpers are exported from a copy of the module written to the temp folder next to a symlink to every other module.
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';
import os from 'node:os';
const appDir = path.resolve(process.argv[2] || '.');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'hi-'));
for (const f of fs.readdirSync(appDir)) { try { fs.symlinkSync(path.join(appDir, f), path.join(tmp, f)); } catch (e) { /* skip */ } }
const t = path.join(tmp, 'x-hole-inspect.js');
fs.writeFileSync(t, fs.readFileSync(path.join(appDir, 'hole-inspect.js'), 'utf8') + '\nexport { polar, canonical, sameLine, touch, extent, trisNear, hasWall, tappedThread, onLine, floorAt, extentAt, mirrorPlaneOf };\n');
const H = await import(pathToFileURL(t).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const out = { meshes: {}, runs: [], csv: [], tapped: [], mirror: [], kinds: H.KINDS };

// ---- meshes: a bore (wall, floor, a block face), a right-hand and a left-hand thread form, a thread of two starts
function bore() {
  const P = [], I = [], seg = 24, R = 3;
  for (const z of [0, 5, 10]) for (let i = 0; i < seg; i++) { const a = 2 * Math.PI * i / seg; P.push(R * Math.cos(a), R * Math.sin(a), z); }
  for (let r = 0; r < 2; r++) for (let i = 0; i < seg; i++) { const a = r * seg + i, b = r * seg + (i + 1) % seg, c = a + seg, d = b + seg; I.push(a, b, c, b, d, c); }
  const centre = P.length / 3; P.push(0, 0, 0);
  for (let i = 0; i < seg; i++) I.push(centre, (i + 1) % seg, i);   // the floor at z = 0
  const base = P.length / 3; P.push(-20, -20, 10, 20, -20, 10, 20, 20, 10, -20, 20, 10); I.push(base, base + 1, base + 2, base, base + 2, base + 3);
  return { P: Float32Array.from(P), I: Uint32Array.from(I) };
}
function helix(pitch, hand, turns = 6, per = 48, starts = 1, rootR = 3, crestR = 3.6) {
  const P = [], I = [];
  for (let s = 0; s < starts; s++) {
    const off = s * pitch / starts, base = P.length / 3;
    for (let i = 0; i <= turns * per; i++) {
      const th = 2 * Math.PI * i / per, z = hand * pitch * th / (2 * Math.PI) + off;
      P.push(rootR * Math.cos(th), rootR * Math.sin(th), z); P.push(crestR * Math.cos(th), crestR * Math.sin(th), z + pitch * 0.5);
    }
    for (let i = 0; i < turns * per; i++) { const a = base + 2 * i; I.push(a, a + 2, a + 1, a + 1, a + 2, a + 3); }
  }
  return { P: Float32Array.from(P), I: Uint32Array.from(I) };
}
const meshes = { bore: bore(), right: helix(1.5, 1), left: helix(1.5, -1), two: helix(3, 1, 4, 48, 2), few: helix(1.5, 1, 0, 8), shortRight: helix(2, 1, 3, 12) };
for (const [k, m] of Object.entries(meshes)) out.meshes[k] = { positions: Array.from(m.P), indices: Array.from(m.I) };
const axes = [[[0, 0, 0], [0, 0, 1]], [[0, 0, 0], [0, 0, -1]], [[0.001, 0, 0], [0, 0, 1]], [[0.2, 0.1, 0], [0.01, 0, 1]], [[0, 0, 5], [0, 0, 1]], [[1, 1, 1], [1, 2, 3]], [[0, 0, 0], [1, 0, 0]], [[0, 0, 0], [0.95, 0.1, 0.3]]];
const norm = (d) => { const l = Math.hypot(...d); return d.map((x) => x / l); };
for (const [name, m] of Object.entries(meshes)) {
  const mesh = { positions: m.P, indices: m.I };
  const all = Array.from({ length: m.I.length / 3 }, (_, i) => i);
  for (const [o, d0] of axes) {
    const d = norm(d0), row = { mesh: name, o, d, polar: jn(H.polar([1, 2, 3], o, d)), canon: jn(H.canonical(o, d0)) };
    row.extent = jn(H.extent(mesh, all, o, d));
    row.extentSome = jn(H.extent(mesh, all.filter((t) => t % 3 === 0), o, d));
    row.extentNone = jn(H.extent(mesh, [], o, d));
    row.near = [[3.2, 0, 10, 1e-5], [3.7, -1, 11, 1e-3], [0.5, 0, 5, 1e-5], [100, -50, 50, 1e-2]].map((a) => H.trisNear(mesh, o, d, ...a));
    row.wall = [[3, 3, 0, 10, 1e-4], [3, 3.6, -1, 12, 1e-4], [2.9, 2.9, 0, 10, 0.5], [3, 3, 100, 200, 1e-4], [1, 3.6, 0, 10, 1e-3]].map((a) => H.hasWall(mesh, o, d, ...a));
    row.floor = [[0, 3.1, 1e-4], [5, 3.1, 1e-4], [0, 1, 1e-4], [0.00001, 3, 1e-4]].map((a) => H.floorAt(mesh, all, o, d, ...a));
    row.extentAt = [[0, 1e-5], [5, 1e-3], [9.9, 1e-2]].map((a) => H.extentAt(mesh, all, o, d, ...a));
    row.hand = [[1.5, 1, 3.7], [1.5, 1, 3.3], [3, 2, 3.7], [1.5, 1, 100], [2, 1, 3.7], [1.5, 2, 3.7], [0.75, 1, 3.7]].map((a) => H.measureHand(mesh, all, o, d0, { pitch: a[0], starts: a[1], radius: a[2] }));
    row.handDefault = H.measureHand(mesh, all, o, d0, { pitch: 1.5, radius: 3.7 });
    row.handSome = H.measureHand(mesh, all.filter((t) => t % 2 === 0), o, d0, { pitch: 1.5, starts: 1, radius: 3.7 });
    out.runs.push(jn(row));
  }
}
// ---- spans, lines and axes
out.lines = [];
for (const [ao, ad, bo, bd] of [[[0, 0, 0], [0, 0, 1], [0, 0, 0.0005], [0, 0, -1]], [[0, 0, 0], [0, 0, 1], [0, 0, 0.01], [0, 0, 1]], [[0, 0, 0], [0, 0, 1], [0, 0, 0], [0, 0.01, 1]], [[1, 0, 0], [0, 1, 0], [1, 5, 0], [0, 1, 0]]]) out.lines.push({ ao, ad, bo, bd, r: H.sameLine({ o: ao, d: norm(ad) }, { o: bo, d: norm(bd) }), on: H.onLine({ o: ao, d: norm(ad) }, bo, bd), onFar: H.onLine({ o: ao, d: norm(ad) }, [bo[0] + 0.02, bo[1], bo[2]], bd) });
out.touch = [[[0, 1], [1.5, 2], 0.1], [[0, 1], [1.5, 2], 0.5], [[0, 1], [1, 2], 0], [[2, 3], [0, 1], 1], [[0, 1], [1 + 1e-12, 2], 0]].map(([a, b, tol]) => ({ a, b, tol, r: H.touch({ lo: a[0], hi: a[1] }, { lo: b[0], hi: b[1] }, tol) }));
// ---- tapped hole threads
for (const f of [{ size: 'M8' }, { size: 'M8', modelled: true }, { size: 'M8', modelled: true, clearance: 0 }, { size: 'M10', threadDepth: 5, depth: 12 }, { size: 'M10', threadDepth: 15, depth: 12 }, { size: 'M10', threadDepth: 15, depth: 12, through: true }, { size: 'M3', modelled: true, clearance: 0.25, through: false },
  { size: '1/4-20' }, { size: '#10-32', modelled: true }, { size: '1/2 BSW' }, { size: 'G 1/2' }, { size: 'M7' }, { size: 'bogus' }, { size: '3/8-16 UNC', threadDepth: 8, depth: 20 }, { size: 'M12', modelled: true, clearance: null }, { size: 'M16', threadDepth: 0, depth: 3 }])
  { let r; try { r = jn(H.tappedThread(f)); } catch (e) { r = { threw: String(e.message) }; } out.tapped.push({ f, r }); }
// ---- body mirrors
const regen = (results) => ({ results: { get: (id) => results[id] } });
for (const [part, f, res] of [
  [{}, { id: 'f2', type: 'mirror', seeds: 'body', plane: { kind: 'base', name: 'right' } }, { status: 'ok' }],
  [{}, { id: 'f2', type: 'mirror', seeds: 'body', plane: { kind: 'base', name: 'top' } }, { status: 'ok' }],
  [{}, { id: 'f2', type: 'mirror', seeds: 'body', plane: { kind: 'base', name: 'front' } }, { status: 'ok' }],
  [{ mirrored: true }, { id: 'f2', type: 'mirror', seeds: 'body', plane: { kind: 'base', name: 'right' } }, { status: 'ok' }],
  [{ mirrored: true }, { id: 'f2', type: 'mirror', seeds: 'body', plane: { kind: 'base', name: 'top' } }, { status: 'ok', mirrorPlane: { o: [1, 2, 3], n: [0, 3, 4] } }],
  [{}, { id: 'f2', type: 'mirror', seeds: 'body', plane: { kind: 'face' } }, { status: 'ok', mirrorPlane: { o: [1, 2, 3], n: [0, 3, 4] } }],
  [{}, { id: 'f2', type: 'mirror', seeds: 'body', plane: { kind: 'face' } }, { status: 'ok' }],
  [{}, { id: 'f2', type: 'mirror', seeds: 'body', plane: { kind: 'base', name: 'nope' } }, { status: 'ok' }],
  [{}, { id: 'f2', type: 'mirror', seeds: 'body', plane: { kind: 'base', name: 'right' } }, { status: 'error' }],
  [{}, { id: 'f2', type: 'mirror', seeds: 'body', plane: { kind: 'base', name: 'right' } }, undefined],
  [{}, { id: 'f2', type: 'mirror', seeds: 'faces', plane: { kind: 'base', name: 'right' } }, { status: 'ok' }],
  [{}, { id: 'f2', type: 'extrude', seeds: 'body' }, { status: 'ok' }],
  [{}, { id: 'f2', type: 'mirror', seeds: 'body' }, { status: 'ok' }],
]) out.mirror.push({ part, f, res: res ?? null, r: jn(H.mirrorPlaneOf(part, regen({ f2: res }), f)) });
// ---- CSV
const rows = [[['Hole', 'Ø', 'Depth'], [[1, 8, 12.5], [2, '=SUM(A1)', '-3.5'], [3, '+cmd', '@x'], [4, 'a,b', 'say "hi"'], [5, 'line\nbreak', null], [6, undefined, 0], [7, '-', '-1e5'], [8, '-.5', '1.'], [9, '\tTab', '\rCR'], [10, '12', '-12'], [11, 'M8×1.25 - 6H', 'Ø8']]],
  [[], []], [['only header'], []], [['a'], [[]]]];
for (const [h, r] of rows) out.csv.push({ header: jn(h), rows: jn(r), r: H.holeCsv(h, r) });
console.log(JSON.stringify(out));

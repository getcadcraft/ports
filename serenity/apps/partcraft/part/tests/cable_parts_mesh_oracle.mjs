// Node oracle for cable-parts-mesh.js (0.17.0): the channel, chain and path solids on the real manifold-3d wasm, and the two section outlines.
//   node tests/cable_parts_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/cable_parts_mesh_oracle.json
// (i18n is not started, so a refusal is its key.)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await Wasm.default(); M.setup();
const CM = await import(url('cable-parts-mesh.js'));
const C = await import(url('cable-parts.js'));
const P = await import(url('cable-path.js'));
const H = await import(url('hardware.js'));
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, Pv = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i + 2 < Pv.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], Pv[i + k]); hi[k] = Math.max(hi[k], Pv[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [Pv[b] - Pv[a], Pv[b + 1] - Pv[a + 1], Pv[b + 2] - Pv[a + 2]], v = [Pv[c] - Pv[a], Pv[c + 1] - Pv[a + 1], Pv[c + 2] - Pv[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), numVert: m.numVert(), lo, hi, area };
};
const pos = (v) => Number.isFinite(v) && v > 0, nn = (v) => Number.isFinite(v) && v >= 0;
const CH = { kind: 'cablechannel', op: 'new', width: 20, height: 15, wall: 2, baseT: 2.4, baseStyle: 'screw', hole: 3.4, thick: 1.2, skirtH: 6, hook: 0.6, clearance: 0.2, length: 40, gap: 4, fitting: 'straight', run: 200, bed: 220, pieceLen: 0, tongue: 10, allow: 4, lid: true };
const CN = { kind: 'cablechain', op: 'new', width: 15, height: 10, wall: 1.6, pitch: 0, bend: 40, pin: 4, clearance: 0.3, layer: 0.1, links: 12 };
const paths = {
  default: P.PATH_DEFAULT, straight: [{ len: 100, angle: 0, radius: 30, dir: 'left' }], one: [{ len: 60, angle: 90, radius: 30, dir: 'left' }], long: [{ len: 400, angle: 0, radius: 30, dir: 'up' }], longbend: [{ len: 300, angle: 90, radius: 40, dir: 'left' }, { len: 300, angle: 0, radius: 40, dir: 'left' }],
  up: [{ len: 50, angle: 90, radius: 40, dir: 'up' }, { len: 50, angle: 0, radius: 40, dir: 'up' }], down: [{ len: 50, angle: 90, radius: 40, dir: 'down' }, { len: 50, angle: 0, radius: 40, dir: 'up' }], typed: [{ len: 40, angle: 60, radius: 40, dir: 45 }, { len: 40, angle: 60, radius: 40, dir: -30 }, { len: 40, angle: 0, radius: 40, dir: 'left' }],
  loop: [{ len: 20, angle: 270, radius: 25, dir: 'left' }, { len: 100, angle: 0, radius: 25, dir: 'left' }], tight: [{ len: 20, angle: 90, radius: 5, dir: 'left' }], big: [{ len: 20, angle: 300, radius: 40, dir: 'left' }],
  helix: [{ len: 10, angle: 200, radius: 40, dir: 'left' }, { len: 10, angle: 200, radius: 40, dir: 'up' }, { len: 10, angle: 0, radius: 40, dir: 'left' }], headless: [{ len: 0, angle: 90, radius: 40, dir: 'left' }, { len: 150, angle: 0, radius: 40, dir: 'left' }],
  s: [{ len: 120, angle: 90, radius: 40, dir: 'left' }, { len: 80, angle: 90, radius: 40, dir: 'right' }, { len: 120, angle: 0, radius: 40, dir: 'right' }],
};
const channels = [CH, { ...CH, baseStyle: 'flat' }, { ...CH, fitting: 'corner' }, { ...CH, fitting: 'tee' }, { ...CH, lid: false }, { ...CH, pieceLen: 80 }, { ...CH, run: 1000, pieceLen: 50 }, { ...CH, run: 60 }, { ...CH, fitting: 'corner', baseStyle: 'flat', lid: false }, { ...CH, fitting: 'tee', length: 60, hook: 0.9, skirtH: 8 },
  { ...CH, width: 12, height: 8, wall: 1.6, thick: 1.5, clearance: 0.3, tongue: 8 }, { ...CH, gap: 0, width: 30, height: 25 }];
const pathChans = [];
for (const [name, rows] of Object.entries(paths)) for (const [lid, style] of [[true, 'screw'], [true, 'flat'], [false, 'screw']]) pathChans.push({ ...CH, fitting: 'path', path: rows, lid, baseStyle: style });
pathChans.push({ ...CH, fitting: 'path', path: P.PATH_DEFAULT, pathLid: 'on' }, { ...CH, fitting: 'path', path: paths.up, pathLid: 'beside' }, { ...CH, fitting: 'path', path: paths.s, pieceLen: 90, bed: 150 }, { ...CH, fitting: 'path', path: paths.longbend, pieceLen: 90, bed: 150 });
const E = C.CHAIN_END_DEFAULTS;
const chains = [CN, { ...CN, links: 2 }, { ...CN, pitch: 20 }, { ...CN, links: 5, width: 30, wall: 3, pin: 5 }, { ...CN, ends: 'none' }, { ...CN, ends: 'both', ...E }, { ...CN, ends: 'fixed', ...E, endCover: true }, { ...CN, ends: 'moving', ...E, endScrew: 'M4', width: 30, wall: 3 },
  { ...CN, ends: 'both', ...E, endCover: true, width: 30, wall: 3, endLen: 20 }, { ...CN, ends: 'both', ...E, width: 30, wall: 3, endCover: true, coverT: 1 }];
const feats = [...channels, ...pathChans, ...chains];
const calls = [];
const guard = (fn) => { try { return jn(fn()); } catch (e) { return { threw: String(e.message) }; } };
for (const f of feats) {
  const chain = f.kind === 'cablechain';
  const prob = chain ? C.chainProblem(f, pos, nn, H.SCREWS) : C.channelProblem(f, pos, nn);
  const pprob = !chain && f.fitting === 'path' ? P.pathProblem(f, C.channelPlan(f)) : null;
  if (prob || pprob) continue;
  for (const res of [16, 64]) {
    if (f.fitting === 'path' && res === 64 && f.path.length > 2) continue;
    const call = { f: jn(f), res };
    const T = (x) => x, box = (x0, y0, z0, x1, y1, z1) => M.Manifold.cube([x1 - x0, y1 - y0, z1 - z0]).translate([x0, y0, z0]);
    const circle = (r) => Array.from({ length: res }, (_, i) => [r * Math.cos(2 * Math.PI * i / res), r * Math.sin(2 * Math.PI * i / res)]);
    const poly = (loops) => new M.CrossSection(loops, 'Positive'), union = (l) => (l.length === 1 ? l[0] : M.Manifold.union(l));
    if (f.fitting === 'path') {
      call.out = guard(() => { const r = CM.pathChannel(f, { M, T, union, box, E: 1e-3, res, fail: (m) => { throw new Error(m); } }); return { seated: r.seated, planar: r.planar, pieces: r.pieces, list: r.list.map((x) => ({ role: x.role, i: x.i, s: summary(x.m) })) }; });
    } else call.out = guard(() => summary(CM.cableSolid(f, { M, T, poly, union, box, circle, E: 1e-3, screws: H.SCREWS })));
    calls.push(call);
  }
}
const outlines = [];
for (const f of [CH, { ...CH, width: 12, height: 9, thick: 1.5, hook: 0.9 }, { ...CH, clearance: 0.4, skirtH: 9 }]) { const p = C.channelPlan(f); outlines.push({ f: jn(f), channel: jn(CM.channelOutline(f, p)), channelDefault: jn(CM.channelOutline(f)), lid: jn(CM.lidOutline(f, p, false)), lidBeads: jn(CM.lidOutline(f, p, true)), lidDefault: jn(CM.lidOutline(f)) }); }
console.log(JSON.stringify({ calls, outlines }));

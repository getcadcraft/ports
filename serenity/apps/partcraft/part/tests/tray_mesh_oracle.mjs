// Node oracle for tray-mesh.js (0.17.0): the Insert tray fitted to a box step's sizes or to a rim face, on the real manifold-3d wasm.
//   node tests/tray_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/tray_mesh_oracle.json
// (i18n is not started, so a refusal is its key. The kernel is stood in for by the few things the tray asks of it: the base planes, the body's named faces.)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await Wasm.default(); M.setup();
const TM = await import(url('tray-mesh.js'));
const TR = await import(url('tray.js'));
const DM = await import(url('drawerbox-mesh.js'));
const D = await import(url('drawerbox.js'));
const BL = await import(url('boxlid.js'));
const V = await import(url('vec.js'));
const MF = await import(url('meshfaces.js'));
const BR = await import(url('brep.js'));
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, Pv = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i + 2 < Pv.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], Pv[i + k]); hi[k] = Math.max(hi[k], Pv[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [Pv[b] - Pv[a], Pv[b + 1] - Pv[a + 1], Pv[b + 2] - Pv[a + 2]], v = [Pv[c] - Pv[a], Pv[c + 1] - Pv[a + 1], Pv[c + 2] - Pv[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), numVert: m.numVert(), lo, hi, area };
};




const hollow = (L, W, H, wall, bottom, extra = []) => {
  let m = M.Manifold.cube([L, W, H]).translate([-L / 2, -W / 2, 0]).subtract(M.Manifold.cube([L - 2 * wall, W - 2 * wall, H]).translate([-L / 2 + wall, -W / 2 + wall, bottom]));
  for (const e of extra) m = e.cut ? m.subtract(M.Manifold.cube(e.size).translate(e.at)) : m.add(M.Manifold.cube(e.size).translate(e.at));
  return m;
};
const open = (o = {}) => ({ type: 'hardware', kind: 'openbox', id: 'b1', name: 'Box', op: 'new', length: 80, width: 60, height: 40, wall: 2, radius: 3, bottom: 2, plane: { kind: 'base', name: 'front' }, at: [0, 0], angle: 0, ...o });
const lid = (o = {}) => ({ type: 'boxlid', mode: 'sizes', id: 'b1', name: 'Lid', ...BL.BOXLID_DEFAULTS.boxlid(), plane: { kind: 'base', name: 'front' }, at: [0, 0], angle: 0, ...o });
const draw = (o = {}) => ({ type: 'hardware', kind: 'drawerbox', id: 'b1', name: 'Drawer', ...D.DRAWER_DEFAULTS, plane: { kind: 'base', name: 'front' }, at: [0, 0], angle: 0, ...o });
const tray = (o = {}) => ({ ...TR.TRAY_DEFAULTS, type: 'hardware', kind: 'tray', id: 't1', name: 'Tray', plane: { kind: 'base', name: 'front' }, trFor: 'b1', ...o });
const cases = [];
const add = (name, src, t, body, res = 24) => cases.push({ name, src, t, body, res });
const boxBody = (s) => ({ kind: 'hollow', L: s.length, W: s.width, H: s.height, wall: s.wall, bottom: s.bottom ?? 2 });
for (const o of [{}, { radius: 0 }, { boxShape: 'round', boxD: 50 }, { reverse: true }, { bottom: 0 }, { wall: 4, radius: 6 }]) add('openbox ' + JSON.stringify(o), open(o), tray(), boxBody({ ...open(o) }));
const ob = open({});
for (const o of [{ trL: 3, trW: 2 }, { trL: 2, trDiv: 2 }, { trNotch: 'two' }, { trNotch: 'two', trNotchW: 60 }, { trShow: true }, { trShow: true, clearance: 0 }, { clearance: 0 }, { trHigh: 10 }, { trHigh: 100 }, { trRest: 3 }, { trFloor: 40 },
  { wall: 30 }, { trL: 12, trW: 12 }, { trFor: 'zzz' }, { trNotch: 'two', trL: 2, trW: 2, trHigh: 14 }, { gap: 25, trL: 2 }, { clearance: 1.5, wall: 2.5 }]) add('openbox tray ' + JSON.stringify(o), ob, tray(o), boxBody(ob));
for (const style of ['plug', 'slide', 'screw', 'both', 'press', 'hinge']) for (const o of [{}, { trShow: true }]) add('boxlid ' + style + JSON.stringify(o), lid({ style }), tray(o), boxBody(lid({ style })));
add('boxlid depth', lid({ style: 'plug', depth: 12 }), tray({ trHigh: 20 }), boxBody(lid()));
add('boxlid depth high', lid({ style: 'plug', depth: 12 }), tray({ trHigh: 30 }), boxBody(lid()));
for (const dbShow of ['both', 'drawer', 'box', 'inplace']) for (const o of [{}, { trShow: true }, { trL: 2, trW: 2 }]) add('drawer ' + dbShow + JSON.stringify(o), draw({ dbShow }), tray(o), { kind: 'drawer', src: draw({ dbShow }) }, 24);
add('tilted frame', open({ angle: 30, at: [5, 3], plane: { kind: 'base', name: 'right' } }), tray(), boxBody(open()));
add('later', open(), tray(), boxBody(open()));
// a rim face: the hollow's top face
const rims = [{ name: 'plain', body: { kind: 'hollow', L: 80, W: 60, H: 40, wall: 2, bottom: 2 } }, { name: 'step', body: { kind: 'hollow', L: 80, W: 60, H: 40, wall: 2, bottom: 2, extra: [{ size: [10, 10, 30], at: [-5, -5, 2] }] } },
  { name: 'narrow', body: { kind: 'hollow', L: 80, W: 60, H: 40, wall: 2, bottom: 2, extra: [{ size: [20, 56, 6], at: [-10, -28, 34] }] } }, { name: 'ledge', body: { kind: 'hollow', L: 80, W: 60, H: 40, wall: 2, bottom: 2, extra: [{ size: [76, 56, 2], at: [-38, -28, 10] }] } },
  { name: 'solid', body: { kind: 'solid', L: 80, W: 60, H: 40 } }, { name: 'shallow', body: { kind: 'hollow', L: 80, W: 60, H: 8, wall: 2, bottom: 6 } }];
for (const r of rims) for (const o of [{}, { trRest: 4 }, { trL: 2, trW: 2, trNotch: 'two' }, { clearance: 0 }]) add('rim ' + r.name + JSON.stringify(o), null, tray({ trFor: 'rim', trRim: { name: 'rim', at: [0, 0, r.body.H] }, trRimAt: [10, 5, r.body.H], ...o }), r.body, 24);
const surfsOf = (b) => (b && b.kind === 'hollow' ? [{ name: 'rim', type: 'plane', n: [0, 0, 1], o: [0, 0, b.H] }, { name: 'floor', type: 'plane', n: [0, 0, 1], o: [0, 0, b.bottom] }, { name: 'under', type: 'plane', n: [0, 0, -1], o: [0, 0, 0] },
  { name: 'left', type: 'plane', n: [-1, 0, 0], o: [-b.L / 2, 0, 0] }, { name: 'right', type: 'plane', n: [1, 0, 0], o: [b.L / 2, 0, 0] }, { name: 'front', type: 'plane', n: [0, -1, 0], o: [0, -b.W / 2, 0] }, { name: 'back', type: 'plane', n: [0, 1, 0], o: [0, b.W / 2, 0] },
  { name: 'inleft', type: 'plane', n: [1, 0, 0], o: [-b.L / 2 + b.wall, 0, 0] }, { name: 'inright', type: 'plane', n: [-1, 0, 0], o: [b.L / 2 - b.wall, 0, 0] }, { name: 'infront', type: 'plane', n: [0, 1, 0], o: [0, -b.W / 2 + b.wall, 0] }, { name: 'inback', type: 'plane', n: [0, -1, 0], o: [0, b.W / 2 - b.wall, 0] }] : []);
const bodyOf = (b) => {
  if (!b) return null;
  if (b.kind === 'solid') return M.Manifold.cube([b.L, b.W, b.H]).translate([-b.L / 2, -b.W / 2, 0]);
  if (b.kind === 'drawer') return DM.drawerSolid(b.src, { M, T: (x) => x, res: 24 }).m;
  return hollow(b.L, b.W, b.H, b.wall, b.bottom, b.extra || []);
};
const calls = [];
for (const c of cases) {
  const body = bodyOf(c.body);
  const feats = [...(c.src ? [c.src] : []), c.t];
  if (c.name === 'later') feats.reverse();
  const results = new Map(feats.filter((g) => g.id === 'b1').map((g) => [g.id, { status: c.name === 'broken' ? 'bad' : 'ok' }]));
  const part = { resolution: c.res, features: feats };
  const T = (x) => x;
  const ctx = { M, T, body, part, results, candidates: new Map(), toolSurfs: new Map() };
  if (body) for (const id of body.getMesh().runOriginalID) ctx.toolSurfs.set(id, surfsOf(c.body));
  const fail = (m) => { throw new Error(m); };
  const resolvePlane = (ref) => V.BASE_PLANES[ref.name];
  const bodyFaces = (cx) => {
    const gm = cx.body.getMesh(), np = gm.numProp, nv = gm.vertProperties.length / np;
    const positions = new Float32Array(nv * 3);
    for (let i = 0; i < nv; i++) for (let k = 0; k < 3; k++) positions[i * 3 + k] = gm.vertProperties[i * np + k];
    const indices = new Uint32Array(gm.triVerts), mesh = { positions, indices };
    const runs = gm.runIndex, ids = gm.runOriginalID, lists = [], listOf = new Map(), triTool = new Int32Array(indices.length / 3).fill(-1);
    for (let r = 0; r + 1 < runs.length; r++) {
      const sf = cx.toolSurfs.get(ids[r]);
      if (!sf || !sf.length) continue;
      let k = listOf.get(ids[r]);
      if (k === undefined) { k = lists.length; listOf.set(ids[r], k); lists.push(sf); }
      for (let ti = runs[r] / 3; ti < runs[r + 1] / 3; ti++) triTool[ti] = k;
    }
    return { mesh, gm, ...MF.namedFaces(mesh, triTool, lists, { segments: cx.part.resolution || 64, order: new Map(cx.part.features.map((g, i) => [g.id, i])) }) };
  };
  let out;
  try {
    const r = TM.trayTools(c.t, ctx, { fail, resolvePlane, bodyFaces, findFace: BR.findFace });
    const t0 = r.info.tray, mesh = t0.mesh;
    const sum = (a) => Array.from(a).reduce((s, x) => s + x, 0);
    out = jn({ tool: { op: r.tools[0].op, surfs: r.tools[0].surfs, s: summary(r.tools[0].m) }, tray: { ...t0, mesh: { nPos: mesh.positions.length, nIdx: mesh.indices.length, sumPos: sum(mesh.positions), sumIdx: sum(mesh.indices) } }, cand: ctx.candidates.has(c.t.id) });
  } catch (e) { out = { threw: String(e.message) }; }
  calls.push({ name: c.name, src: c.src, t: c.t, res: c.res, body: c.body, surfs: surfsOf(c.body), out });
}
console.log(JSON.stringify({ calls }));

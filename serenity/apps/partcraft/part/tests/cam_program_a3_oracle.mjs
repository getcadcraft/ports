// The Node oracle for generateProgram and the operations of cam-paths.js (PartCraft 0.17.0): opFace, opPocket (keep middle,
// raster, detail bit), opContour (tabs, leads, steady, open lines, sketch), opDrill, opChamfer, opAdaptive, opParallel and opScallop with the mesh Dropper, and the G-code the
// grbl and fanuc posts write from them, on small solids built here (a block with a pocket and a hole, a block with a blind
// hole, a block with a big through hole). The JS under test is the unchanged 0.17.0 modules.
//   node tests/cam_program_a3_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_program_a3_oracle.json
//   node tests/cam_program_a3_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_program_a3b_oracle.json b
import { start } from './cam_a2_lib.mjs';
import { writeFileSync } from 'node:fs';
const L = await start(import.meta, process.argv);
const C = await L.imp('cam.js'), T = await L.imp('cam-tools.js'), P = await L.imp('cam-paths.js'), S = await L.imp('cam-sim.js'), POST = await L.imp('cam-post.js'), D2 = await L.imp('cam-2d.js');

// ------------------------------------------------------------------ the solids
const f32 = Math.fround, N = 72;
function build() {
  const pos = [], idx = [], triFace = [], faces = [], edges = [];
  const V = (x, y, z) => { pos.push(f32(x), f32(y), f32(z)); return pos.length / 3 - 1; };
  const Tr = (a, b, c, fi) => { idx.push(a, b, c); triFace.push(fi); };
  const face = (rec) => { faces.push(rec); return faces.length - 1; };
  const line = (a, b, f1, f2) => edges.push({ type: 'line', faces: [f1, f2].sort(), a, b, at: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2], key: [f1, f2].sort().join('|') });
  const circle = (c, r, z, f1, f2) => edges.push({ type: 'circle', faces: [f1, f2].sort(), a: [c[0] + r, c[1], z], b: [c[0] + r, c[1], z], at: [c[0] - r, c[1], z], circ: { c: [c[0], c[1], z], n: [0, 0, 1], r }, key: [f1, f2].sort().join('|') });
  const rectLines = (r, z, f1, tag) => { const [x0, y0, x1, y1] = r; const pts = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]; pts.forEach((p, i) => { const q = pts[(i + 1) % 4]; line([p[0], p[1], z], [q[0], q[1], z], f1, tag + 'abcd'[i]); }); };
  // a rectangle with a rectangular opening, facing up
  const frame = (fi, z, o, h) => {
    const oc = [[o[0], o[1]], [o[2], o[1]], [o[2], o[3]], [o[0], o[3]]], ic = [[h[0], h[1]], [h[2], h[1]], [h[2], h[3]], [h[0], h[3]]];
    const ov = oc.map((p) => V(p[0], p[1], z)), iv = ic.map((p) => V(p[0], p[1], z));
    for (let i = 0; i < 4; i++) { const j = (i + 1) % 4; Tr(ov[i], ov[j], iv[j], fi); Tr(ov[i], iv[j], iv[i], fi); }
  };
  // a rectangle with a round opening, facing up (outer points on the rays through the circle's points and the corners)
  const ring = (fi, z, o, c, r) => {
    const [x0, y0, x1, y1] = o, TAU = Math.PI * 2;
    const norm = (a) => ((a % TAU) + TAU) % TAU;
    let th = Array.from({ length: N }, (_, k) => (TAU * k) / N);
    for (const q of [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]) th.push(norm(Math.atan2(q[1] - c[1], q[0] - c[0])));
    th = th.sort((a, b) => a - b).filter((a, i, arr) => i === 0 || a - arr[i - 1] > 1e-9);
    const ov = [], iv = [];
    for (const a of th) {
      const dx = Math.cos(a), dy = Math.sin(a);
      const tx = dx > 1e-12 ? (x1 - c[0]) / dx : dx < -1e-12 ? (x0 - c[0]) / dx : Infinity, ty = dy > 1e-12 ? (y1 - c[1]) / dy : dy < -1e-12 ? (y0 - c[1]) / dy : Infinity;
      const t = Math.min(tx, ty);
      ov.push(V(c[0] + t * dx, c[1] + t * dy, z)); iv.push(V(c[0] + r * dx, c[1] + r * dy, z));
    }
    for (let i = 0; i < th.length; i++) { const j = (i + 1) % th.length; Tr(ov[i], ov[j], iv[j], fi); Tr(ov[i], iv[j], iv[i], fi); }
  };
  const wall = (fi, c, r, zt, zb) => {
    const top = [], bot = [];
    for (let k = 0; k < N; k++) { const a = (2 * Math.PI * k) / N; top.push(V(c[0] + r * Math.cos(a), c[1] + r * Math.sin(a), zt)); bot.push(V(c[0] + r * Math.cos(a), c[1] + r * Math.sin(a), zb)); }
    for (let k = 0; k < N; k++) { const j = (k + 1) % N; Tr(top[k], bot[j], bot[k], fi); Tr(top[k], top[j], bot[j], fi); }
  };
  const boss = (fi, c, r, zt, zb) => {
    const top = [], bot = [];
    for (let k = 0; k < N; k++) { const a = (2 * Math.PI * k) / N; top.push(V(c[0] + r * Math.cos(a), c[1] + r * Math.sin(a), zt)); bot.push(V(c[0] + r * Math.cos(a), c[1] + r * Math.sin(a), zb)); }
    for (let k = 0; k < N; k++) { const j = (k + 1) % N; Tr(top[k], bot[k], bot[j], fi); Tr(top[k], bot[j], top[j], fi); }
  };
  const disk = (fi, c, r, z) => {
    const ctr = V(c[0], c[1], z), ring2 = Array.from({ length: N }, (_, k) => V(c[0] + r * Math.cos((2 * Math.PI * k) / N), c[1] + r * Math.sin((2 * Math.PI * k) / N), z));
    for (let k = 0; k < N; k++) Tr(ctr, ring2[k], ring2[(k + 1) % N], fi);
  };
  const plane = (name, z, at, n = [0, 0, 1]) => face({ name, type: 'plane', n, o: [0, 0, z], at });
  const cyl = (name, c, r, at) => face({ name, type: 'cylinder', r, axis: { o: [c[0], c[1], 0], d: [0, 0, 1] }, at });
  const sides = (pre, r) => {
    const [x0, y0, x1, y1] = r;
    const defs = [['a', [0, -1, 0], [x0, y0], [x1, y0]], ['b', [1, 0, 0], [x1, y0], [x1, y1]], ['c', [0, 1, 0], [x1, y1], [x0, y1]], ['d', [-1, 0, 0], [x0, y1], [x0, y0]]];
    for (const [k, n, p, q] of defs) {
      const fi = plane(pre + '.w' + k, 0, [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2, 6], n);
      const v = [V(p[0], p[1], 0), V(q[0], q[1], 0), V(q[0], q[1], 12), V(p[0], p[1], 12)];
      Tr(v[0], v[1], v[2], fi); Tr(v[0], v[2], v[3], fi);
    }
  };
  // A: 40 x 30 x 12 with a pocket 24 x 14 (floor at z 7) and a through hole d 6 in its floor
  const A = [0, 0, 40, 30], pk = [8, 8, 32, 22], hA = [20, 15];
  frame(plane('f1.top', 12, [4, 15, 12]), 12, A, pk);
  ring(plane('f1.pfloor', 7, [10, 15, 7]), 7, pk, hA, 3);
  wall(cyl('f1.hole', hA, 3, [23, 15, 3.5]), hA, 3, 7, 0);
  sides('f1', A); sides('f2', [50, 0, 70, 30]); sides('f3', [80, 0, 100, 30]);
  rectLines(A, 12, 'f1.top', 'f1.w'); rectLines(pk, 12, 'f1.top', 'f1.p'); rectLines(pk, 7, 'f1.pfloor', 'f1.p'); circle(hA, 3, 7, 'f1.pfloor', 'f1.hole'); circle(hA, 3, 0, 'f1.hole', 'f1.bot');
  // B: 20 x 30 x 12 with a blind hole d 4, floor at z 4, and a bottom
  const B = [50, 0, 70, 30], hB = [60, 15];
  ring(plane('f2.top', 12, [52, 15, 12]), 12, B, hB, 2);
  wall(cyl('f2.hole', hB, 2, [62, 15, 8]), hB, 2, 12, 4);
  disk(plane('f2.hfloor', 4, [60, 15, 4]), hB, 2, 4);
  { const fi = plane('f2.bottom', 0, [60, 15, 0], [0, 0, -1]); const q = [[50, 0], [70, 0], [70, 30], [50, 30]].map((p) => V(p[0], p[1], 0)); Tr(q[0], q[2], q[1], fi); Tr(q[0], q[3], q[2], fi); }
  rectLines(B, 12, 'f2.top', 'f2.w'); circle(hB, 2, 12, 'f2.top', 'f2.hole'); circle(hB, 2, 4, 'f2.hole', 'f2.hfloor');
  // C: 20 x 30 x 12 with a big through hole d 14
  const Cc = [80, 0, 100, 30], hC = [90, 15];
  ring(plane('f3.top', 12, [82, 15, 12]), 12, Cc, hC, 7);
  wall(cyl('f3.hole', hC, 7, [97, 15, 6]), hC, 7, 12, 0);
  rectLines(Cc, 12, 'f3.top', 'f3.w'); circle(hC, 7, 12, 'f3.top', 'f3.hole'); circle(hC, 7, 0, 'f3.hole', 'f3.bot');
  line([110, 0, 4], [110, 30, 4], 'f4.top', 'f4.ea'); line([130, 0, 12], [130, 30, 12], 'f4.top', 'f4.eb');
  line([110, 0, 4], [130, 0, 12], 'f4.top', 'f4.ec'); line([110, 30, 4], [130, 30, 12], 'f4.top', 'f4.ed'); line([110, 0, 4], [110, 0, 10], 'f4.top', 'f4.ee');
  { const fi = plane('f3.wallx', 0, [80, 15, 6], [-1, 0, 0]); const q = [V(80, 0, 0), V(80, 30, 0), V(80, 30, 12), V(80, 0, 12)]; Tr(q[0], q[1], q[2], fi); Tr(q[0], q[2], q[3], fi); }
  { const fi = plane('f3.wally', 0, [90, 0, 6], [0, -1, 0]); const q = [V(80, 0, 0), V(100, 0, 0), V(100, 0, 12), V(80, 0, 12)]; Tr(q[0], q[1], q[2], fi); Tr(q[0], q[2], q[3], fi); }
  // E: 20 x 30 x 12 with a round boss d 6 on top (z 12 to 16): a thread mill's outside thread
  const E = [140, 0, 160, 30], bE = [150, 15];
  ring(plane('f5.top', 12, [142, 15, 12]), 12, E, bE, 3);
  boss(cyl('f5.boss', bE, 3, [153, 15, 14]), bE, 3, 16, 12);
  disk(plane('f5.btop', 16, [150, 15, 16]), bE, 3, 16);
  sides('f5', E);
  { const fi = plane('f5.bottom', 0, [150, 15, 0], [0, 0, -1]); const q = [[140, 0], [160, 0], [160, 30], [140, 30]].map((p) => V(p[0], p[1], 0)); Tr(q[0], q[2], q[1], fi); Tr(q[0], q[3], q[2], fi); }
  // F: a flange 20 x 30 x 2 floating at z 15 to 17 above block A, so the spun profile has a groove between the boss and it
  { const Fx = [0, 0, 20, 30], z0 = 15, z1 = 17;
    const top = plane('f6.top', z1, [10, 15, z1]), bot = plane('f6.bottom', z0, [10, 15, z0], [0, 0, -1]);
    const q = (z) => [[Fx[0], Fx[1]], [Fx[2], Fx[1]], [Fx[2], Fx[3]], [Fx[0], Fx[3]]].map((p) => V(p[0], p[1], z));
    const a = q(z1), b = q(z0);
    Tr(a[0], a[1], a[2], top); Tr(a[0], a[2], a[3], top); Tr(b[0], b[2], b[1], bot); Tr(b[0], b[3], b[2], bot);
    const ns = [[0, -1, 0], [1, 0, 0], [0, 1, 0], [-1, 0, 0]];
    for (let i = 0; i < 4; i++) { const j = (i + 1) % 4, fi = plane('f6.w' + 'abcd'[i], z0, [(a[i] ? 0 : 0) + (Fx[0] + Fx[2]) / 2, 15, 16], ns[i]); Tr(b[i], b[j], a[j], fi); Tr(b[i], a[j], a[i], fi); }
  }
  // D: a wedge 20 x 30, its top sloping from z 4 (x 110) to z 12 (x 130)
  { const fi = plane('f4.top', 4, [120, 15, 8], [-0.3714, 0, 0.9285]); const q = [V(110, 0, 4), V(130, 0, 12), V(130, 30, 12), V(110, 30, 4)]; Tr(q[0], q[1], q[2], fi); Tr(q[0], q[2], q[3], fi); }
  { const fi = plane('f4.bottom', 0, [120, 15, 0], [0, 0, -1]); const q = [[110, 0], [130, 0], [130, 30], [110, 30]].map((p) => V(p[0], p[1], 0)); Tr(q[0], q[2], q[1], fi); Tr(q[0], q[3], q[2], fi); }
  return { mesh: { positions: pos, indices: idx, triFace }, faces, edges, stats: { bbox: { min: [0, 0, 0], max: [160, 30, 17] } } };
}
const regen = build();
const rect = (x0, y0, x1, y1, id) => ({ t: 'poly', id, close: true, pts: [[x0, y0], [x1, y0], [x1, y1], [x0, y1]] });
const mkSketch = (spec) => {
  const ents = []; let n = 0;
  const Pt = (x, y) => { const id = 'p' + (++n); ents.push({ id, type: 'point', x, y }); return id; };
  for (const s of spec) {
    if (s.t === 'line') ents.push({ id: s.id, type: 'line', p1: Pt(...s.a), p2: Pt(...s.b) });
    else if (s.t === 'circle') ents.push({ id: s.id, type: 'circle', c: Pt(...s.c), r: s.r });
    else if (s.t === 'poly') for (let i = 0; i < s.pts.length; i++) { const a = s.pts[i], b = s.pts[(i + 1) % s.pts.length]; ents.push({ id: s.id + (++n), type: 'line', p1: Pt(...a), p2: Pt(...b) }); }
  }
  return { seq: n + 1, entities: ents, constraints: [] };
};
const sk = mkSketch([rect(100, 40, 130, 70, 'r'), { t: 'circle', id: 'k', c: [115, 55], r: 5 }, { t: 'line', id: 'ol', a: [10, 40], b: [40, 40] }]);
regen.sketches = [{ id: 's1', sketch: sk, frame: { o: [0, 0, 12], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] } }];
const found = D2.loopsOf(sk);
const loopIds = found.loops.map((l) => l.id), chainIds = found.chains.map((l) => l.id);

// ------------------------------------------------------------------ studies
const tools = {
  flat6: T.newTool('flat', { id: 't1', d: 6 }), flat3: T.newTool('flat', { id: 't2', d: 3 }), drill6: T.newTool('drill', { id: 't3', d: 6 }),
  cham: T.newTool('chamfer', { id: 't4' }), face50: T.newTool('face', { id: 't5' }), drill4: T.newTool('drill', { id: 't6', d: 4 }), ball4: T.newTool('ball', { id: 't7', d: 4 }), bull6: T.newTool('bull', { id: 't8', d: 6, cornerR: 1 }), probe: T.newTool('probe', { id: 't9' }),
  tm: T.newTool('threadmill', { id: 't10', d: 5 }), tmRows: T.newTool('threadmill', { id: 't11', d: 5, pitch: 1.25, rows: 3 }), tmP2: T.newTool('threadmill', { id: 't12', d: 8, pitch: 2 }), tmS: T.newTool('threadmill', { id: 't13', d: 2.5 }), tmSRows: T.newTool('threadmill', { id: 't14', d: 2.5, pitch: 0.8, rows: 3 }),
};
const faceRef = (name) => { const f = regen.faces.find((x) => x.name === name); return { name, at: f.at.slice() }; };
const edgeRef = (key0) => { const key = key0.split('|').sort().join('|'); const e = regen.edges.find((x) => x.key === key); if (!e) throw new Error('no edge ' + key); return { faces: key.split('|'), at: e.at.slice() }; };
const cases = [];
let toolsOnce = null;
const fnv = (s) => { let h = 0xcbf29ce484222325n; for (const b of Buffer.from(s, 'utf8')) { h ^= BigInt(b); h = (h * 0x100000001b3n) & 0xffffffffffffffffn; } return h.toString(16); };
function study(ops, setupOver = {}, toolList = Object.values(tools)) {
  const st = C.newStudy();
  st.setup.axis = '+z';
  Object.assign(st.setup, setupOver);
  st.tools = toolList.map((x) => ({ ...x }));
  st.ops = ops;
  return C.readStudy(JSON.parse(JSON.stringify(st)));
}
// the cases are split over two data files (size): `node ... <out.json> b` writes the radial, spiral, flats, multi-axis and turning ones
const SET_B = process.argv[4] === 'b', IN_B = /^(radial|spiral|flats|five|rotary|turn)/;
function addCase(name, ops, setupOver, cell = 1) {
  if (IN_B.test(name) !== SET_B) return;
  let st;
  try { st = study(ops, setupOver); } catch (e) { console.log('SKIP', name, e.message); return; }
  let out;
  try {
    const model = C.machineModel(regen, C.effectiveSetup(st));
    const sim = new S.Sim(model, { cell });
    const prog = P.generateProgram(st, regen, { sim, model, simFor: (m) => new S.Sim(m, { cell }) });
    const text = {};
    for (const post of /^turn/.test(name) ? ['fanuc-lathe', 'linuxcnc-lathe'] : ['grbl', 'fanuc']) { try { text[post] = POST.post(prog, { post, name: 'Case' }).text; } catch (e) { text[post] = '$error ' + e.message; } }
    out = { paths: L.enc(prog.paths.map((p) => ({ ...p, op: undefined, tool: undefined, moves: undefined, breaks: p.breaks ? { n: p.breaks.length, sample: p.breaks.filter((_, i) => i % 25 === 0) } : undefined, nMoves: p.moves.length }))), moves: prog.paths.map((p) => (p.moves.length <= 40 ? L.enc(p.moves) : null)), text: Object.fromEntries(Object.entries(text).map(([k, v]) => [k, { len: v.length, hash: fnv(v), head: v.split('\n').slice(0, 14).join('\n') }])) };
  } catch (e) { out = { error: e.message }; }
  cases.push({ name, study: L.enc({ ...st, tools: '$tools' }), cell, out }); toolsOnce = L.enc(st.tools);
}
const op = (type, tool, geo, params = {}, extra = {}) => C.newOp(type, { id: extra.id || 'o_' + type, tool, geo, params, ...extra });
const E_boss = faceRef('f5.boss');
const A_top = faceRef('f1.top'), A_floor = faceRef('f1.pfloor'), A_hole = faceRef('f1.hole'), B_hole = faceRef('f2.hole'), C_hole = faceRef('f3.hole'), C_top = faceRef('f3.top'), B_top = faceRef('f2.top');

addCase('face', [op('face', 't5', {})]);
addCase('face_y_oneway', [op('face', 't1', {}, { direction: 'y', oneWay: true, stepdown: 2 })]);
addCase('face_long', [op('face', 't5', {}, { direction: 'long', stepover: 0.7 })]);
addCase('pocket_floor', [op('pocket', 't1', { faces: [A_floor] })]);
addCase('pocket_floor_finish', [op('pocket', 't1', { faces: [A_floor] }, { finish: true, leave: 0.3, leaveAxial: 0.2, reliefs: 'dogbone' })]);
addCase('pocket_raster', [op('pocket', 't1', { faces: [A_floor] }, { pattern: 'raster', angle: 20, entry: 'ramp' })]);
addCase('pocket_plunge', [op('pocket', 't1', { faces: [A_floor] }, { entry: 'plunge', stepdown: 1.5 })]);
addCase('pocket_hole', [op('pocket', 't2', { faces: [C_hole] }, { stepdown: 3 })]);
addCase('pocket_keep', [op('pocket', 't1', { faces: [C_hole] }, { middle: 'keep', tabs: 3, tabWidth: 3 })]);
addCase('pocket_keep_tri', [op('pocket', 't1', { faces: [C_hole] }, { middle: 'keep', tabs: 3, tabWidth: 3, tabShape: 'triangle' })]);
addCase('pocket_detail', [op('pocket', 't1', { faces: [A_floor] }, {}, { id: 'main' }), op('pocket', 't2', {}, { stepover: 0.4 }, { id: 'det', restOf: 'main' })]);
addCase('pocket_sketch', [op('pocket', 't1', { sketch: { id: 's1', loops: [loopIds[0]], side: {}, use: {}, depth: 4 } })]);
addCase('contour_outside', [op('contour', 't1', { faces: [A_top] })]);
addCase('contour_tabs', [op('contour', 't1', { faces: [A_top] }, { tabs: 3, tabWidth: 4, tabHeight: 2, stepdown: 4 })]);
addCase('contour_tabs_tri', [op('contour', 't1', { faces: [A_top] }, { tabs: 2, tabWidth: 5, tabHeight: 2, tabShape: 'triangle', stepdown: 4, ramp: true })]);
addCase('contour_lead_line', [op('contour', 't1', { faces: [A_top] }, { leadIn: 'tangent', leadOut: 'square', leadInLen: 4, leadOutLen: 3 })]);
addCase('contour_steady', [op('contour', 't1', { faces: [A_top] }, { steady: true, tabs: 2 })]);
addCase('contour_finish', [op('contour', 't1', { faces: [A_top] }, { finish: 0.3, leave: 0.1, finishFeed: 400, climb: false })]);
addCase('contour_inside_hole', [op('contour', 't2', { faces: [A_hole] }, { side: 'auto' })]);
addCase('contour_on', [op('contour', 't1', { faces: [B_top] }, { side: 'on', holes: true })]);
addCase('contour_edges', [op('contour', 't1', { edges: ['f1.top|f1.wa', 'f1.top|f1.wb', 'f1.top|f1.wc', 'f1.top|f1.wd'].map(edgeRef) }, { tabs: 2, tabAt: [[0, 0.1], [0, 0.6]], startAt: [[0, 0.3]] })]);
addCase('contour_open_edges', [op('contour', 't1', { edges: ['f1.top|f1.wa', 'f1.top|f1.wb'].map(edgeRef) }, { openSide: 'right' })]);
addCase('contour_sketch', [op('contour', 't1', { sketch: { id: 's1', loops: [loopIds[0]], side: {}, use: {}, depth: 3 } }, { side: 'auto', holes: true })]);
addCase('contour_sketch_open', [op('contour', 't1', { sketch: { id: 's1', loops: chainIds.slice(0, 1), side: {}, use: {}, depth: null } })]);
addCase('contour_detail', [op('contour', 't1', { faces: [A_top] }, { tabs: 2 }, { id: 'main' }), op('contour', 't2', {}, {}, { id: 'det', restOf: 'main' })]);
addCase('drill_peck', [op('drill', 't3', { faces: [A_hole] }, { cycle: 'peck', peck: 3 })]);
addCase('drill_all', [op('drill', 't3', {}, { cycle: 'chipbreak', diaMin: 3, diaMax: 7, order: 'x', peck: 2, dwell: 0.5, peckReduce: 0.5 })]);
addCase('drill_diameter', [op('drill', 't3', {}, { cycle: 'drill', diameter: 6 }, { id: 'd1' }), op('drill', 't6', {}, { cycle: 'peck', diameter: 4, breakthrough: 1 }, { id: 'd2' })]);
addCase('drill_chamfer', [op('drill', 't3', { faces: [A_hole, B_hole] }, { cycle: 'drill', chamferDia: 8 })]);
addCase('chamfer', [op('chamfer', 't4', { faces: [A_top] }, { width: 1 })]);
addCase('adaptive', [op('adaptive', 't1', { faces: [A_floor] }, { engagement: 0.25 })]);
addCase('adaptive_drilled', [op('drill', 't3', { faces: [A_hole] }, { cycle: 'drill' }, { id: 'dr' }), op('adaptive', 't2', { faces: [C_hole] }, { engagement: 0.2, entry: 'drilled' })]);
addCase('program_mixed', [op('face', 't5', {}, { stepdown: 1 }, { id: 'm1' }), op('pocket', 't1', { faces: [A_floor] }, {}, { id: 'm2' }), op('contour', 't1', { faces: [A_top] }, { tabs: 2 }, { id: 'm3' }), op('drill', 't3', {}, { cycle: 'peck', diaMin: 5, diaMax: 7 }, { id: 'm4' }), { ...op('chamfer', 't4', { faces: [C_top] }, { width: 0.5 }, { id: 'm5' }), suppressed: true }]);
addCase('errors', [op('pocket', 't1', { faces: [A_top] }, {}, { id: 'e1' }), op('contour', 't1', {}, {}, { id: 'e2' }), op('drill', 't3', {}, {}, { id: 'e3' }), op('chamfer', 't1', { faces: [A_top] }, {}, { id: 'e4' }), op('adaptive', null, { faces: [A_floor] }, {}, { id: 'e5' }), op('pocket', 't1', { faces: [{ name: 'f9.top', at: [0, 0, 0] }] }, {}, { id: 'e6' })]);
addCase('tool_not_fit', [op('pocket', 't1', { faces: [B_hole] }, {}, { id: 'n1' }), op('drill', 't3', { faces: [B_hole] }, { cycle: 'drill' }, { id: 'n2' })]);
addCase('sides_two', [op('contour', 't1', { faces: [A_top] }, { tabs: 2 }, { id: 's1' }), op('pocket', 't1', { faces: [A_floor] }, {}, { id: 's2', side: 'b' })], { sides: { about: 'x', split: null, overlap: 1, pins: [], pinTool: null, pinDepth: 6, pinDia: null } });
addCase('origin_centre', [op('contour', 't1', { faces: [C_top] }, { side: 'auto' })], { origin: 'stock-bottom-centre', stock: { kind: 'cylinder', mode: 'offset', side: 2, top: 1, bottom: 0, size: [100, 100, 30], r: 50, margin: 10, thickness: 6 } });
addCase('tilted', [op('pocket', 't1', { faces: [A_floor] }, {}, { orient: { tilt: 30, turn: 20 } })]);

addCase('parallel_ball', [op('parallel', 't7', {}, { stepover: 0.25 })]);
addCase('parallel_angle', [op('parallel', 't7', {}, { stepover: 0.3, angle: 30, zigzag: false, tolerance: 0.02 })]);
addCase('parallel_slope', [op('parallel', 't7', {}, { stepover: 0.3, slopeFrom: 10, slopeTo: 40 })]);
addCase('parallel_bull_leave', [op('parallel', 't8', {}, { stepover: 0.2, leave: 0.3 })]);
addCase('parallel_flat', [op('parallel', 't1', {}, { stepover: 0.4, angle: 90 })]);
addCase('parallel_bottom', [op('parallel', 't7', {}, { stepover: 0.3, bottom: 6 })]);
addCase('parallel_drill_error', [op('parallel', 't3', {}, {})]);
addCase('parallel_after_rough', [op('face', 't5', {}, { stepdown: 6 }, { id: 'pr1' }), op('parallel', 't7', {}, { stepover: 0.4 }, { id: 'pr2' })]);
addCase('parallel_two_sided', [op('parallel', 't7', {}, { stepover: 0.4 }, { id: 'pt1' })], { sides: { about: 'x', split: null, overlap: 2, pins: [], pinTool: null, pinDepth: 6, pinDia: null } });
const ref = (k, rev) => ({ ...edgeRef(k), ...(rev ? { rev: true } : {}) });
const wedge = (...ks) => ks.map((k) => 'f4.top|f4.' + k).map(edgeRef);
addCase('blend_two_lines', [op('blend', 't7', { edges: wedge('ea', 'eb') }, { stepover: 0.3 })]);
addCase('blend_across', [op('blend', 't7', { edges: wedge('ea', 'eb') }, { stepover: 0.25, along: false, zigzag: false })]);
addCase('blend_rails', [op('blend', 't7', { edges: wedge('ec', 'ed') }, { stepover: 0.3, tolerance: 0.02 })]);
addCase('blend_twisted', [op('blend', 't7', { edges: wedge('ea', 'ed', 'ec', 'eb') }, { stepover: 0.4 })]);
addCase('blend_rev_ticks', [op('blend', 't8', { edges: wedge('ea', 'eb'), lines: [ref('f4.top|f4.eb', true), ref('f4.top|f4.ea', false)] }, { stepover: 0.3, leave: 0.1 })]);
addCase('blend_closed', [op('blend', 't7', { edges: [edgeRef('f1.hole|f1.bot'), edgeRef('f1.pfloor|f1.hole')] }, { stepover: 0.3 })]);
addCase('blend_few', [op('blend', 't7', { edges: wedge('ea') }, {})]);
addCase('blend_none', [op('blend', 't7', {}, {})]);
addCase('blend_branch', [op('blend', 't7', { edges: wedge('ea', 'ec', 'ee') }, {})]);
addCase('blend_mixed', [op('blend', 't7', { edges: [edgeRef('f1.hole|f1.bot'), ...wedge('ea')] }, {})]);
addCase('blend_flat_tool', [op('blend', 't1', { edges: wedge('ea', 'eb') }, {})]);
addCase('rough_rows', [op('rough3d', 't1', {}, { stepover: 0.5, stepdown: 4 })]);
addCase('rough_ball_leave', [op('rough3d', 't7', {}, { stepover: 0.4, stepdown: 3, leave: 0.4, flats: false })]);
addCase('rough_bottom_ramp', [op('rough3d', 't8', {}, { stepover: 0.6, stepdown: 5, bottom: 2, rampAngle: 5, minStock: 0.2 })]);
addCase('rough_keep', [op('rough3d', 't1', {}, { stepover: 0.5, stepdown: 6, keepBeyond: 15 })]);
addCase('rough_even', [op('rough3d', 't1', {}, { stepover: 0.5, clearing: 'even', deepStep: 6, fineStep: 3, evenWidth: 0.2 })]);
addCase('rough_then_rest', [op('rough3d', 't1', {}, { stepover: 0.5, stepdown: 6, leave: 0.6 }, { id: 'rr1' }), op('rest3d', 't2', {}, { stepover: 0.4, stepdown: 2, leave: 0.2 }, { id: 'rr2' })]);
addCase('rest_alone', [op('rest3d', 't2', {}, { stepover: 0.4, stepdown: 3 })]);
addCase('rough_drill_tool', [op('rough3d', 't3', {}, {})]);
addCase('waterline_ball', [op('waterline', 't7', {}, { stepdown: 1.5 })]);
addCase('waterline_ramp', [op('waterline', 't7', {}, { stepdown: 2, between: 'ramp', slopeLimit: 20, lead: 0.5 })]);
addCase('waterline_bull_conv', [op('waterline', 't8', {}, { stepdown: 2.5, climb: false, leave: 0.2, lead: 0 })]);
addCase('waterline_flat_band', [op('waterline', 't1', {}, { stepdown: 3, top: 11, bottom: 3, tolerance: 0.02 })]);
addCase('waterline_none', [op('waterline', 't7', {}, { top: 1, bottom: 5 })]);
addCase('waterline_drill_tool', [op('waterline', 't3', {}, {})]);
addCase('probe_top', [op('probe', 't9', { faces: [A_top] }, {})]);
addCase('probe_walls', [op('probe', 't9', { faces: [faceRef('f3.wallx'), faceRef('f3.wally')] }, { action: 'measure', depth: 4, approach: 1 })]);
addCase('probe_hole_centre', [op('probe', 't9', { faces: [C_hole] }, { approach: 2, over: 3 })]);
addCase('probe_small_hole', [op('probe', 't9', { faces: [A_hole] }, {})]);
addCase('probe_mixed', [op('probe', 't9', { faces: [A_top, faceRef('f3.wallx'), C_hole] }, { approach: 1 })]);
addCase('probe_flat_tool', [op('probe', 't1', { faces: [A_top] }, {})]);
addCase('probe_pick', [op('probe', 't9', {}, {})]);
addCase('probe_bad_face', [op('probe', 't9', { faces: [A_floor, faceRef('f4.top')] }, {})]);
addCase('deburr_chamfer', [op('deburr', 't4', {}, {})]);
addCase('deburr_ball', [op('deburr', 't7', {}, { breakWidth: 0.3, tolerance: 0.02 })]);
addCase('deburr_no_holes', [op('deburr', 't4', {}, { holes: false, breakWidth: 0.4, tipOffset: 1 })]);
addCase('deburr_leave', [op('deburr', 't4', { edges: [edgeRef('f1.top|f1.wa'), edgeRef('f3.top|f3.wb')] }, {})]);
addCase('deburr_sharp', [op('deburr', 't4', {}, { sharp: 100 })]);
addCase('deburr_ball_wide', [op('deburr', 't7', {}, { breakWidth: 2 })]);
addCase('deburr_flat_tool', [op('deburr', 't1', {}, {})]);
addCase('deburr_then_face', [op('deburr', 't4', {}, {}, { id: 'db1' }), op('face', 't5', {}, {}, { id: 'db2' })]);
addCase('scallop_ball', [op('scallop', 't7', {}, { height: 0.05 })]);
addCase('scallop_top', [op('scallop', 't7', {}, { height: 0.08, from: 'top', climb: false })]);
addCase('scallop_bull', [op('scallop', 't8', {}, { height: 0.05, leave: 0.2, slopeFrom: 5 })]);
addCase('scallop_flat', [op('scallop', 't1', {}, {})]);

const B_hole_ = B_hole;
addCase('bore_hole', [op('bore', 't1', { faces: [C_hole] }, { diameter: 15 })]);
addCase('bore_through_finish', [op('bore', 't1', { faces: [C_hole] }, { diameter: 14.4, finishAllow: 0.2, springPass: true, climb: true, breakthrough: 2 })]);
addCase('bore_all', [op('bore', 't2', {}, { diaMin: 5, diaMax: 15, stepover: 0.3, pitch: 0.8 })]);
addCase('bore_blind', [op('bore', 't2', { faces: [B_hole] }, { diameter: 4.4, springPass: true, bottomOff: 0.5 })]);
addCase('bore_bull', [op('bore', 't8', { faces: [C_hole] }, { finishAllow: 0.3 })]);
addCase('bore_errors', [op('bore', 't3', { faces: [C_hole] }, {}, { id: 'b1' }), op('bore', 't1', {}, {}, { id: 'b2' }), op('bore', 't1', { faces: [B_hole] }, {}, { id: 'b3' }), op('bore', 't1', { faces: [C_hole] }, { diameter: 10 }, { id: 'b4' }), op('bore', 't1', {}, { diaMin: 8, diaMax: 7 }, { id: 'b5' }), op('bore', 't1', {}, { diaMin: 30 }, { id: 'b6' }), op('bore', 't2', { faces: [A_top] }, {}, { id: 'b7' })]);
addCase('bore_deep', [op('bore', 't2', { faces: [C_hole] }, { diameter: 14.5, top: 12, bottom: -4 })]);
addCase('thread_inside', [op('threadmill', 't10', { faces: [C_hole] }, { diameter: 16, pitch: 2 })]);
addCase('thread_inside_left', [op('threadmill', 't10', { faces: [C_hole] }, { diameter: 15, pitch: 1.5, hand: 'left', climb: true, springPass: true, passes: 3, length: 6 })]);
addCase('thread_small_hole', [op('threadmill', 't10', { faces: [A_hole] }, { diameter: 8, pitch: 1.25 })]);
addCase('thread_blind', [op('threadmill', 't13', { faces: [B_hole] }, { diameter: 5, pitch: 0.8, length: 20 })]);
addCase('thread_rows', [op('threadmill', 't11', { faces: [C_hole] }, { diameter: 16, pitch: 1.25 })]);
addCase('thread_rows_blind', [op('threadmill', 't14', { faces: [B_hole] }, { diameter: 5, pitch: 0.8, length: 20 })]);
addCase('thread_outside', [op('threadmill', 't10', { faces: [E_boss] }, { diameter: 6.5, pitch: 1 })]);
addCase('thread_outside_left', [op('threadmill', 't10', { faces: [E_boss] }, { diameter: 6, pitch: 0.75, hand: 'left', climb: true, passes: 2, springPass: true })]);
addCase('thread_boss_big_warn', [op('threadmill', 't10', { faces: [E_boss] }, { diameter: 4, pitch: 0.5 })]);
addCase('thread_errors', [op('threadmill', 't1', { faces: [C_hole] }, { diameter: 16, pitch: 2 }, { id: 'h1' }), op('threadmill', 't10', {}, { diameter: 16, pitch: 2 }, { id: 'h2' }), op('threadmill', 't10', { faces: [C_hole] }, {}, { id: 'h3' }), op('threadmill', 't12', { faces: [C_hole] }, { diameter: 16, pitch: 1.5 }, { id: 'h4' }), op('threadmill', 't10', { faces: [C_hole] }, { diameter: 14, pitch: 2 }, { id: 'h5' }), op('threadmill', 't10', { faces: [E_boss] }, { diameter: 6, pitch: 5 }, { id: 'h6' }), op('threadmill', 't10', { faces: [E_boss] }, { diameter: 3, pitch: 0.5 }, { id: 'h7' }), op('threadmill', 't10', { faces: [A_top] }, { diameter: 6, pitch: 1 }, { id: 'h8' }), op('threadmill', 't12', { faces: [C_hole] }, { diameter: 16, pitch: 2 }, { id: 'h9' })]);
addCase('thread_big_tool', [op('threadmill', 't12', { faces: [A_hole] }, { diameter: 8, pitch: 2 })]);
addCase('radial_ball', [op('radial', 't7', {}, { stepover: 0.2 })]);
addCase('radial_params', [op('radial', 't7', {}, { centerX: 20, centerY: 15, radiusIn: 4, radiusOut: 30, spokeAngle: 15, startAngle: 30, sweepAngle: 200, radialDir: 'zigzag', tolerance: 0.05, leave: 0.1 })]);
addCase('radial_in', [op('radial', 't8', {}, { centerX: 90, centerY: 15, radiusOut: 20, radialDir: 'in', spokeAngle: 30 })]);
addCase('radial_errors', [op('radial', 't7', {}, { radiusIn: 50, radiusOut: 10 }, { id: 'r1' }), op('radial', 't7', {}, { spokeAngle: 0.001, radiusOut: 1000 }, { id: 'r2' })]);
addCase('spiral_ball', [op('spiral', 't7', {}, { stepover: 0.3 })]);
addCase('spiral_params', [op('spiral', 't7', {}, { centerX: 90, centerY: 15, radiusIn: 6, radiusOut: 18, climb: false, spiralDir: 'in', tolerance: 0.05, stepover: 0.4 })]);
addCase('spiral_bull', [op('spiral', 't8', {}, { centerX: 20, centerY: 15, radiusOut: 25, stepover: 0.5 })]);
addCase('spiral_errors', [op('spiral', 't7', {}, { radiusIn: 5, radiusOut: 4 }, { id: 's1' }), op('spiral', 't7', {}, { stepover: 0.02, radiusOut: 100000 }, { id: 's2' })]);
addCase('flats_all', [op('flats', 't1', {}, {})]);
addCase('flats_bull', [op('flats', 't8', {}, { leave: 0.2, leaveAxial: 0.1, stepover: 0.5 })]);
addCase('flats_small', [op('flats', 't2', {}, { rampAngle: 5, feedHeight: 1 })]);
addCase('flats_after_pocket', [op('pocket', 't1', { faces: [A_floor] }, { finish: false }, { id: 'fp' }), op('flats', 't2', {}, {}, { id: 'ff' })]);
addCase('flats_ball_error', [op('flats', 't7', {}, {})]);
addCase('flats_big_tool', [op('flats', 't5', {}, {})]);
const KIN = (kin, more = {}) => ({ machine: { ...C.newStudy().setup.machine, kin, ...more } });
addCase('five_ball', [op('five', 't7', {}, { stepover: 0.5, tolerance: 0.05 })], KIN('ac'));
addCase('five_params', [op('five', 't7', {}, { stepover: 0.5, tolerance: 0.1, angle: 30, lean: 8, towardNormal: 0.6, maxTilt: 40, zigzag: true, leave: 0.1, bottom: 2 })], KIN('bc', { tcp: true }));
addCase('five_no_kin', [op('five', 't7', {}, { stepover: 0.5, tolerance: 0.1 })]);
addCase('five_flat_error', [op('five', 't1', {}, {})], KIN('ac'));
addCase('five_after_face', [op('face', 't5', {}, {}, { id: 'fv1' }), op('five', 't7', {}, { stepover: 0.5, tolerance: 0.1, lean: 0 }, { id: 'fv2' })], KIN('ac'));
addCase('rotary_along', [op('rotary', 't7', {}, { stepover: 0.5, tolerance: 0.1 })], KIN('a'));
addCase('rotary_around', [op('rotary', 't7', {}, { pattern: 'around', stepover: 0.5, tolerance: 0.1, zigzag: true })], KIN('a'));
addCase('rotary_range', [op('rotary', 't7', {}, { xFrom: 75, xTo: 105, angleFrom: -30, angleTo: 90, stepover: 0.5, tolerance: 0.1, leave: 0.1, axisY: 15, axisZ: 0 })], KIN('a', { pivot: [0, 15, 0] }));
addCase('rotary_pivot_warn', [op('rotary', 't7', {}, { xFrom: 0, xTo: 40, stepover: 0.5, tolerance: 0.1 })], KIN('a', { pivot: [0, 3, 3] }));
addCase('rotary_errors', [op('rotary', 't1', {}, {}, { id: 'ro1' }), op('rotary', 't7', {}, { xFrom: 5, xTo: 5 }, { id: 'ro2' }), op('rotary', 't7', {}, { angleFrom: 10, angleTo: 10 }, { id: 'ro3' })], KIN('a'));
const LATHE = { stock: { ...C.newStudy().setup.stock, kind: 'cylinder', r: 90 } };
const lathe = (more = {}) => ({ ...LATHE, ...more });
tools.turn = T.newTool('turn', { id: 't20' }); tools.groove = T.newTool('groove', { id: 't21', d: 2 }); tools.groove2 = T.newTool('groove', { id: 't22', d: 4, cornerR: 0.4 }); tools.tdrill = T.newTool('drill', { id: 't23', d: 8 });
addCase('turn_face', [op('turnface', 't20', {})], lathe());
addCase('turn_face_box', [op('turnface', 't20', {}, { stepdown: 0.5, past: 1, leave: 0.2 })]);
addCase('turn_rough', [op('turnrough', 't20', {})], lathe());
addCase('turn_rough_params', [op('turnrough', 't20', {}, { depth: 3, leave: 0.5, stopZ: -8, pullout: 1, clearance: 3 })], lathe());
addCase('turn_finish', [op('turnfinish', 't20', {})], lathe());
addCase('turn_finish_params', [op('turnfinish', 't20', {}, { leave: 0.1, stopZ: -10, tolerance: 0.05, feedFactor: 0.7 })], lathe());
addCase('turn_groove', [op('turngroove', 't21', {})], lathe());
addCase('turn_groove_peck', [op('turngroove', 't22', {}, { peck: 2, minDepth: 1, leave: 0.1, zFrom: -1, zTo: -9 })], lathe());
addCase('turn_groove_finish', [op('turngroovefinish', 't21', {})], lathe());
addCase('turn_groove_finish2', [op('turngroovefinish', 't22', {}, { overlap: 0.3, minDepth: 1, leave: 0.05 })], lathe());
addCase('turn_part', [op('turnpart', 't21', {})], lathe());
addCase('turn_part_peck', [op('turnpart', 't22', {}, { z: -6, peck: 3, past: 1 })], lathe());
addCase('turn_thread', [op('turnthread', 't20', {}, { diameter: 6, pitch: 1, length: 8 })], lathe());
addCase('turn_thread_params', [op('turnthread', 't20', {}, { diameter: 12, pitch: 1.5, length: 12, passes: 5, spring: 2, depth: 0.8, zStart: 5 })], lathe());
addCase('turn_drill', [op('turndrill', 't23', {}, { depth: 10 })], lathe());
addCase('turn_drill_peck', [op('turndrill', 't23', {}, { depth: 40, peck: 5 })], lathe());
addCase('turn_program', [op('turnface', 't20', {}, {}, { id: 'tp1' }), op('turnrough', 't20', {}, {}, { id: 'tp2' }), op('turnfinish', 't20', {}, {}, { id: 'tp3' }), op('turngroove', 't21', {}, {}, { id: 'tp4' }), op('turnthread', 't20', {}, { diameter: 6, pitch: 1, length: 8 }, { id: 'tp5' }), op('turnpart', 't21', {}, {}, { id: 'tp6' })], lathe());
addCase('turn_errors', [op('turnface', 't21', {}, {}, { id: 'te1' }), op('turngroove', 't20', {}, {}, { id: 'te2' }), op('turndrill', 't20', {}, {}, { id: 'te3' }), op('turngroove', 't21', {}, { zFrom: 3, zTo: 10 }, { id: 'te4' }), op('turnthread', 't20', {}, { diameter: 1, pitch: 1, length: 8, depth: 2 }, { id: 'te5' }), op('turnthread', 't20', {}, { diameter: 6, pitch: 1, length: 8, zStart: -3 }, { id: 'te6' }), op('turngroovefinish', 't21', {}, { zFrom: 8, zTo: 8.5 }, { id: 'te7' })], lathe());
writeFileSync(process.argv[3], JSON.stringify({ regen, tools: toolsOnce, cases }));
console.log(cases.length, 'cases,', JSON.stringify({ regen, tools: toolsOnce, cases }).length, 'bytes');

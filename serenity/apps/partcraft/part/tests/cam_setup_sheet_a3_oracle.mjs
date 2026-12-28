// The Node oracle for cam-setup-sheet.js (PartCraft 0.17.0): sheetData and sheetHtml on programs the unchanged generateProgram writes
// (drills, chamfers, a face cut: one or two sides, tool changes, inch units, fixtures, pins) and on hand-edited copies of them (manual and
// probe operations, lathe speeds, warnings, errors left out, tilted frames, cylinder stock, hostile text), the part-units helpers
// (num, sentence, markOf, isMm) and the i18n helpers (locale, isRtl) it uses. The solids are the ones of cam_program_a3_oracle.mjs.
//   node tests/cam_setup_sheet_a3_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_setup_sheet_a3_oracle.json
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

const SS = await L.imp('cam-setup-sheet.js'), PU = await L.imp('part-units.js'), I18 = await L.imp('i18n.js');
const op = (type, tool, geo, params = {}, extra = {}) => C.newOp(type, { id: extra.id || 'o_' + type, tool, geo, params, ...extra });
const A_hole = faceRef('f1.hole'), B_hole = faceRef('f2.hole'), A_top = faceRef('f1.top');
function study(ops, setupOver = {}) {
  const st = C.newStudy();
  st.setup.axis = '+z';
  Object.assign(st.setup, setupOver);
  st.tools = Object.values(tools).map((x) => ({ ...x }));
  st.ops = ops;
  return C.readStudy(JSON.parse(JSON.stringify(st)));
}
function program(st) {
  const setup = C.effectiveSetup(st);
  const model = C.machineModel(regen, setup);
  const sim = new S.Sim(model, { cell: 1 });
  const prog = P.generateProgram(st, regen, { sim, model, simFor: (m) => new S.Sim(m, { cell: 1 }) });
  return { prog, setup, model };
}
const fnv = (s) => { let h = 0xcbf29ce484222325n; for (const b of Buffer.from(s, 'utf8')) { h ^= BigInt(b); h = (h * 0x100000001b3n) & 0xffffffffffffffffn; } return h.toString(16); };
const clone = (v) => JSON.parse(JSON.stringify(v));
// what the Manufacture workspace hands over (ws-manufacture.js doSheet)
function resultOf(st) {
  const { prog, setup } = program(st);
  return { st, result: { paths: prog.paths.map((p) => ({ ...p, sim: p.sim ? { gouges: p.sim.gouges } : undefined })), stock: prog.model.stock, partBox: regen.stats.bbox, origin: prog.model.origin || [0, 0, 0], time: S.cycleTime(prog, setup) } };
}
const plain = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? null : x)));   // undefined as null, as the Rust side reads it
const cases = L.cases;
function sheet(name, st, result, opts = {}, namer = false) {
  const o = { ...opts };
  if (namer) o.toolName = (x) => 'N' + x.number + (x.name ? '/' + x.name : '');
  let out;
  try { out = { ok: plain(SS.sheetData(st, result, o)) }; } catch (e) { out = { error: e.message }; }
  cases.push({ fn: 'sheetData', input: { name, study: JSON.parse(JSON.stringify({ setup: st.setup, tools: st.tools.filter((x) => x.id === 't1') })), result: JSON.parse(JSON.stringify(result)), opts: JSON.parse(JSON.stringify(opts)), namer }, out: L.enc(out) });
  return out.ok;
}
const strip = (h) => h.replace(/<style>[\s\S]*<\/style>/, '<style></style>');
function html(name, data, pictures, locale) {
  let out;
  try { const h = SS.sheetHtml(clone(data), { pictures: pictures || [] }); out = { ok: { len: h.length, hash: fnv(h), css: fnv(h.match(/<style>([\s\S]*)<\/style>/)[1]), text: strip(h) } }; } catch (e) { out = { error: e.message }; }
  cases.push({ fn: 'sheetHtml', input: { name, data: clone(data), pictures: pictures || [] }, out });
}
const both = (name, st, result, opts = {}, pictures, namer) => { const d = sheet(name, st, result, opts, namer); if (d) html(name, d, pictures); return d; };

const base = resultOf(study([op('drill', 't3', { faces: [A_hole, B_hole] }, { cycle: 'peck', peck: 3 }, { id: 'd1' }), op('chamfer', 't4', { faces: [A_top] }, { width: 1 }, { id: 'c1' }), op('drill', 't3', { faces: [B_hole] }, { cycle: 'drill' }, { id: 'd2' })]));
const OPTS = { partName: 'Bracket', date: '2026-12-28', material: 'Aluminium 6061', control: 'Fanuc', machine: 'VMC-1' };
const PNG = 'data:image/png;base64,iVBORw0KGgo=';
const pics = [{ src: PNG, caption: 'Top <view>' }, { src: 'javascript:alert(1)', caption: 'bad' }, { src: PNG + '"onerror=1', caption: 'worse' }];
both('basic', base.st, base.result, OPTS);
both('basic_pics', base.st, base.result, OPTS, pics);
both('basic_namer', base.st, base.result, OPTS, null, true);
for (const [k, u] of Object.entries({ mm: { unit: 'mm' }, in: { unit: 'in' }, infrac: { unit: 'in', style: 'fraction', step: 16 }, ftin: { unit: 'ftin', style: 'fraction', step: 8 } })) both('units_' + k, base.st, base.result, { ...OPTS, units: u });
both('hostile_text', base.st, base.result, { partName: '<script>alert("x")</script> & \'q\'', date: 5, note: 'line1\nline2 <b>', findings: ['a & b', '<i>', 7], stale: true, units: { unit: 'in' } });
both('note_from_setup', study([op('drill', 't3', { faces: [A_hole] }, {})], { note: 'from setup' }) && { ...base.st, setup: { ...base.st.setup, note: 'Setup note' } }, base.result, {});
both('flagged', base.st, base.result, { ...OPTS, flagged: ['c1'] });
{
  // hand-edited copies of the paths
  const mut = (f) => { const r = clone(base.result), st = clone(base.st); f(r, st); return { r, st }; };
  const P0 = (r) => r.paths;
  let m = mut((r) => { r.paths[0].kind = 'manual'; r.paths[0].lines = ['G4 P1', 'M0']; r.paths[0].moves = []; });
  both('manual_lines', m.st, m.r, OPTS);
  m = mut((r) => { r.paths[0].kind = 'manual'; r.paths[0].moves = []; r.paths[0].lines = undefined; r.paths[0].op.lines = ['X', 'Y', 'Z']; r.paths[1].error = 'boom'; });
  both('manual_oplines_and_error', m.st, m.r, OPTS);
  m = mut((r) => { r.paths[0].kind = 'probe'; r.paths[0].speeds = { probe: true, feed: 100 }; r.paths[1].suppressed = true; });
  both('probe_suppressed', m.st, m.r, OPTS);
  m = mut((r) => { r.paths[0].speeds = { lathe: true, css: 180, rpm: 900, feed: 0.2 }; r.paths[1].speeds = { lathe: true, rpm: 1200, feed: 0.15 }; });
  both('lathe_speeds', m.st, m.r, { ...OPTS, units: { unit: 'in' } });
  m = mut((r) => { r.paths[0].info = { cycle: 'tap', pitch: 1.5, order: 'x' }; r.paths[1].info = { chamferDepth: 1.2, order: 'near' }; r.paths[1].op.params.chamferDia = 8; });
  both('info_cycle_chamfer', m.st, m.r, OPTS);
  m = mut((r) => { r.paths[0].op.params.clearing = 'even'; r.paths[0].info = { evenWidth: 2.5, deepStep: 1.5 }; r.paths[1].op.params.stepover = 0.4; r.paths[2].op.params.engagement = 0.25; r.paths[2].op.params.stepdown = 2; });
  both('even_stepover', m.st, m.r, OPTS);
  m = mut((r) => { r.paths[0].warnings = ['too deep', 'again', 'third']; r.paths[1].warnings = ['too deep']; r.paths[2].sim = { gouges: 3 }; r.paths[2].tilted = true; r.paths[1].frame = { Q: [0, 0, 0, 1] }; });
  both('warnings_tilted', m.st, m.r, { ...OPTS, units: { unit: 'in' } });
  m = mut((r) => { r.time.plain = 40.4; r.time.perOp = { d1: 7.6, c1: 11.7, d2: 3.3 }; r.time.seconds = 3700.4; });
  both('time_plain_hours', m.st, m.r, OPTS);
  m = mut((r) => { delete r.time; });
  both('no_time', m.st, m.r, OPTS);
  m = mut((r) => { r.stock = { kind: 'cylinder', r: 20, min: [-20, -20, -2], max: [20, 20, 30] }; r.partBox = { min: [-5, -5, 0], max: [5, 5, 25] }; });
  both('cylinder_stock', m.st, m.r, OPTS);
  m = mut((r) => { r.partBox = { min: [2, 2, 0], max: [158, 28, 17] }; r.stock = { kind: 'box', min: [0, 0, -1], max: [160, 30, 19] }; });
  both('margins_even', m.st, m.r, OPTS);
  m = mut((r) => { r.partBox = { min: [2, 3, 0], max: [150, 28, 17] }; r.stock = { kind: 'box', min: [0, 0, -1], max: [160, 30, 19] }; });
  both('margins_uneven', m.st, m.r, { ...OPTS, units: { unit: 'in' } });
  m = mut((r) => { r.partBox = null; });
  both('no_partbox', m.st, m.r, OPTS);
  m = mut((r, st) => { r.origin = [10, 5, 2]; st.setup.fixtures = [{ id: 'v', kind: 'vise', name: '', x: 20, y: 15, z: -3, turn: 0, jawW: 100, jawH: 40, jawT: 20, opening: 60, base: 50 }, { id: 'c', kind: 'clamp', name: 'Strap <1>', x: 0, y: 0, z: 0, turn: 33.12345, l: 60, w: 20, h: 12, boltD: 10, boltH: 20 }, { id: 'b', kind: 'block', name: 'Blk', x: 5, y: 6, z: 7, turn: 0, l: 40, w: 40, h: 20 }]; });
  both('fixtures', m.st, m.r, { ...OPTS, units: { unit: 'in' } });
  m = mut((r, st) => { st.setup.fixtures = [{ id: 'v', kind: 'rack', x: 1, y: 2, z: 3 }]; });
  both('fixtures_bad_kind', m.st, m.r, OPTS);
  // two sides
  m = mut((r, st) => {
    st.setup.sides = { about: 'x', pinTool: 't1', pinDia: 6, pinDepth: 5, overlap: 1, pins: [[10, 5], [150, 15], [20, 15]] };
    r.paths[1].op.side = 'b'; r.paths[2].op.side = 'b';
    r.time.sides = { a: 20.2, b: 15.7 }; r.time.plainSides = { a: 19.4, b: 14.9 };
  });
  both('two_sides', m.st, m.r, OPTS);
  m = mut((r, st) => { st.setup.sides = { about: 'y', pinTool: 'zz', pins: [[10, 5]] }; r.paths[0].op.side = 'b'; r.paths[1].op.side = 'b'; r.paths[2].op.side = 'b'; });
  both('two_sides_b_only_y', m.st, m.r, { ...OPTS, units: { unit: 'ftin', style: 'fraction', step: 16 } });
  m = mut((r, st) => { st.setup.sides = { about: 'x', pins: [], pinDepth: null }; });
  both('sides_no_pins', m.st, m.r, OPTS);
  m = mut((r, st) => { for (const p of r.paths) p.moves = []; });
  both('nothing_written', m.st, m.r, OPTS);
  m = mut((r, st) => { st.setup.machine.toolChange = 0; r.paths[0].tool = { ...r.paths[0].tool, holder: { name: 'ER32', stickout: 40 } }; r.paths[1].tool = { ...r.paths[1].tool, name: 'Custom <cutter>', holder: { stickout: 22 }, kind: 'mystery' }; r.paths[2].tool = { ...r.paths[2].tool, kind: 'ball', d: 7, flutes: 3 }; });
  both('tool_rows', m.st, m.r, OPTS);
  m = mut((r, st) => { st.setup.coolant = 'mist'; r.paths[1].op.params.tabs = 1; });
  both('coolant_mist', m.st, m.r, OPTS);
  m = mut((r, st) => { st.setup.coolant = 'off'; r.paths = [r.paths[0], r.paths[0]]; });
  both('same_op_two_places', m.st, m.r, OPTS);
}
// part-units helpers
const units = [null, { unit: 'mm' }, { unit: 'in' }, { unit: 'ftin', style: 'fraction', step: 16 }];
const kinds = ['len', 'feed', 'speed', 'cm3', 'area', 'vol'];
for (const u of units) {
  for (const k of kinds) for (const v of [0, -2.5, 12.7, 1234.5678, 1e-7, NaN]) for (const dp of k === 'len' ? [3, 1] : [3]) L.run('num', { v, k, u, dp }, () => PU.num(v, k, u, dp));
  L.run('markOf', { u }, () => PU.markOf(u)); L.run('isMm', { u }, () => PU.isMm(u)); L.run('isImperial', { u }, () => PU.isImperial(u));
}
const sentences = ['12 × 8 mm', '0.5 mm/tooth', '180 m/min', 'Feed (mm/min)', '3, 4 – 5 mm²', '1 to 2 mm³', 'cm³ and 5 cm³ 7 mm', 'abc12 mm', '1.5.5 mm', 'x 5 mmm', '5 mm,', '-3 mm/min -4 mm', '5мм 7 مم', '10 mm/tooth', '2 × 3 × 4 m/min', '3 mm × 4', 'a_5 mm', 'm/min', '', '5  mm', '12 mm-ish', '1 – 2 – 3 cm³'];
for (const u of units) for (const text of sentences) { L.run('sentence', { text, u }, () => PU.sentence(text, u)); L.run('words', { text, u }, () => PU.words(text, u)); }
for (const loc of ['ar', 'he-IL', 'en', 'es-MX', 'fa', '', 'yi', 'arc', 'ar-EG', 'xx', 'AR']) L.run('isRtl', { loc }, () => I18.isRtl(loc));
L.run('locale', {}, () => I18.locale());
// sentence is the only one that uses `words` of part-units: it is exported there too
writeFileSync(process.argv[3], JSON.stringify(cases));
console.log(cases.length, 'cases,', JSON.stringify(cases).length, 'bytes');

// Node oracle for elev-edit.js (BimCraft 0.17.0): node tests/fp20b3_elev_edit_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
// model-ops.js, ifc-util.js and the model readers are replaced by small stand-ins that record the edit asked for; the geometry, the
// notes and the dimensions are the JavaScript itself.
import path from 'node:path'; import fs from 'node:fs'; import os from 'node:os'; import { pathToFileURL } from 'node:url';
import { clean } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const tmp = (n, s) => { const f = path.join(os.tmpdir(), `fp20b3-${process.pid}-${n}.mjs`); fs.writeFileSync(f, s); return pathToFileURL(f).href; };
const mk = "const mk = (rec) => Object.assign(() => rec, rec);";
const OPS = tmp('ops', `${mk}
export const op = (fn) => fn;
export const changeWall = (guid, change) => mk({ op: 'changeWall', guid, change });
export const changeOpening = (guid, change) => mk({ op: 'changeOpening', guid, change });
export const changeLevel = (guid, change) => mk({ op: 'changeLevel', guid, change });
export const newLevel = (change) => mk({ op: 'newLevel', change });
export const drawWalls = (change) => mk({ op: 'drawWalls', change });
export const placeOpening = (change) => mk({ op: 'placeOpening', change });
export const changeDerived = (guids, change) => mk({ op: 'changeDerived', guid: guids[0], change });
export const removeElements = (o) => mk({ op: 'removeElements', ...o });`);
const BEAMS = tmp('beams', `${mk}
export const readBeams = (w) => w.beams;
export const changeBeam = (guid, change) => mk({ op: 'changeBeam', guid, change });
export const removeBeams = (guids) => mk({ op: 'removeBeams', guids });`);
const COLS = tmp('cols', `${mk}
export const readColumns = (w) => w.columns;
export const changeColumn = (guid, change) => mk({ op: 'changeColumn', guid, change });
export const removeColumns = (guids) => mk({ op: 'removeColumns', guids });`);
const STAIR = tmp('stair', `${mk}
export const readStairs = (w) => w.stairs;
export const stairHeight = (w, st) => ({ height: st._h });
export const stairLayout = () => ({ outline: [] });
export const changeStair = (guid, change) => mk({ op: 'changeStair', guid, change });
export const removeStairs = (guids) => mk({ op: 'removeStairs', guids });
export const stairErrorKey = () => '';`);
const MODEL = tmp('model', 'export class ModelWriter { constructor(W) { Object.assign(this, W); } }');
const LEVELS = tmp('levels', 'export const readLevels = (w) => w.levels;');
const SLABS = tmp('slabs', 'export const readDerived = (w) => w.derived;');
const PIN = tmp('pin', 'export const pinGuardProps = () => {};');
const IFC = tmp('ifc', 'export const ids = () => [1];');
const rep = { 'model-ops.js': OPS, 'model-beams.js': BEAMS, 'model-columns.js': COLS, 'res-stair.js': STAIR, 'model-write.js': MODEL, 'model-levels.js': LEVELS, 'model-slabs.js': SLABS, 'pin-core.js': PIN, 'ifc-util.js': IFC };
let src = fs.readFileSync(path.join(APP, 'elev-edit.js'), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${rep[f] || pathToFileURL(path.join(APP, f)).href}'`);
const E = await import(tmp('elev-edit', src));

const cases = [];
const REFS = {};
const shrink = (a) => { const j = JSON.stringify(a); for (const [n, v] of Object.entries(REFS)) if (JSON.stringify(v) === j) return { $ref: n }; return a; };
const rec = (fn, args, f) => { let out; try { out = clean(f(...JSON.parse(JSON.stringify(args)))); } catch (e) { out = { $throws: true, key: e.key ?? null }; } cases.push({ fn, args: args.map(shrink), out }); };
const LV = [{ id: 1, guid: 'L1', name: 'Ground', elevation: 0, height: 3000 }, { id: 2, guid: 'L2', name: 'First', elevation: 3200, height: 2800 }, { id: 3, guid: 'L3', name: 'Roof', elevation: 6000, height: 0 }];
const LV2 = [{ id: 5, guid: 'M1', name: 'Slab', elevation: -450, height: 3000 }, { id: 6, guid: 'M2', name: 'Up', elevation: 2400 }];
const SEC = [{ guid: 'A'.repeat(22), storey: 2, a: [0, 2000], b: [8000, 2000], look: 'left', depth: 5000 }, { guid: 'B'.repeat(22), storey: 1, a: [1000, 0], b: [1000, 6000], look: 'right', depth: 0 }, { guid: 'C'.repeat(22), storey: 9, a: [0, 0], b: [3000, 4000], look: 'left', depth: 0, points: [[0, 0], [3000, 0], [3000, 4000]] }];
const CAL = [{ id: 'callout-1', parent: 'section:' + 'A'.repeat(22) }, { id: 'callout-2', parent: 'callout:callout-1' }, { id: 'callout-3', parent: 'elevation:north' }, { id: 'callout-4', parent: 'plan:L1' }, { id: 'callout-5', parent: 'callout:callout-9' }, { id: 'callout-6', parent: 'section:' + 'Z'.repeat(22) }];
const KEYS = ['elevation:north', 'elevation:east', 'elevation:south', 'elevation:west', 'elevation:up', 'section:' + 'A'.repeat(22), 'section:' + 'B'.repeat(22), 'section:' + 'C'.repeat(22), 'section:short', 'section:' + 'Q'.repeat(22), 'callout:callout-1', 'callout:callout-2', 'callout:callout-3', 'callout:callout-4', 'callout:callout-5', 'callout:callout-6', 'callout:callout-99', 'unrolled:unrolled-12', 'plan:L1', '', 'callout:x'];
for (const k of KEYS) { rec('isEditView', [k], (x) => E.isEditView(x)); for (const [lv, name] of [[LV, 'a'], [LV2, 'b'], [[], 'c']]) rec('frameOf', [k, lv, SEC, CAL], (a, b, c, d) => E.frameOf(a, { levels: b, sections: c, callouts: d })); }
const FR = ['elevation:north', 'elevation:east', 'section:' + 'A'.repeat(22), 'section:' + 'B'.repeat(22), 'section:' + 'C'.repeat(22), 'callout:callout-2'];
const frame = (k, lv = LV) => E.frameOf(k, { levels: lv, sections: SEC, callouts: CAL });
const wall = (id, guid, a, b, storey, o = {}) => ({ id, guid, a, b, storey, t: 200, height: 2700, baseOffset: 0, ...o });
const SNAP = {
  levels: LV,
  walls: [wall(1, 'w1', [0, 0], [6000, 0], 1), wall(2, 'w2', [6000, 0], [6000, 4000], 1), wall(3, 'w3', [6000, 4000], [0, 4000], 1, { baseOffset: 100, height: 0 }), wall(4, 'w4', [0, 4000], [0, 0], 1), wall(5, 'w5', [0, 2000], [8000, 2000], 2, { height: 2500 }), wall(6, 'w6', [0, 500], [0, 500.4], 1), wall(7, 'w7', [1000, 100], [1000, 5000], 2), wall(8, 'w8', [100, 0], [5000, 300], 1), wall(9, 'w9', [6000, 1000], [0, 1000], 3)],
  openings: [{ guid: 'o1', wall: 1, kind: 'door', offset: 500, width: 900, height: 2100, sill: 0 }, { guid: 'o2', wall: 3, kind: 'window', offset: 1000, width: 1200, height: 1200, sill: 900 }, { guid: 'o3', wall: 2, kind: 'window', offset: 200, width: 900, height: 900 }, { guid: 'o4', wall: 77, kind: 'door', offset: 0, width: 800, height: 2000 }, { guid: 'o5', wall: 5, kind: 'window', offset: 100, width: 700, height: 600, sill: 1000 }, { guid: 'o6', wall: 4, kind: 'door', offset: 100, width: 800, height: 2000 }],
  beams: [{ guid: 'b1', storey: 1, a: [0, 0], b: [6000, 0], width: 200, top: 2700, depth: 400, endRise: 0 }, { guid: 'b2', storey: 1, a: [0, 0], b: [0, 4000], width: 300, top: 2600, depth: 0, endRise: -200 }, { guid: 'b3', storey: 2, a: [100, 100], b: [4000, 900], width: 250, top: 2500, depth: 300, endRise: 300, bulge: 0.2 }, { guid: 'b4', storey: 1, a: [10, 10], b: [10, 10.2], width: 100, top: 100 }, { guid: 'b5', storey: 9, a: [0, 0], b: [100, 0], top: 1 }, { guid: 'b6', storey: 2, a: [-3000, 2200], b: [9000, 2300], width: 200, top: 2500 }],
  columns: [{ guid: 'c1', storey: 1, at: [0, 0], width: 300, depth: 300, shape: 'rect', angle: 0, h: 2700, baseOffset: 0 }, { guid: 'c2', storey: 1, at: [6000, 0], width: 400, shape: 'round', h: 3000, baseOffset: -100 }, { guid: 'c3', storey: 2, at: [3000, 2000], width: 300, depth: 500, shape: 'rect', angle: 30, h: 2500 }, { guid: 'c4', storey: 8, at: [0, 0], width: 1, h: 1 }, { guid: 'c5', storey: 1, at: [900, 5900], width: 300, shape: 'rect', angle: 90, h: 2500 }, { guid: 'c6', storey: 2, at: [1000, 1500], width: 300, depth: 200, shape: 'rect', angle: 10, h: 2500 }],
  stairs: [{ guid: 's1', storey: 1, outline: [[[0, 0], [1000, 0], [1000, 3000], [0, 3000]]], height: 3200 }, { guid: 's2', storey: 2, outline: [[[1000, 100], [1500, 100]], [[1500, 4000], [1000, 4000]]], height: 2800 }, { guid: 's3', storey: 1, outline: [], height: 1 }, { guid: 's4', storey: 3, outline: [[[5, 5]]], height: 100 }],
  derived: { floors: [{ guid: 'f1', storey: 1, offset: 0, thickness: 200 }, { guid: 'f2', storey: 2, offset: -50, thickness: 0 }, { guid: 'f3', storey: 1, offset: 10 }, { guid: 'f9', storey: 7, offset: 0 }], roofs: [{ guid: 'r1', walls: 'L2', plate: 0, thickness: 150, pitch: 30 }, { guid: 'r2', walls: 'L1', plate: 2800, pitch: 0, thickness: 0 }, { guid: 'r3', walls: 'L2', shape: { kind: 'barrel', rise: 800 }, thickness: 100, plate: 3000 }, { guid: 'r4', walls: 'L1', shape: { kind: 'mansard', brk: 1000, lower: 70, upper: 25 }, thickness: 100 }, { guid: 'r5', walls: 'L1', shape: { kind: 'profile', rise: 500 }, pitch: 95 }, { guid: 'r6', walls: 'L2', pitch: 0.5 }, { guid: 'r7', walls: 'NOPE' }, { guid: 'r8', walls: 'L1', shape: { kind: 'gable' } }] },
  spans: { f1: [0, 6000], f2: [100, 8000], f3: [-500, 100], r1: [0, 6000], r2: [0, 5000], r3: [0, 4000], r4: [0, 6000], r5: [0, 3000], r6: [0, 9000], r8: [0, 6000], r7: [0, 1] },
};
const SNAP2 = JSON.parse(JSON.stringify(SNAP)); SNAP2.levels = LV2.concat([{ id: 1, guid: 'L1', elevation: 0 }]);
REFS.SNAP = SNAP; REFS.SNAP2 = SNAP2; REFS.LV = LV; REFS.LV2 = LV2; REFS.SEC = SEC; REFS.CAL = CAL;
for (const k of FR) for (const [sn, nm] of [[SNAP, 'a'], [SNAP2, 'b'], [{}, 'c']]) {
  const F = frame(k); if (!F) continue;
  rec('viewItemsOf', [k, sn], (kk, s) => E.viewItemsOf(frame(kk), s));
  rec('kindItems', [k, sn], (kk, s) => E.kindItems(frame(kk), s));
}
for (const k of FR) { const F = frame(k); for (const p of [[0, 0], [1234.5, -300], [6000, 4000]]) for (const z of [0, 1500, 3200]) rec('toView', [k, p, z], (kk, pp, zz) => E.toView(frame(kk), pp, zz)); for (const x of [0, 100, -2500.25, 6000]) rec('fromView', [k, x], (kk, xx) => E.fromView(frame(kk), xx)); }
// catchHeight / snapTargets / snapTo / levelAt
const IT = E.viewItemsOf(frame('section:' + 'A'.repeat(22)), SNAP); IT.ceilings = [{ guid: 'ce', y0: 2500, y1: 2600 }]; IT.curtains = [{ guid: 'cu', y0: 10, y1: 2990 }]; IT.ramps = [{ guid: 'ra', y0: 0, y1: 1200 }]; IT.footings = [{ guid: 'fo', y0: -600, y1: -200 }];
REFS.IT = IT;
for (const y of [0, 5, 100, 140, 3200, 3190, 2800, 2790, 2700, 2650, 2550, -400, -600, 1200, 1195, 2995, 9999]) for (const tol of [10, 150]) for (const skip of [null, 'w1', 'ce']) rec('catchHeight', [IT, y, tol, skip], (a, b, c, d) => E.catchHeight(a, b, c, d));
REFS.IT = IT;
rec('catchHeight', [{}, 5, 100, null], (a, b, c, d) => E.catchHeight(a, b, c, d));
rec('snapTargets', [IT], (a) => E.snapTargets(a)); rec('snapTargets', [{ walls: [], openings: [], levels: [] }], (a) => E.snapTargets(a));
for (const v of [0, 4, 5, 14, 15, 16, 149, 155, -151, 1234, 1e6, 3305.5]) for (const l of [[], [100, 200, 3300], [-1000]]) { rec('snapTo', [v, l], (a, b) => E.snapTo(a, b)); rec('snapTo', [v, l, 30], (a, b, c) => E.snapTo(a, b, c)); }
for (const k of FR.slice(0, 3)) for (const y of [-500, 0, 1, 3199, 3200, 3201, 6000, 9000]) rec('levelAt', [k, SNAP, y], (kk, s, yy) => E.levelAt(frame(kk), s, yy));
// edits
for (const k of FR) for (const dx of [0, 250, -75.5, NaN, null]) { rec('moveWallInView', [k, SNAP, 'w1', dx], (kk, s, g, d) => ({ ...E.moveWallInView(frame(kk), s, g, d ?? NaN) })); }
rec('moveWallInView', ['elevation:north', SNAP, 'nope', 5], (kk, s, g, d) => ({ ...E.moveWallInView(frame(kk), s, g, d) }));
for (const k of FR.slice(0, 4)) for (const g of ['o1', 'o2', 'o3', 'o5', 'o6', 'zz']) for (const [dx, dy] of [[100, 50], [-5000, -5000], [20000, 20000], [0, 0], [NaN, 5]]) rec('moveOpeningInView', [k, SNAP, g, dx, dy], (kk, s, gg, a, b) => ({ ...E.moveOpeningInView(frame(kk), s, gg, a ?? NaN, b) }));
for (const g of ['L1', 'L2', 'zz']) for (const dz of [0, 100, -1.5, NaN]) rec('moveLevelInView', [SNAP, g, dz], (s, gg, d) => ({ ...E.moveLevelInView(s, gg, d ?? NaN) }));
for (const k of FR.slice(0, 5)) for (const [y, name] of [[0, ''], [1000, 'Mezz'], [3205, ' x '], [3260, null], [-10, 'B'], [7000, undefined], [NaN, 'n'], [6004, 'Top']]) rec('levelInView', [k, SNAP, y, name], (kk, s, yy, n) => ({ ...E.levelInView(frame(kk), s, { y: yy ?? NaN, name: n === null ? undefined : n }) }));
for (const k of FR) for (const [x0, x1, y, tk] of [[0, 3000, 100, 'wall-a'], [0, 50, 100, undefined], [2000, 500, 3500, ''], [0, 1000, -10, 'q'], [100, 4000, 7000, null], [NaN, 5, 5, 'z']]) rec('wallInView', [k, SNAP, x0, x1, y, tk], (kk, s, a, b, c, d) => ({ ...E.wallInView(frame(kk), s, { x0: a ?? NaN, x1: b, y: c, typeKey: d ?? undefined }) }));
for (const k of FR.slice(0, 4)) for (const g of ['w1', 'w5', 'w7', 'w2', 'zz']) for (const [x, y, tk, wd] of [[1000, 500, 'door-1', undefined], [-50, 1200, 'win-2', 1200], [9999, 100, 'win-1', 900], [3000, 2000, 'wall-x', 600]]) rec('openingInView', [k, SNAP, g, x, y, tk, wd], (kk, s, gg, a, b, c, d) => ({ ...E.openingInView(frame(kk), s, { wall: gg, x: a, y: b, typeKey: c, ...(d ? { width: d } : {}) }) }));
const W = (extra = {}) => ({ levels: LV, beams: SNAP.beams, columns: SNAP.columns, stairs: SNAP.stairs.map((s) => ({ ...s, _h: s.height - 50 })), derived: SNAP.derived, ...extra });
const ED = (extra) => ({ W: W(extra), api: null, mid: 0 });
for (const k of FR.slice(0, 3)) for (const g of ['b1', 'b2', 'b3', 'b6', 'zz']) for (const [dx, dz, end] of [[0, 0, null], [300, 0, null], [300, 0, 'a'], [-300, 0, 'b'], [0, 150, null], [100, -50, 'a'], [NaN, 1, null], [1, NaN, null]]) rec('moveBeamInView', [k, g, dx, dz, end], (kk, gg, a, b, e) => ({ ...E.moveBeamInView(frame(kk), gg, a ?? NaN, b ?? NaN, e)(ED()) }));
for (const g of ['f1', 'f2', 'f9', 'zz']) for (const [dz, lv] of [[100, null], [-250.5, 'L2'], [0, 'M1'], [NaN, null], [5, 'nope']]) rec('moveSlabInView', [g, dz, lv], (gg, d, l) => ({ ...E.moveSlabInView(gg, d ?? NaN, l ? { level: l } : {})(ED()) }));
for (const g of ['r1', 'r2', 'r7', 'zz']) for (const eave of [3100, 3300, 3000, 9000, NaN, 6004.4, 99]) rec('roofInView', [g, eave], (gg, e) => ({ ...E.roofInView(gg, { eave: e ?? NaN })(ED()) }));
for (const g of ['c1', 'c2', 'c3', 'c4', 'zz']) for (const [base, top] of [[0, 3200], [-100, 6000], [50, 2700], [null, 3000], [100, null], [null, null], [-5, 9000], [0, 3201.5], [NaN, 4000]]) rec('columnEndsInView', [g, base, top], (gg, b, t) => ({ ...E.columnEndsInView(gg, { base: b ?? undefined, top: t ?? undefined })(ED()) }));
rec('columnEndsInView', ['c1', 0, 4000, 'lvl'], (g, b, t) => ({ ...E.columnEndsInView(g, { base: b, top: t })({ W: W({ columns: [{ ...SNAP.columns[0], topLevel: 'L2' }] }), api: null, mid: 0 }) }));
rec('columnEndsInView', ['c1', 0, 4000, 'lvl'], (g, b, t) => ({ ...E.columnEndsInView(g, { base: b, top: t })({ W: W({ columns: [{ ...SNAP.columns[0], topLevel: 'L3' }] }), api: null, mid: 0 }) }));
for (const g of ['s1', 's2', 's4', 'zz']) for (const [dz, lv] of [[100, null], [0, 'L2'], [0, 'L1'], [-300, null], [NaN, null], [0, 'L3']]) rec('stairTopInView', [g, dz, lv], (gg, d, l) => ({ ...E.stairTopInView(gg, d ?? NaN, l ? { level: l } : {})(ED()) }));
for (const kd of ['beam', 'column', 'stair', 'floor', 'roof']) rec('removeKindInView', [kd, 'g1'], (a, b) => ({ ...E.removeKindInView(a, b) }));
// notes and dimensions: a fake writer holding Pset rows
const fakeW = (rows) => { const sets = {}; const written = []; return { api: null, mid: 0, rows: written, readPset: (pj, name) => { const m = sets[name] ?? (sets[name] = Object.fromEntries(rows[name] || [])); return Object.keys(m).length ? m : null; }, upsertPset: (pj, name, list) => { written.push({ pset: name, rows: list.map(([k, t, v]) => [k, t, v]) }); const m = sets[name] ?? (sets[name] = Object.fromEntries(rows[name] || [])); for (const [k, , v] of list) { if (v === '') delete m[k]; else m[k] = v; } } }; };
const NR = [['note-1', JSON.stringify({ view: 'elevation:north', x: 100, y: 200, text: 'Hello' })], ['note-10', JSON.stringify({ view: 'section:' + 'A'.repeat(22), x: -5.5, y: 7, text: '  spaced\tout\u0001  ' })], ['note-2', JSON.stringify({ view: 'plan:L1', x: 1, y: 1, text: 'bad view' })], ['note-3', 'not json'], ['note-4', JSON.stringify({ view: 'unrolled:unrolled-3', x: 'a', y: 1, text: 'x' })], ['note-5', JSON.stringify({ view: 'unrolled:unrolled-3', x: 1, y: 2, text: '   ' })], ['note-6', JSON.stringify({ view: 'unrolled:unrolled-3', x: 1, y: 2, text: 'ok ' + 'x'.repeat(500) })], ['notx', '{}'], ['note-7', ''], ['note-9', JSON.stringify({ view: 'elevation:east', x: 3, y: 4, text: 'é🙂' })]];
const DR = [['dim-1', JSON.stringify({ view: 'elevation:north', a: [0, 100], b: [3000, 100], off: 8 })], ['dim-12', JSON.stringify({ view: 'section:' + 'B'.repeat(22), a: [0, 0], b: [0, 2500], off: -20 })], ['dim-2', JSON.stringify({ view: 'elevation:north', a: [0, 100], b: [3000], off: 8 })], ['dim-3', JSON.stringify({ view: 'x', a: [0, 0], b: [1, 1], off: 1 })], ['dim-4', JSON.stringify({ view: 'elevation:west', a: [0, 0], b: [3, 4], off: 'x' })], ['dim-5', JSON.stringify({ view: 'elevation:west', a: [0, 0], b: [3, 4], off: 0 })], ['dim-6', '{']];
const ROWS = { CadCraft_ViewNotes: NR, CadCraft_ViewDims: DR };
const rows = () => ({ ...ROWS });
for (const k of [null, 'elevation:north', 'section:' + 'A'.repeat(22), 'unrolled:unrolled-3', 'elevation:south']) { rec('readViewNotes', [k], (kk) => E.readViewNotes(fakeW(rows()), kk)); rec('readViewDims', [k], (kk) => E.readViewDims(fakeW(rows()), kk)); }
const NOTE_ADDS = [['elevation:north', 10.4, 20.6, ' hi ', null], ['elevation:north', 1, 2, '', null], ['plan:L1', 1, 2, 'x', null], ['section:' + 'A'.repeat(22), NaN, 2, 'x', null], ['unrolled:unrolled-9', -0.5, 2.5, 'x\ny', 'note-77'], ['callout:callout-1', 0, 0, 'z', null], ['elevation:east', 1, 2, 'x', 'note-1']];
for (const [v, x, y, t, id] of NOTE_ADDS) rec('addViewNote', [v, x, y, t, id], (vv, xx, yy, tt, ii) => { const w = fakeW(rows()); const r = E.addViewNote({ view: vv, x: xx ?? NaN, y: yy, text: tt, id: ii || undefined })(w); return { r, rows: w.rows }; });
for (const [id, ch] of [['note-1', { x: 5.5 }], ['note-1', { text: ' new text ' }], ['note-10', { x: NaN, y: 9.9, text: '' }], ['note-10', { text: '   ' }], ['note-99', { x: 1 }], ['note-9', { y: -3.5, text: 'é' }], ['note-6', {}]]) rec('changeViewNote', [id, ch], (i, c) => { const w = fakeW(rows()); const r = E.changeViewNote(i, { ...c, x: c.x === undefined ? undefined : c.x ?? NaN })(w); return { r, rows: w.rows }; });
for (const id of ['note-1', 'note-2', 'note-99']) rec('removeViewNote', [id], (i) => { const w = fakeW(rows()); const r = E.removeViewNote(i)(w); return { r, rows: w.rows }; });
const DIM_ADDS = [['elevation:north', [0, 0], [3000, 40], 5], ['elevation:north', [0, 0], [40, 3000], undefined], ['elevation:north', [10.4, 20.5], [10.6, 20.5], 8], ['plan:L1', [0, 0], [100, 0], 8], ['elevation:north', [0, 0], [100], 8], ['section:' + 'A'.repeat(22), [100, 100], [100, 100.5], NaN], ['unrolled:unrolled-1', [-5.5, 0], [-500.5, 3], -30], ['elevation:east', [0, 0], [500, 500], 1]];
for (const [v, a, b, off] of DIM_ADDS) rec('addViewDim', [v, a, b, off ?? null], (vv, aa, bb, o) => { const w = fakeW(rows()); const r = E.addViewDim({ view: vv, a: aa, b: bb, ...(o === null ? {} : { off: o }) })(w); return { r, rows: w.rows }; });
rec('addViewDim', ['elevation:north', [0, 0], [100, 0], null], (vv, aa, bb) => { const w = fakeW({ CadCraft_ViewDims: [['dim-1', 'x'], ['dim-2', 'y'], ['dim-4', 'z']] }); const r = E.addViewDim({ view: vv, a: aa, b: bb })(w); return { r, rows: w.rows }; });
for (const id of ['dim-1', 'dim-12', 'dim-2', 'dim-99']) rec('removeViewDim', [id], (i) => { const w = fakeW(rows()); const r = E.removeViewDim(i)(w); return { r, rows: w.rows }; });
for (const [d, n] of [[['dim-1'], []], [[], ['note-1']], [['dim-1', 'dim-12'], ['note-1', 'note-10']], [['dim-1'], ['note-99']], [[], []], [['dim-2'], []]]) rec('removeViewItems', [d, n], (dd, nn) => { const w = fakeW(rows()); const r = E.removeViewItems({ dims: dd, notes: nn })(w); return { r, rows: w.rows }; });
fs.writeFileSync(process.argv[2], JSON.stringify({ refs: REFS, cases }));

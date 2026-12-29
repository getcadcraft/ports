// Node oracle for elev-marks.js (BimCraft 0.17.0): node tests/fp20b3_elev_marks_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
// The words of a mark (plan-marks.js markText / stepText), the tag-head styles and the model readers are replaced by small
// deterministic stand-ins; elev-edit.js, tag-like.js, elev-mark-items.js, stair-steps.js and anno-symbols.js are the real ones.
import path from 'node:path'; import fs from 'node:fs'; import os from 'node:os'; import { pathToFileURL } from 'node:url';
import { clean } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const real = (f) => pathToFileURL(path.join(APP, f)).href;
const tmp = (n, s) => { const f = path.join(os.tmpdir(), `fp20b3m-${process.pid}-${n}.mjs`); fs.writeFileSync(f, s); return pathToFileURL(f).href; };
const PM = tmp('pm', `export { MARK_SHAPES, MARK_OF, SERVICE_OF, srcFor, markSrcOf, defaultShape } from '${real('plan-marks.js')}';
export const markText = (mark, f) => { const w = f.el && (f.el.mark ?? f.el.name); return w === undefined || w === '' ? '' : f.of + '|' + (mark.src || '') + '|' + w + '|' + (f.svc ? 'svc' : '') + '|' + Object.keys(f.names || {}).length; };
export const stepText = (el, mark, units) => 'S' + el.k + (mark.going ? 'g' : '') + (mark.rise ? 'r' : '') + units;`);
const TS = tmp('ts', `export const tagHead = (of) => (of === 'door' ? { t: 1 } : null);
export const tagStyle = () => ({ door: {}, window: {} });
export const tagProps = () => null;
export const secondText = (x) => 'second:' + String(x.mark);`);
const rep = {
  'model-ops.js': tmp('ops', 'export const op = (fn) => fn;'),
  'plan-annos.js': tmp('pa', 'export const planContext = () => ({});'),
  'service-marks-read.js': tmp('smr', 'export const readServices = () => ({ runs: [], devices: [] });'),
  'model-levels.js': tmp('ml', 'export const readLevels = () => [];'),
  'ifc-util.js': tmp('ifc', 'export const ids = () => [1];'),
  'model-units.js': tmp('mu', "export const getDisplayUnits = () => 'mm';"),
  'plan-marks.js': PM, 'tag-style.js': TS,
};
let src = fs.readFileSync(path.join(APP, 'elev-marks.js'), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${rep[f] || real(f)}'`);
const E = await import(tmp('elev-marks', src));
const ED = await import(real('elev-edit.js'));

const cases = []; const REFS = {};
const shrink = (a) => { const j = JSON.stringify(a); for (const [n, v] of Object.entries(REFS)) if (JSON.stringify(v) === j) return { $ref: n }; return a; };
const rec = (fn, args, f) => { let out; try { out = clean(f(...JSON.parse(JSON.stringify(args)))); } catch (e) { out = { $throws: true, key: e.key ?? null }; } cases.push({ fn, args: args.map(shrink), out }); };
const LV = [{ id: 1, guid: 'L1', name: 'Ground', elevation: 0, height: 3000 }, { id: 2, guid: 'L2', name: 'First', elevation: 3200, height: 2800 }, { id: 3, guid: 'L3', name: 'Roof', elevation: 6000, height: 0 }];
const SEC = [{ guid: 'A'.repeat(22), storey: 2, a: [0, 2000], b: [8000, 2000], look: 'left', depth: 5000 }, { guid: 'B'.repeat(22), storey: 1, a: [1000, 0], b: [1000, 6000], look: 'right', depth: 0 }];
const SA = 'section:' + 'A'.repeat(22), SB = 'section:' + 'B'.repeat(22);
const frame = (k) => ED.frameOf(k, { levels: LV, sections: SEC, callouts: [] });
const wall = (id, guid, a, b, storey, o = {}) => ({ id, guid, a, b, storey, t: 200, height: 2700, baseOffset: 0, ...o });
const SNAP = {
  levels: LV,
  walls: [wall(1, 'w1', [0, 0], [6000, 0], 1), wall(2, 'w2', [6000, 0], [6000, 4000], 1), wall(3, 'w3', [6000, 4000], [0, 4000], 1, { height: 1800 }), wall(4, 'w4', [0, 4000], [0, 0], 1), wall(5, 'w5', [0, 2000], [8000, 2000], 2, { height: 2500 }), wall(7, 'w7', [1000, 100], [1000, 5000], 2), wall(8, 'w8', [2000, 1500], [5000, 1500], 1, { height: 0 })],
  openings: [{ guid: 'o1', wall: 1, kind: 'door', offset: 500, width: 900, height: 2100, sill: 0 }, { guid: 'o2', wall: 1, kind: 'window', offset: 2500, width: 1200, height: 1200, sill: 900 }, { guid: 'o3', wall: 3, kind: 'window', offset: 1000, width: 1200, height: 900, sill: 1500 }, { guid: 'o4', wall: 3, kind: 'door', offset: 3000, width: 900, height: 2100 }, { guid: 'o5', wall: 5, kind: 'window', offset: 100, width: 700, height: 600, sill: 1000 }, { guid: 'o6', wall: 8, kind: 'door', offset: 100, width: 800, height: 2000 }],
};
const step = (k, a, b, into, z0, poly, tread = true) => ({ k, a, b, into, z0, z1: z0 + 180, poly, tread });
const CTX = {
  walls: SNAP.walls.map((w) => ({ guid: w.guid, name: 'Wall ' + w.id, mark: w.id % 2 ? 'W' + w.id : undefined, typeName: 'T' + w.id, referenceIssue: w.id === 4 })),
  openings: SNAP.openings.map((o) => ({ guid: o.guid, name: o.kind + o.guid, mark: o.guid === 'o2' ? undefined : o.guid.toUpperCase(), width: o.width, height: o.height, sill: o.sill, typeName: 'TN' })),
  services: [
    { guid: 's1', of: 'duct', storey: 1, pts: [[500, 3000], [1500, 3000], [1500, 3500]], zs: [2400, 2400, 2600], half: 150, name: 'Supply', mark: 'D1' },
    { guid: 's2', of: 'pipe', storey: 1, pts: [[100, 100], [100, 100.2]], zs: [100, 100], half: 50, mark: 'P1' },
    { guid: 's3', of: 'terminal', storey: 1, p: [3000, 3000], z: 2700, half: 200, mark: 'T1' },
    { guid: 's4', of: 'fixture', storey: 2, p: [1000, 3000], z: 100, mark: 'F1' },
    { guid: 's5', of: 'equipment', storey: 1, p: [3000, 100], z: 0, half: 400, name: 'AHU' },
    { guid: 's6', of: 'terminal', storey: 1, p: [NaN, 5], z: 0, mark: 'bad' },
    { guid: 's7', of: 'duct', storey: 9, pts: [[0, 0], [100, 0]], mark: 'lost' },
    { guid: 's8', of: 'fixture', storey: 1, p: [9000, 9000], z: 50, half: 100, mark: 'far' },
  ],
  names: { glass: 'Glass' },
  stairs: [{ guid: 'st1', storey: 1, n: 6, going: 250, rise: 180, steps: [step(1, [1000, 3000], [1900, 3000], [0, 1], 0, [[1000, 3000], [1900, 3000], [1900, 3250], [1000, 3250]]), step(2, [1000, 3250], [1900, 3250], [0, 1], 180, [[1000, 3250], [1900, 3250], [1900, 3500], [1000, 3500]]), step(3, [1000, 3500], [1900, 3500], [0, 1], 360, null, false), step(4, [1900, 3000], [1900, 3500], [-1, 0], 540, [[1900, 3000], [2100, 3000], [2100, 3500], [1900, 3500]]), step(5, [1000, 3600], [1900, 3600], [0, -1], 720, [[1000, 3600], [1900, 3600], [1900, 3300], [1000, 3300]]), step(6, [500, 3500], [500, 3000], [1, 0], 900, null)] }, { guid: 'st2', storey: 7, n: 2, going: 250, rise: 180, steps: [step(1, [0, 0], [10, 0], [0, 1], 0, [])] }],
};
REFS.SNAP = SNAP; REFS.CTX = CTX;
const FR = ['elevation:north', 'elevation:east', 'elevation:south', 'elevation:west', SA, SB];
for (const k of ['3d:Kitchen', '3d:', '3d:' + 'x'.repeat(200), '3d:' + 'x'.repeat(201), 'section:abc', 'elevation:north', '', 'plan:L1']) { rec('is3dView', [k], (a) => E.is3dView(a)); rec('viewKindOf', [k], (a) => E.viewKindOf(a)); }
rec('key3d', ['My view'], (a) => E.key3d(a));
for (const m of [{ of: 'step', guid: 'g', step: 3 }, { of: 'step', el: 'e', step: 1 }, { of: 'door', guid: 'g', el: 'e' }, { of: 'door', el: 'e' }]) rec('keyOfMarked', [m], (a) => E.keyOfMarked(a));
const SEEN = {};
for (const k of FR) {
  for (const bounds of [null, { x0: -1000, x1: 4000, y0: 0, y1: 3000 }, { x0: 9e5, x1: 9e5 + 1, y0: 0, y1: 1 }]) {
    const nm = 'seen:' + k.slice(0, 12) + (bounds ? 'b' + bounds.x1 : '');
    rec('seenElements', [k, SNAP, CTX, bounds], (kk, s, c, b) => E.seenElements(frame(kk), s, c, b ? { bounds: b } : {}));
    if (!bounds) { const v = clean(E.seenElements(frame(k), SNAP, CTX)); SEEN[k] = v; REFS[nm] = v; }
  }
}
rec('seenElements', [null, SNAP, CTX, null], () => E.seenElements(null, SNAP, CTX)); rec('seenElements', ['elevation:north', null, CTX, null], (k) => E.seenElements(frame(k), null, CTX));
// stored marks
const VM = (o) => JSON.stringify(o);
const ROWS = [
  ['vmark-1', VM({ view: 'elevation:north', of: 'door', el: 'o1', src: 'type', shape: 'circle', leader: true, offset: [100.4, -50.5] })],
  ['vmark-2', VM({ view: 'elevation:north', of: 'window', el: 'o2', src: 'core', shape: 'bogus', leader: 0, offset: [0, 300] })],
  ['vmark-10', VM({ view: 'elevation:north', of: 'wall', el: 'w1', src: 'layers', shape: 'box', leader: 1, offset: [-200, 0] })],
  ['vmark-3', VM({ view: SA, of: 'step', el: 'st1', step: 2, going: 1, rise: 0, num: false, shape: 'zzz', leader: true, offset: [5.5, 6.5], at: [100.2, 200.7] })],
  ['vmark-4', VM({ view: '3d:Kitchen', of: 'duct', el: 's1', src: 'size', shape: 'none', leader: false, offset: [1, 2] })],
  ['vmark-5', VM({ view: '3d:Kitchen', of: 'step', el: 'st1', step: 1, at: [0, 0], offset: [0, 0] })],
  ['vmark-6', VM({ view: 'plan:L1', of: 'door', el: 'o1', offset: [0, 0] })],
  ['vmark-7', VM({ view: 'elevation:east', of: 'door', el: '', offset: [0, 0] })],
  ['vmark-8', VM({ view: 'elevation:east', of: 'toaster', el: 'x', offset: [0, 0] })],
  ['vmark-9', VM({ view: 'elevation:east', of: 'terminal', el: 's3', src: 'flow', offset: [0, 'a'] })],
  ['vmark-11', VM({ view: 'elevation:east', of: 'terminal', el: 's3', src: 'flow', shape: 'hex', offset: [0, 0] })],
  ['vmark-12', VM({ view: 'elevation:east', of: 'step', el: 'st1', step: 1.5, at: [0, 0], offset: [0, 0] })],
  ['vmark-13', VM({ view: 'elevation:east', of: 'step', el: 'st1', step: 0, at: [0, 0], offset: [0, 0] })],
  ['vmark-14', VM({ view: 'elevation:east', of: 'step', el: 'st1', step: 1, at: [0], offset: [0, 0] })],
  ['vmark-15', VM({ view: '3d:' + 'x'.repeat(220), of: 'door', el: 'o1', offset: [0, 0] })],
  ['vmark-16', VM({ view: 'elevation:south', of: 'pipe', el: 's2', src: 'sys', offset: [-0.5, 0.5] })],
  ['vmark-17', ''], ['vmarkx', '{}'], ['vmark-18', '{'], ['vmark-19', 'null'], ['vmark-20', VM({ view: 'elevation:south', of: 'equipment', el: 's5', src: 'type', offset: [0, 1e3] })],
  ['vmark-21', VM({ view: 'elevation:north', of: 'fixture', el: 12, offset: [0, 0] })],
];
const fakeW = (rows) => { const m = Object.fromEntries(rows); const written = []; return { api: null, mid: 0, rows: written, readPset: () => (Object.keys(m).length ? m : null), upsertPset: (pj, name, list) => { written.push({ pset: name, rows: list.map(([k, t, v]) => [k, t, v]) }); for (const [k, , v] of list) { if (v === '') delete m[k]; else m[k] = v; } } }; };
REFS.ROWS = ROWS;
for (const k of [null, 'elevation:north', SA, '3d:Kitchen', 'elevation:east', 'elevation:south', 'nope']) rec('readViewMarks', [k], (kk) => E.readViewMarks(fakeW(ROWS), kk));
const MARKS = clean(E.readViewMarks(fakeW(ROWS))); REFS.MARKS = MARKS;
const NORTH = MARKS.filter((m) => m.view === 'elevation:north'); REFS.NORTH = NORTH;
const op = (fn, f) => { const w = fakeW(ROWS); const r = f(w); return { r, rows: w.rows }; };
const NEW = [{ view: 'elevation:north', of: 'door', el: 'o4', src: 'type', shape: 'hex', leader: true, offset: [1.4, 2.6] }, { view: SB, of: 'wall', el: 'w2', offset: [0, 0] }, { id: 'vmark-2', view: 'elevation:north', of: 'window', el: 'o2', src: 'mark', shape: 'box', leader: false, offset: [9, 9] }, { view: SA, of: 'step', el: 'st1', step: 3, num: true, shape: 'none', offset: [0, 0], at: [1.5, 2.5] }];
rec('saveViewMarks', [NEW], (l) => op(0, (w) => E.saveViewMarks(l)(w)));
rec('saveViewMarks', [[NEW[0]]], (l) => op(0, (w) => E.saveViewMarks(l)(w)));
rec('saveViewMarks', [[{ view: 'plan:x', of: 'door', el: 'a', offset: [0, 0] }]], (l) => op(0, (w) => E.saveViewMarks(l)(w)));
rec('saveViewMarks', [[]], (l) => op(0, (w) => E.saveViewMarks(l)(w)));
rec('applyViewMarks', [[NEW[1]], ['vmark-1', 'vmark-99']], (l, g) => op(0, (w) => E.applyViewMarks(l, g)(w)));
rec('applyViewMarks', [[], ['vmark-1']], (l, g) => op(0, (w) => E.applyViewMarks(l, g)(w)));
rec('moveViewMarks', [[{ id: 'vmark-1', by: [10.5, -4] }, { id: 'vmark-3', by: [-1, 1] }]], (l) => op(0, (w) => E.moveViewMarks(l)(w)));
rec('moveViewMarks', [[{ id: 'vmark-1', by: [1, 1] }, { id: 'nope', by: [1, 1] }]], (l) => op(0, (w) => E.moveViewMarks(l)(w)));
rec('moveViewMarks', [[]], (l) => op(0, (w) => E.moveViewMarks(l)(w)));
rec('removeViewMarks', [['vmark-1', 'vmark-2']], (l) => op(0, (w) => E.removeViewMarks(l)(w)));
rec('removeViewMarks', [['vmark-1', 'vmark-99']], (l) => op(0, (w) => E.removeViewMarks(l)(w)));
rec('removeViewMarks', [[]], (l) => op(0, (w) => E.removeViewMarks(l)(w)));
for (const [from, to] of [['Kitchen', 'Galley'], ['Kitchen', null], ['Nothing', 'x'], ['Kitchen', '']]) rec('carry3dMarks', [from, to], (a, b) => { const w = fakeW(ROWS); const n = E.carry3dMarks(w, a, b ?? undefined); return { n, rows: w.rows }; });
// words
const FIELDS = (e) => e.of === 'door';
for (const r of [100, 50, 1]) for (const [t, s] of [['', 'none'], ['D1', 'circle'], ['D12345', 'hex'], ['W1', 'box'], ['x', 'bogus']]) rec('sizeOf', [t, s, r], (a, b, c) => E.sizeOf(a, b, c));
for (const e of [{ of: 'step', side: 1 }, { of: 'step' }, { of: 'door', h: 100 }, { of: 'duct', h: 301 }, { of: 'fixture', h: 0 }, { of: 'terminal', h: 7.5 }, { of: 'wall' }]) for (const sz of [{ w: 100, h: 40 }, { w: 33.3, h: 7.7 }]) rec('defaultViewOffset', [e, sz], (a, b) => E.defaultViewOffset(a, b));
for (const v of [null, {}, { scale: 50 }, { scale: 0 }, { scale: -5 }]) rec('ratioOf', [v], (a) => E.ratioOf(a));
const PLACE_IN = MARKS.concat([{ id: 'vmark-90', view: SA, of: 'step', el: 'stX', step: 4, going: false, rise: false, num: true, shape: 'none', leader: true, offset: [10, 10], at: [500, 500] }, { id: 'vmark-91', view: SA, of: 'step', el: 'st1', step: 9, going: false, rise: false, num: true, shape: 'none', leader: true, offset: [10, 10], at: [500, 500] }, { id: 'vmark-92', view: SA, of: 'step', el: 'st1', step: 2, going: true, rise: true, num: false, shape: 'none', leader: false, offset: [0, 0], at: [1, 1] }]);
REFS.PLACE_IN = PLACE_IN;
for (const k of FR) for (const ratio of [100, 25]) rec('placeMarks', [PLACE_IN, k, CTX, ratio], (m, kk, c, r) => E.placeMarks(m, SEEN[kk].map((x) => x), c, r));
rec('placeMarks', [PLACE_IN, 'elevation:north', null, 100], (m, kk) => E.placeMarks(m, SEEN[kk], undefined, 100));
for (const k of FR) for (const [va, ratio] of [[null, 100]]) { rec('markAll', [k, 'all'], (kk) => E.markAll({ seen: SEEN[kk], marks: [], ctx: CTX, key: kk })); rec('markAll', [k, 'more'], (kk) => E.markAll({ seen: SEEN[kk], marks: MARKS, ctx: CTX, key: kk, kinds: ['door', 'window', 'wall', 'duct', 'pipe', 'terminal', 'fixture', 'equipment'], shape: 'hex', wallSrc: 'type', leader: false, ratio: 50, taken: [[0, 0, 400, 300]], minRun: 300 })); rec('markAll', [k, 'keynote'], (kk) => E.markAll({ seen: SEEN[kk], marks: [], ctx: CTX, key: kk, kinds: ['wall', 'duct', 'door'], wallSrc: 'keynote', shape: 'bogus', ratio: 200 })); rec('markAll', [k, 'tight'], (kk) => E.markAll({ seen: SEEN[kk], marks: [], ctx: CTX, key: kk, kinds: ['door', 'window', 'wall', 'terminal'], ratio: 1000, taken: [[-1e6, -1e6, 1e6, 1e6]] })); }
rec('markAll', ['x', 'empty'], () => E.markAll({ seen: [], marks: [], ctx: CTX, key: 'elevation:north' }));
const EXAMPLES = [NORTH[0], NORTH[1], NORTH[2], MARKS.find((m) => m.of === 'step'), { ...NORTH[0], offset: ['a', 1] }, null, MARKS.find((m) => m.of === 'terminal' && m.id === 'vmark-11')];
for (const k of FR) for (const [ei, ex] of EXAMPLES.entries()) for (const [pi, parts, scope, replace] of [[0, {}, 'view', false], [1, { place: false, shape: false }, 'view', true], [2, { text: false, leader: false }, 'type', false], [3, { place: false }, 'type', true]]) {
  rec('markLike', [k, ei, pi], (kk) => E.markLike({ seen: SEEN[kk], marks: kk === 'elevation:north' ? MARKS.filter((m) => m.view === kk) : PLACE_IN, ctx: CTX, example: ex, parts, scope, replace, ratio: pi === 1 ? 50 : 100, key: kk }));
  rec('nudgeLike', [k, ei, pi], (kk) => { const plan = E.markLike({ seen: SEEN[kk], marks: kk === 'elevation:north' ? MARKS.filter((m) => m.view === kk) : PLACE_IN, ctx: CTX, example: ex, parts, scope, replace, ratio: 1000, key: kk }); return plan.fixed ? E.nudgeLike(plan) : null; });
}
const STAIRSEEN = SEEN[SA].concat(SEEN['elevation:north']); REFS.STAIRSEEN = STAIRSEEN;
for (const choice of ['all', 'fifth', 'ends', 'zz']) for (const stair of ['st1', 'st2', 'none']) for (const k of [SA, 'elevation:north']) rec('numberPlan', [k, stair, choice], (kk, st, ch) => E.numberPlan({ marks: PLACE_IN, seen: SEEN[kk], key: kk, stair: st, choice: ch, ratio: 100 }));
for (const e of SEEN[SA].filter((x) => x.of === 'step').slice(0, 3)) for (const o of [{}, { going: true, rise: true, leader: true, shape: 'box' }, { num: true, ratio: 50 }]) rec('stepSpec', [e, o], (a, b) => E.stepSpec(a, { key: SA, ...b }));
for (const k of FR) { const placed = E.placeMarks(PLACE_IN, SEEN[k], CTX, 100); rec('viewMarkNotes', [clean(placed)], (a) => E.viewMarkNotes(a)); rec('boxOfMark', [clean(placed)], (a) => a.map((m) => E.boxOfMark(m))); }
fs.writeFileSync(process.argv[2], JSON.stringify({ refs: REFS, cases }));

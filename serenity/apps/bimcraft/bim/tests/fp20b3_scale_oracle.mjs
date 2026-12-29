// Node oracle for scale-extra.js (BimCraft 0.17.0): node tests/fp20b3_scale_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { load, clean } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const E = await load(APP, 'scale-extra.js', { exports: ['annoAfter', 'nearSeg', 'bounded'] });
const SC = await import(path.join(path.resolve(process.argv[3]), 'app', 'xform.js'));
const cases = [];
const rec = (fn, args, f) => { let out; try { out = clean(f(...JSON.parse(JSON.stringify(args)))); } catch (e) { out = { $throws: true, key: e.key ?? null }; } cases.push({ fn, args, out }); };
// extraCount
const X = (o = {}) => ({ annos: [], drafting: [], tags: [], pictures: [], bounds: [], refplanes: [], lines: [], grids: [], curtains: [], underlays: [], gridStorey: null, left: ['a', 'b'], ...o });
for (const x of [null, undefined, X(), X({ annos: ['a', 'b'], tags: ['t'] }), X({ grids: [1, 2, 3], curtains: ['c'], underlays: ['u', 'v'], bounds: [1], refplanes: [1, 2], lines: [1], pictures: [1], drafting: [1, 2, 3, 4] })]) rec('extraCount', [x ?? null], (a) => E.extraCount(a));
for (const l of [[], ['Duct'], ['Duct', 'Pipe', 'Duct'], ['a', 'b', 'b', 'a', 'a'], ['x (2)', 'x', 'x']]) rec('leftWords', [l], (a) => E.leftWords(a));
// nearSeg / bounded
for (const [p, a, b] of [[[5, 5], [0, 0], [10, 0]], [[-5, 0], [0, 0], [10, 0]], [[15, 3], [0, 0], [10, 0]], [[1, 1], [2, 2], [2, 2]], [[0, 0], [0, 0], [0, 0]], [[3, 4], [0, 0], [6, 8]], [[1000.5, -20], [0, 0], [0, 0.0001]]]) rec('nearSeg', [p, a, b], (x, y, z) => E.nearSeg(x, y, z));
const SQ = [[0, 0], [1000, 0], [1000, 1000], [0, 1000]];
const WALLS = [{ pts: [[0, 0], [1000, 0]], t: 200 }, { pts: [[1000, 0], [1000, 1000]], t: 200 }, { pts: [[1000, 1000], [0, 1000]], t: 200 }, { pts: [[0, 1000], [0, 0]], t: 200 }];
rec('bounded', [{ poly: SQ }, WALLS], (l, w) => E.bounded(l, w)); rec('bounded', [{ poly: SQ }, WALLS.slice(0, 3)], (l, w) => E.bounded(l, w)); rec('bounded', [{ poly: SQ }, []], (l, w) => E.bounded(l, w));
rec('bounded', [{ poly: [] }, WALLS], (l, w) => E.bounded(l, w)); rec('bounded', [{}, WALLS], (l, w) => E.bounded(l, w));
rec('bounded', [{ poly: SQ }, [{ pts: [[-500, 0], [1500, 0], [1500, 1500], [-500, 1500], [-500, 0]], t: 2000 }]], (l, w) => E.bounded(l, w));
rec('bounded', [{ poly: [[0, 0], [1000, 20], [1000, 1000]] }, WALLS.map((w) => ({ ...w, t: 10 }))], (l, w) => E.bounded(l, w));
rec('bounded', [{ poly: [[0, 0], [1000, 20], [1000, 1000]] }, WALLS.map((w) => ({ ...w, t: 60 }))], (l, w) => E.bounded(l, w));
// sizedOpening
for (const o of [{ offset: 500, width: 900, height: 2100, sill: 0 }, { offset: 0, width: 1200, height: 1200, sill: 900 }, { offset: 100, width: 800, height: 2000, library: true }, { offset: 50.5, width: 33.33, height: 17.77 }, { offset: 1, width: 1, height: 3000, sill: 100 }]) for (const [wh, k] of [[2700, 1.5], [2700, 0.5], [0, 2], [2500, 1.2345], [1000, 3]]) rec('sizedOpening', [o, wh, k], (a, b, c) => { const report = {}; return { r: E.sizedOpening(a, b, c, report), report }; });
// annoAfter
const f = SC.scaling([1000, 2000], 1.5);
const WALL = (guid, a, b, o = {}) => ({ guid, storey: 5, a, b, t: 200, bulge: 0, extSide: 'left', ...o });
const PLAN = { walls: [WALL('w1', [0, 0], [6000, 0]), WALL('w2', [6000, 0], [6000, 4000]), WALL('w3', [6000, 4000], [0, 4000], { referenceIssue: true })], openings: [{ guid: 'o1', wallGuid: 'w1', offset: 500, width: 900 }, { guid: 'o2', wallGuid: 'w9', offset: 0, width: 1 }], columns: [{ guid: 'c1', storey: 5, at: [3000, 2000], width: 300, depth: 300, shape: 'rect', angle: 0 }, { guid: 'c2', storey: 6, at: [0, 0], width: 1 }] };
const COPY = { w1: 'W1c', o1: 'O1c', c1: 'C1c', w2: 'W2c' };
const A = (o) => ({ storey: 5, ...o });
const ANNOS = [
  A({ kind: 'text', p: [100, 200], size: 2.5, text: 'hi' }), A({ kind: 'text', p: [100, 200], text: 'nosize' }), A({ kind: 'dim', offset: 300, refs: [{ k: 'p', p: [0, 0] }, { k: 'p', p: [1000, 0] }] }),
  A({ kind: 'dim', offset: -50, refs: [{ k: 'w', wall: 'w1', reference: 'center', station: 0.5 }, { k: 'o', open: 'o1', edge: 's', reference: 'center' }] }),
  A({ kind: 'chain', offset: 200, refs: [{ k: 'c', col: 'c1', at: 'c' }, { k: 'w', wall: 'w2', reference: 'center', station: 0.2, c: [10, 20] }], along: [{ k: 'p', p: [1, 2] }] }),
  A({ kind: 'chain', offset: 200, refs: [{ k: 'p', p: [5, 5] }], along: [{ k: 'w', wall: 'w9', reference: 'center', station: 0.5 }] }),
  A({ kind: 'angle', mode: 'walls', r: 800, walls: ['w1', 'w2'] }), A({ kind: 'angle', mode: 'walls', r: 800, walls: ['w1', 'w9'] }), A({ kind: 'angle', mode: 'points', r: 400, refs: [{ k: 'p', p: [0, 0] }, { k: 'p', p: [1, 0] }, { k: 'p', p: [0, 1] }] }),
  A({ kind: 'mark', ref: { k: 'o', open: 'o1', edge: 'c' } }), A({ kind: 'mark', ref: { k: 'w', wall: 'w2', reference: 'center', station: 0.5 } }), A({ kind: 'mark', ref: { k: 'o', open: 'o9' } }), A({ kind: 'mark', ref: { k: 'c', col: 'c1' } }),
  A({ kind: 'spot', ref: { k: 'p', p: [10, 10] }, z: 100 }), A({ kind: 'spot', ref: { k: 'w', wall: 'w3', reference: 'center', station: 0.5 }, z: 100 }), A({ kind: 'spot', ref: { k: 'w', wall: 'w1', reference: 'center', station: 0.25 }, z: 1 }), A({ kind: 'spot', ref: { k: 'c', col: 'c2', at: 'c' } }), A({ kind: 'spot', ref: { k: 'c', col: 'c1', at: 2 } }), A({ kind: 'spot', ref: { k: 'z' } }), A({ kind: 'dim', offset: 1, refs: [null, { k: 'p', p: [1, 1] }] }),
];
for (const a of ANNOS) for (const copy of [false, true]) for (const textHeight of [false, true]) for (const map of ['full', 'none']) rec('annoAfter', [a, copy, textHeight, map], (an, cp, th, mp) => E.annoAfter({}, an, f, { copy: cp, textHeight: th, copyOf: (g) => (mp === 'full' ? COPY[g] : undefined) }, () => PLAN));
// scaledCurtain
const M = [0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1, 0, 100, 200, 50, 1];
const W = { storeyWorld: () => M };
const CUR = (o = {}) => ({ guid: 'cw1', storey: 5, source: 'line', frame: { o: [1500, 800, 3000], y: [0, 0, 1], x: [1, 0, 0] }, outline: [[0, 0], [4000, 0], [4000, 2700], [0, 2700]], spacingU: 0, linesU: [{ at: 1000, m: true }, { at: 2000, m: false }], spacingU2: 0, topProfile: [[0, 2700], [4000, 3000]], mullion: { width: 50, depth: 100.5 }, panel: { thickness: 24 }, ...o });
for (const c of [CUR(), CUR({ spacingU: 1000 }), CUR({ spacingU: 700.5, linesU: [{ at: 700.5, m: false }] }), CUR({ spacingU: 1000, linesU: [] }), CUR({ topProfile: null, linesU: [] }), CUR({ topProfile: undefined })]) for (const sizes of [false, true]) for (const k of [1.5, 0.4]) rec('scaledCurtain', [c, k, sizes], (cc, kk, s) => E.scaledCurtain(W, cc, SC.scaling([1000, 2000], kk), s));
fs.writeFileSync(process.argv[2], JSON.stringify({ cases }));

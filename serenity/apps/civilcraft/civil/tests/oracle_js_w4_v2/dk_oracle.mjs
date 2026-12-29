// node --import ./loader.mjs dk_oracle.mjs > desckeys_w4_oracle.json   (APP = the 0.17.0 app folder; default ./app)
// desckeys.js 0.17: cleanDescKeys (layer, es, existing), cleanLineCodes (pc, pt), parseDesc (curve codes), figures (curves, heightless
// controls), figureLine and pointStyler.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const D = await import(pathToFileURL(resolve(APP, 'desckeys.js')).href);
const out = { keys: [], codes: [], parse: [], figs: [], styler: [] };
const keyLists = [
  [{ code: 'ep*', group: 'EP', use: 'breakline', label: 'Edge of pavement', layer: '  C-ROAD\u0001EDGE ', es: ' Road edge ', existing: true }, { code: 'tree', es: 'Tree' }, { code: 'bad code!' }, { code: 'X?', existing: false, es: '', layer: '' }],
  [{ code: 'a b', group: 'g r', use: 'nope', label: 'l\nm' }, null, 5, { code: '' }, { code: 'C-1/#', es: 'x'.repeat(100), layer: 'y'.repeat(100) }],
  'x', null, [], [{ code: 'T', existing: 1 }],
];
for (const l of keyLists) out.keys.push({ l, r: D.cleanDescKeys(l) });
const codeInputs = [
  undefined, null, 'str', {}, { on: false },
  { begin: 'b, beg', end: ['E', 'B'], close: 'c;e', pc: ['pc', 'x', 'B'], pt: 'pt PC' },
  { pc: 'PC1 pc2', pt: ['PT'] }, { pc: [], pt: 'zz' }, { begin: ['B'], end: ['END'], close: ['CLO'], pc: ['END', 'P'], pt: ['P', 'Q', 'Q'] },
  { pc: 'p c' }, { pt: 5 },
];
for (const c of codeInputs) out.codes.push({ c: c === undefined ? '$undefined' : c, r: D.cleanLineCodes(c) });
const lcs = [D.cleanLineCodes({ pc: ['PC'], pt: ['PT'] }), D.cleanLineCodes({ on: false, pc: ['PC'], pt: ['PT'] }), D.DEFAULT_LINE_CODES];
const descs = ['EP', 'EP PC', 'EP PT', 'EP B', 'EP B PC', 'EP PC B', 'EP PC C', 'EP PC C more words', 'EP x PC', 'EP x y PC', 'EP PT E', 'EP C PT tail', '  ', '', 'ep   pc   end   a  b', 'EP PC PT', 'EP PC X Y', 'EP E PC'];
for (const d of descs) for (let i = 0; i < lcs.length; i++) out.parse.push({ d, lc: i, r: D.parseDesc(d, lcs[i]) });
out.parse.push({ d: null, lc: 0, r: D.parseDesc(null, lcs[0]) });
const mk = (arr) => arr.map(([n, x, y, z, d]) => ({ n: String(n), x, y, z, d }));
// a PC → PT curve run along a quarter circle of radius 10, closed shape, heightless controls, several codes and number orders
const arc = [];
for (let k = 0; k <= 6; k++) { const a = (Math.PI / 2) * (k / 6); arc.push([100 + k, 10 * Math.cos(a), 10 * Math.sin(a), 5 + k * 0.1, k === 0 ? 'EP B PC' : k === 6 ? 'EP PT' : 'EP']); }
const sets = {
  arc: mk(arc),
  arc2: mk([...arc.slice(0, 3).map((r) => r.slice()), [110, 20, 0, 1, 'EP E'], [200, 0, 0, 1, 'FL B'], [201, 5, 0, 1, 'FL'], [202, 5, 5, 1, 'FL PC'], [203, 6, 8, 2, 'FL'], [204, 9, 9, 3, 'FL PT'], [205, 0, 5, 1, 'FL C']]),
  hole: mk([[1, 0, 0, 1, 'W B'], [2, 5, 0, 1, 'W'], [3, 5, 5, null, 'W'], [4, 9, 9, 2, 'W'], [5, 12, 9, 2, 'W E'], [6, 0, 0, null, 'W B'], [7, 1, 1, 3, 'W'], [8, 2, 2, 3, 'W C'], [9, 3, 1, null, 'V'], [10, 4, 4, 2, 'V']]),
  collinear: mk([[1, 0, 0, 1, 'S B PC'], [2, 5, 0, 1, 'S'], [3, 10, 0, 1, 'S PT'], [4, 15, 0, 1, 'S PC'], [5, 16, 0, 1, 'S PT'], [6, 20, 1, 1, 'S E']]),
  twocurves: mk([[1, 0, 0, 1, 'K B'], [2, 3, 1, 1, 'K PC'], [3, 5, 4, 1, 'K'], [4, 8, 5, 1, 'K PT'], [5, 12, 5, 1, 'K PC'], [6, 14, 3, 1, 'K'], [7, 15, 0, 1, 'K PT'], [8, 20, 0, 2, 'K PT'], [9, 22, 2, 2, 'K PC'], [10, 25, 4, 2, 'K E']]),
  numbers: mk([[10, 0, 0, 1, 'N B'], [9, 1, 0, 1, 'N'], ['2', 1, 1, 1, 'N PC'], ['a1', 0, 1, 1, 'N'], ['a10', 0, 2, 1, 'N PT'], [1, 0, 3, 1, 'N C']]),
};
for (const [k, pts] of Object.entries(sets)) {
  const keys = k === 'hole' ? [{ code: 'W', group: 'WALL' }] : [];
  for (const [lk, lc] of [['pcpt', lcs[0]], ['off', lcs[1]], ['plain', lcs[2]]]) {
    const f = D.figures(pts, { keys, lineCodes: lc });
    out.figs.push({ k, lk, keys, pts, lc, figs: f, lines: f.map((x) => D.figureLine(x)) });
  }
}
out.figs.push({ k: 'only', lk: 'pcpt', keys: [{ code: 'W', group: 'WALL' }], pts: sets.hole, lc: lcs[0], only: ['WALL'], figs: D.figures(sets.hole, { keys: [{ code: 'W', group: 'WALL' }], lineCodes: lcs[0], only: new Set(['WALL']) }) });
// figureLine on hand-made figures
const P = (x, y, z) => ({ x, y, z });
const hand = [
  { pts: [P(0, 0, 0), P(1, 1, 1), P(2, 0, 2)], curves: [[0, 2]] }, { pts: [P(0, 0, 0), P(1, 0, 1)], curves: [[0, 1]] }, { pts: [P(0, 0, 0), P(1, 1, 1), P(2, 0, 2)], curves: [[1, 2], [0, 2]] },
  { pts: [P(0, 0, 0), P(1, 1, 1), P(2, 0, 2), P(3, 0, 3), P(4, 1, 4), P(5, 0, 5)], curves: [[0, 2], [3, 5]] }, { pts: [P(0, 0, 0), P(1, 1, 1), P(2, 0, 2)], curves: [[0, 9]] }, { pts: [P(0, 0, 0), P(1, 1, 1), P(2, 0, 2)] },
  { pts: [P(0, 0, 0), P(0, 1, 1), P(0, 2, 2)], curves: [[0, 2]] }, { pts: [P(0, 0, 5), P(10, 10, 6), P(20, 0, 7), P(30, -10, 8)], curves: [[0, 3]] }, { pts: [P(0, 0, 5), P(5, 5, 6), P(0, 10, 7)], curves: [[0, 2]] },
];
out.line = hand.map((f) => ({ f, r: D.figureLine(f) }));
// pointStyler
const sk = [[{ code: 'T*' }, { code: 'X' }], [{ code: 'T*', es: 'Tree', existing: true }, { code: 'X', es: 'X style' }, { code: 'Y', existing: true }], [{ code: 'T*', es: 'Tree' }, { code: 'T1', existing: true }]];
const sp = [{ d: 'T1 oak' }, { d: ' t2' }, { d: 'x' }, { d: 'Y a' }, { d: '' }, { d: '   ' }, { d: 'zz' }, {}, null];
for (const keys of sk) { const f = D.pointStyler(keys); out.styler.push({ keys, hasFn: !!f, r: f ? sp.map((p) => f(p)) : null, pts: sp }); }
console.log(JSON.stringify(out));

// Node oracle for curtain/layout.js and curtain-panes.js (BimCraft 0.17.0). Writes data/fp22_b4_curtain_oracle.json:
//   node tests/oracle_js/fp22_b4_curtain.mjs tests/data <bimcraft-0.17.0 release folder>
import { imp, run, save } from '../fp22_b2_lib.mjs';
const L = await imp('curtain/layout.js'), P = await imp('curtain-panes.js');
const rect = (w, h) => [[0, 0], [w, 0], [w, h], [0, h]];
const lu = (...a) => a.map((x) => (typeof x === 'number' ? { at: x, m: true } : x));
const base = { outline: rect(6000, 3000), linesU: lu(1500, 3000, 4500), linesV: lu(1000, 2000), border: true, mullion: { width: 50, depth: 100 }, panel: { thickness: 24 } };
const sys = {
  plain: base, noBorder: { ...base, border: false }, noMullion: { ...base, mullion: { width: 0 } }, noMullionObj: { outline: rect(3000, 3000), linesU: lu(1000) },
  someOff: { ...base, linesU: [{ at: 1500, m: false }, { at: 3000, m: 0 }, { at: 4500 }], linesV: [{ at: 1000, m: false }, { at: 2000, m: true }] },
  clockwise: { ...base, outline: rect(6000, 3000).reverse() },
  gable: { ...base, outline: [[0, 0], [6000, 0], [6000, 2500], [3000, 4000], [0, 2500]], linesU: lu(2000, 4000), linesV: lu(1000, 3000) },
  trapezoid: { ...base, outline: [[0, 0], [6000, 0], [5000, 3000], [1000, 3000]], linesU: lu(1500, 3000), linesV: lu(1500) },
  concave: { ...base, outline: [[0, 0], [6000, 0], [6000, 3000], [4000, 3000], [4000, 1500], [2000, 1500], [2000, 3000], [0, 3000]], linesU: lu(1000, 3000, 5000), linesV: lu(1000, 2000) },
  tooClose: { ...base, linesU: lu(0.5, 1000, 1000.4, 1500, 5999.5, 6000, -5, 7000, 'x'), linesV: [null, 5, { at: 'abc' }, { at: '1000' }, { at: 1000.2 }, { at: NaN }] },
  post: { ...base, ends: [100, 150] }, postStart: { ...base, ends: [200, null] }, postEnd: { ...base, ends: [null, 300] }, postNoBorder: { ...base, border: false, ends: [120, 120] }, postBig: { ...base, ends: [5000, 5000] }, postNeg: { ...base, ends: [-5, 'x'] },
  mitre: { ...base, ends: [{ c: 40, k: 0.5 }, { c: 60, k: -0.5 }] }, mitreStart: { ...base, ends: [{ c: 40, k: 1 }, null] }, mitreUpto: { ...base, ends: [{ c: 40, k: 0.5, upto: 1500 }, { c: 60, k: -0.5, upto: 2200 }] },
  mitreUptoHigh: { ...base, ends: [{ c: 40, k: 0.5, upto: 5000 }, { c: 40, k: 0.5, upto: 0 }] }, mitreMixed: { ...base, ends: [{ c: 40, k: 0.5, upto: 1200 }, 150] }, mitreBad: { ...base, ends: [{ c: 'x', k: 1 }, { c: 40 }] },
  mitreNoBorder: { ...base, border: false, ends: [{ c: 30, k: 0.3, upto: 1800 }, { c: 30, k: -0.3 }] },
  mitreOnGable: { ...base, outline: [[0, 0], [6000, 0], [6000, 2500], [3000, 4000], [0, 2500]], ends: [100, { c: 40, k: 1 }] },
  tiny: { ...base, outline: rect(100, 100), linesU: lu(50), mullion: { width: 80 } }, thin: { outline: rect(10, 10), border: true, mullion: { width: 6 } },
  wide: { ...base, mullion: { width: 2000 } }, negWidth: { ...base, mullion: { width: -50 } }, strWidth: { ...base, mullion: { width: '50' } }, nanWidth: { ...base, mullion: { width: 'x' } }, noMullionKey: { ...base, mullion: undefined },
  badOutline: { ...base, outline: [[0, 0], [1, 1]] }, flat: { ...base, outline: [[0, 0], [1000, 0], [2000, 0]] }, noOutline: {}, strCoords: { ...base, outline: [['0', '0'], ['6000', 0], [6000, '3000'], [0, 3000]] },
  offset: { ...base, outline: [[1000, 500], [7000, 500], [7000, 3500], [1000, 3500]], linesU: lu(2500, 4000), linesV: lu(1500) },
  skew: { ...base, outline: [[0, 0], [6000, 500], [6000, 3500], [0, 3000]] },
};
const lay = (n) => L.layoutCurtain(sys[n]);
for (const n of Object.keys(sys)) run('layoutCurtain', [n], lay);
// list helpers
const lists = { a: [{ at: 1000, m: true }, { at: 2000, m: false }, { at: 3000, m: true }], e: [], one: [{ at: 500, m: true }], odd: [{ at: 3000, m: true }, { at: 1000.5, m: false }, { at: 1000, m: true }] };
const rawLists = { a: lists.a, junk: [null, 5, { at: 'x' }, { at: 100, m: false }, { at: 200, m: 0 }, { at: 300, m: 1 }, { at: 400, m: 'no' }, { at: '500' }, { at: 600, m: null }, { at: 700.4 }, { at: 700.9 }, { at: 9999 }, { at: -3 }, { at: 'Infinity' }], nul: null, e: [] };
for (const n of Object.keys(rawLists)) for (const [lo, hi, tol] of [[0, 1000, undefined], [0, 5000, 100], [-10, 800, 0.5]]) run('cleanLines', [n, lo, hi, tol], (nn, a, b, c) => L.cleanLines(rawLists[nn], a, b, c));
for (const [lo, hi, sp, m] of [[0, 6000, 1000, true], [0, 6000, 1000, false], [0, 6000, 1500, undefined], [100, 1000, 450, true], [0, 100, 1, true], [0, 100, 0.5, true], [0, 100, 30, 0], [0, 1e7, 1e5, true], [0, 100, NaN, true], [0, 100, 100, true]]) run('linesAtSpacing', [lo, hi, sp, m === undefined ? null : m], (a, b, c, d) => L.linesAtSpacing(a, b, c, d === null ? undefined : d));
for (const n of ['a', 'e', 'one', 'odd']) {
  for (const at of [0, 1000, 1000.5, 1500, 2999.2, 5000]) for (const m of [true, false, null]) run('addLine', [n, at, m], (nn, a, mm) => L.addLine(lists[nn], a, mm === null ? undefined : mm));
  for (const i of [0, 1, 2, 5]) { run('removeLine', [n, i], (nn, k) => L.removeLine(lists[nn], k)); for (const at of [0, 1000, 2500, 3000.5]) run('moveLine', [n, i, at], (nn, k, a) => L.moveLine(lists[nn], k, a)); }
  for (const on of [true, false]) { run('setMullions', [n, on, null], (nn, o, i) => L.setMullions(lists[nn], o, i === null ? undefined : i)); for (const i of [0, 1, 7]) run('setMullions', [n, on, i], (nn, o, k) => L.setMullions(lists[nn], o, k)); }
  for (const at of [0, 1000, 1400, 1500, 1600, 2500, 9999, -5]) run('nearestLine', [n, at], (nn, a) => L.nearestLine(lists[nn], a));
  run('linesText', [n], (nn) => L.linesText(lists[nn]));
}
run('linesText', ['frac'], () => L.linesText([{ at: 1234.56789, m: true }, { at: 0.0004, m: false }, { at: 1e21, m: true }, { at: -2.5, m: true }]));
for (const t of ['', '1500:1;3000:0', ' 1500 : 1 ; 3000:0;;', '1500', '1500:0', '1500:1:2', 'x:1;5:0', ':1', '1e3:1', '  ', ';;', '7:00', '-5:1', '1500:yes', 'Infinity:1', '0x10:0']) run('parseLines', [t], L.parseLines);
run('parseLines', [null], L.parseLines); run('parseLines', [5], L.parseLines);
// panes
const types = [{ id: 'p1', name: ' Spandrel ', kind: 'solid', thickness: 30, material: ' Steel ' }, { id: 'p2', name: 'Vision', kind: 'glass', thickness: -2 }, { id: 'p3', name: 'Own', kind: 'own', thickness: 900, material: 5 }, { id: 'p1', name: 'dup' }, { id: 'p12345', name: 'long' }, { id: 'q1', name: 'bad' }, { id: 'p4', name: '   ' }, { id: 'p5', name: 'x'.repeat(100), kind: 'weird', thickness: 'abc', material: 'm'.repeat(150) }, null, 5, { id: 5, name: 'n' }, { name: 'n' }, { id: 'p6', name: 'six', thickness: '12' }, { id: 'p0', name: 'zero' }];
const typeInputs = { list: types, json: JSON.stringify(types), badjson: '{x', nul: null, num: 5, obj: { id: 'p1', name: 'x' }, huge: 'x'.repeat(400001), many: Array.from({ length: 60 }, (_, i) => ({ id: 'p' + i, name: 'T' + i })) };
for (const n of Object.keys(typeInputs)) run('cleanPaneTypes', [n], (nn) => P.cleanPaneTypes(typeInputs[nn]));
const panes = [{ at: [100, 200], type: 'empty' }, { at: [1, 2], type: 'solid' }, { at: [1, 2], type: 'glass' }, { at: [1, 2], type: 'p1' }, { at: [1e7, 0], type: 'p1' }, { at: [1e6, -1e6], type: 'p9999' }, { at: [1, 'x'], type: 'p1' }, { at: [1], type: 'p1' }, { at: 'x', type: 'p1' }, { at: [1, 2], type: 'p12345' }, { at: [1, 2], type: 'q1' }, { at: [1, 2], type: 5 }, { at: [NaN, 1], type: 'p1' }, null, 5, { at: [1, 2, 3], type: 'p2' }];
const paneInputs = { list: panes, json: JSON.stringify(panes), badjson: '[x', nul: null, many: Array.from({ length: 2100 }, (_, i) => ({ at: [i, i], type: 'solid' })) };
for (const n of Object.keys(paneInputs)) run('cleanPaneList', [n], (nn) => P.cleanPaneList(paneInputs[nn]));
run('allTypes', [0], () => P.allTypes()); run('allTypes', [1], () => P.allTypes([{ id: 'p1', name: 'x' }]));
for (const t of [null, undefined, { kind: 'glass' }, { kind: 'solid' }, { kind: 'empty' }, {}]) run('glazed', [t], (x) => P.glazed(x));
// panelTypes on the plain layout and a cut one
const own = P.cleanPaneTypes(types);
const L0 = L.layoutCurtain(sys.plain), Lg = L.layoutCurtain(sys.gable), Lm = L.layoutCurtain(sys.mitreUpto);
const layouts = { plain: L0, gable: Lg, mitre: Lm };
const centres = (l) => l.panels.map((p) => [(p.cell.reduce((s, q) => s + q[0], 0) / p.cell.length), (p.cell.reduce((s, q) => s + q[1], 0) / p.cell.length)]);
const configs = {
  none: { panes: [], paneTypes: own }, undef: {}, some: { panes: centres(L0).slice(0, 6).map((at, i) => ({ at, type: ['empty', 'solid', 'glass', 'p1', 'p2', 'p3'][i] })), paneTypes: own },
  dup: { panes: [{ at: centres(L0)[0], type: 'solid' }, { at: centres(L0)[0], type: 'empty' }, { at: [-5, -5], type: 'solid' }, { at: centres(L0)[1], type: 'nope' }], paneTypes: own },
  gable: { panes: centres(Lg).map((at, i) => ({ at, type: i % 3 === 0 ? 'solid' : i % 3 === 1 ? 'p1' : 'empty' })), paneTypes: own },
  mitre: { panes: centres(Lm).map((at, i) => ({ at, type: i % 2 ? 'p3' : 'glass' })), paneTypes: own }, edge: { panes: [{ at: [6000, 3000], type: 'solid' }, { at: [0, 0], type: 'empty' }, { at: [3000, 3000], type: 'p2' }], paneTypes: own },
};
for (const [cn, c] of Object.entries(configs)) for (const ln of ['plain', 'gable', 'mitre']) run('panelTypes', [cn, ln], (a, b) => P.panelTypes(configs[a], layouts[b], layouts[b].panels));
run('panelTypes', ['some', 'plain', 'cut'], () => P.panelTypes(configs.some, L0, L.layoutCurtain(sys.noBorder).panels));
run('panelTypes', ['some', 'plain', 'cut2'], () => P.panelTypes(configs.some, L0, L.layoutCurtain(sys.post).panels));
// the long inputs ('huge', 'many') are made again by the Rust test, not kept in the file
const slim = (o, ks) => Object.fromEntries(Object.entries(o).filter(([k]) => !ks.includes(k)));
save('fp22_b4_curtain_oracle.json', { sys, lists, rawLists, typeInputs: slim(typeInputs, ['huge', 'many']), paneInputs: slim(paneInputs, ['many']), configs, layoutNames: Object.keys(layouts) });

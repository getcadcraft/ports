// The Node oracle for view-display.js, hand-lines.js, sheet-own-notes.js, stair-plan-graphics.js and plan-regions.js
// (BimCraft 0.17.0): writes tests/data/fp19f_b_oracle.json.
//   node tests/fp19f_b_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const VD = await imp('view-display.js'), HL = await imp('hand-lines.js'), ON = await imp('sheet-own-notes.js'), SG = await imp('stair-plan-graphics.js'), PR = await imp('plan-regions.js');
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : ArrayBuffer.isView(v) ? Array.from(v) : v instanceof Set ? [...v] : v)));
const cases = [];
const add = (fn, args, f) => { let out; try { out = clean(f(...clean(args))); } catch (e) { out = { $throws: String(e.message) }; } cases.push({ fn, args: clean(args), out }); };

// ---- view-display
const settings = [null, undefined, 5, 'x', [], {}, { halftone: true }, { halftone: 1 }, { seeThrough: 30 }, { seeThrough: '40.6' }, { seeThrough: 250 }, { seeThrough: -3 }, { seeThrough: 'a' }, { halftone: true, seeThrough: 100 }];
for (const s of settings) { add('cleanSetting', [s], VD.cleanSetting); add('fillAlpha', [s && typeof s === 'object' ? VD.cleanSetting(s) : null], VD.fillAlpha); }
const disp = { byElement: { g1: { halftone: true }, g2: { seeThrough: 50 }, g3: {}, '12': { seeThrough: 10 }, '3': { halftone: true }, __proto__x: { halftone: true }, [' '.repeat(90)]: { halftone: true }, '': { halftone: true } }, byCategory: { IfcWall: { halftone: true }, IfcDoor: { seeThrough: 80 }, IfcSlab: {}, constructor: { halftone: true }, other: 7 } };
const dummies = [undefined, null, {}, { byElement: 'x' }, { byElement: [{ halftone: true }, 5], byCategory: [] }, disp];
for (const d of dummies) {
  add('cleanDisplay', [d], VD.cleanDisplay); add('isEmptyDisplay', [d], VD.isEmptyDisplay); add('serializeDisplay', [d], VD.serializeDisplay); add('templateDisplay', [d], VD.templateDisplay);
  add('clearAllElements', [d], VD.clearAllElements);
  for (const [g, c] of [['g1', 'IfcWall'], ['g2', null], ['g3', 'IfcDoor'], ['zz', 'IfcDoor'], ['zz', 'IfcSlab'], ['12', 'x'], ['zz', 'constructor']]) add('displayOf', [d, g, c], VD.displayOf);
  add('setElements', [d, ['g1', 'new', '__proto__', '7', 'g9'], { halftone: true, seeThrough: 20 }], VD.setElements);
  add('setElements', [d, ['g2', '5'], null], VD.setElements);
  add('clearElements', [d, ['g1', 'g2', 'nope']], VD.clearElements);
  add('setCategory', [d, 'IfcWall', { seeThrough: 40 }], VD.setCategory); add('setCategory', [d, 'IfcWall', null], VD.setCategory); add('setCategory', [d, 'IfcDoor', {}], VD.setCategory); add('setCategory', [d, '__proto__', { halftone: true }], VD.setCategory);
  add('countElements', [d, null], VD.countElements); add('countElements', [d, ['g1', 'g2']], (x, l) => VD.countElements(x, l ? new Set(l) : undefined));
  add('pruneDisplay', [d, ['g1', 'g3', '12']], (x, l) => VD.pruneDisplay(x, new Set(l))); add('pruneDisplay', [d, null], VD.pruneDisplay);
}
for (const t of ['', null, 'null', '{', JSON.stringify(disp), '{"byCategory":{"A":{"halftone":true}}}', '[1]', '"x"']) add('parseDisplay', [t], VD.parseDisplay);
add('halftoneColor', [{ halftone: true }, '#112233'], VD.halftoneColor); add('halftoneColor', [{ halftone: false }, '#112233'], VD.halftoneColor); add('halftoneColor', [null, '#112233'], VD.halftoneColor);
for (const it of [{ t: 'fill', color: '#336699' }, { t: 'line', g: 0.2 }, { t: 'line', g: 1 }, { t: 'text', s: 'x' }, { t: 'fill', g: 0.5, color: '' }, { t: 'line' }, { t: 'fill', color: 'red' }]) for (const [ht, al] of [[false, 1], [true, 1], [false, 0.5], [true, 0.25], [false, null]]) add('paleItem', [it, ht, al], (a, b, c) => VD.paleItem(a, b, c ?? undefined));
const who = { w1: { guid: 'g1', category: 'IfcWall' }, w2: { guid: 'g2', category: 'IfcDoor' }, w3: { guid: 'g3', category: 'IfcSlab' }, w4: { guid: 'zz', category: 'IfcDoor' }, 7: { guid: 'g1', category: '' } };
const dscene = { walls: [{ id: 'w1' }, { id: 'w2' }, { id: 'w3', mark: true }, { id: 'w4', ht: true, seeAlpha: 0.1 }, { id: 'nope' }], symbols: [{ id: 'w1', callout: 1 }, { id: 'w2' }], cut: [], rooms: [{ id: 'w1' }], extra: 1 };
for (const d of [null, {}, disp, { byCategory: { IfcDoor: { seeThrough: 80 } } }]) add('applyDisplayToScene', [dscene, d], (s, dd) => VD.applyDisplayToScene(s, dd, (x) => who[x.id] || null));
const dview = { lines: [[0, 0, 1, 1, 'w1'], [1, 1, 2, 2, 'w2', 0.5], [2, 2, 3, 3, 'w3'], [3, 3, 4, 4, 'w4'], [4, 4, 5, 5], [5, 5, 6, 6, 7, 2]], cuts: [{ key: 'w1', loops: [] }, { key: 'w2' }, { key: 'zz' }, {}], faces: [{ key: 'w1' }, { key: 'w4' }, {}] };
const dwho = { w1: { guid: 'g1', category: 'IfcWall' }, w2: { guid: 'g2', category: 'IfcDoor' }, w3: { guid: 'g3', category: 'IfcSlab' }, w4: { guid: 'zz', category: 'IfcDoor' }, 7: { guid: 'g1', category: '' } };
for (const d of [null, disp, { byCategory: { IfcDoor: { seeThrough: 100 } } }]) add('applyDisplayToView', [dview, d], (s, dd) => VD.applyDisplayToView(s, dd, (k) => dwho[k] || null));

// ---- hand-lines
// long polylines are summarised (count, first, last, and the sums of x, y, i*x, i*y), as the Rust test does
const sumPoly = (p) => ({ n: p.length, first: p[0], last: p[p.length - 1], sx: p.reduce((a, q) => a + q[0], 0), sy: p.reduce((a, q) => a + q[1], 0), sxi: p.reduce((a, q, i) => a + q[0] * i, 0), syi: p.reduce((a, q, i) => a + q[1] * i, 0) });
const sumPolys = (l) => l.map(sumPoly);
const sumStrokes = (l) => l.map((s) => ({ ...sumPoly(s.pts), pass: s.pass }));
const hands = ['steady', 'loose', 'pencil', 'ink', 'ruled', 'bogus', 'constructor', '__proto__', 'toString', undefined];
for (const h of hands) for (const s of [0, 0.5, 1, 3, -1, NaN, '0.7']) add('maxDev', [h ?? null, s, 100], (a, b, c) => HL.maxDev(a ?? undefined, b, c));
for (const h of hands) { add('passLook', [h ?? null, 0], (a, b) => HL.passLook(a ?? undefined, b)); add('passLook', [h ?? null, 1], (a, b) => HL.passLook(a ?? undefined, b)); }
for (const v of [0, 0.3, 1]) for (const a of [0, 0.5, 1]) add('fade', [v, a], HL.fade);
const segs = [[0, 0, 1000, 0], [0, 0, 0, 500], [10, 20, 400, 310], [0, 0, 3, 0], [-5.04, 2.26, 800, -99.9], [0, 0, 0, 0], [1e5, 1e5, -1e5, 5e4]];
for (const h of ['steady', 'loose', 'pencil', 'ink', 'ruled']) for (const sg of segs) for (const [s, key, paper] of [[1, 'plan:abc', 0.02], [0.4, '', 0.005], [0.8, 'x', 1], [0, 'k', 0.02], [1, 'k', -1]]) add('handPath', [sg, h, s, { key, paper }], (...a) => sumPolys(HL.handPath(...a)));
for (const h of ['steady', 'pencil', 'ink', 'zz']) for (const [cx, cy, r, a0, a1] of [[0, 0, 500, 0, Math.PI / 2], [10, 5, 3000, 0, 2 * Math.PI], [0, 0, 100, 1, -2], [2, 2, 5, 0, 1], [0, 0, 2000, 0.5, 0.5 + 2 * Math.PI + 0.1]]) for (const [s, key, paper] of [[1, 'v', 0.02], [0.5, 'v2', 0.01]]) add('handArc', [cx, cy, r, a0, a1, h, s, { key, paper }], (...a) => sumPolys(HL.handArc(...a)));
for (const h of ['pencil', 'loose']) { add('handPoly', [[[0, 0], [1000, 0], [1000, 800], [0, 800]], true, h, 0.7, { key: 'p', paper: 0.02 }], (...a) => sumPolys(HL.handPoly(...a))); add('handPoly', [[[0, 0], [1000, 0], [1000, 800]], false, h, 0.7, { key: 'p', paper: 0.02 }], (...a) => sumPolys(HL.handPoly(...a))); add('handPoly', [[[5, 5]], false, h, 0.7, {}], (...a) => sumPolys(HL.handPoly(...a))); }
for (const h of ['pencil', 'ink']) {
  const H = { hand: h, strength: 0.9, key: 'view:1', paper: 0.02 };
  add('handStrokes', [[[0, 0], [1000, 0], [1000, 800]], true, H], (...a) => sumStrokes(HL.handStrokes(...a)));
  add('handSegStrokes', [[0, 0, 1000, 0, 5, 5, 900, 700, 1, 2], H], (...a) => sumStrokes(HL.handSegStrokes(...a)));
  add('handArcStrokes', [{ c: [0, 0], r: 800, a0: 3, a1: 0.2 }, H], (...a) => sumStrokes(HL.handArcStrokes(...a)));
}
for (const h of [null, undefined, {}, { hand: 'ruled', strength: 5 }, { hand: 'pencil', strength: 0.5 }, { hand: 'pencil', strength: 7 }, { hand: 'pencil', strength: '0.2' }, { hand: 'pencil', strength: 'x' }, { hand: 'pencil' }, { hand: 'zip', strength: 1 }, { hand: 'constructor', strength: 1 }, { hand: 'ink', strength: -1 }, { hand: 'loose', strength: null }, 5, 'ink']) { add('normHand', [h], HL.normHand); add('drawnHand', [h], HL.drawnHand); }
add('drawnHand', [{ hand: 'ink', strength: 0.5, key: 'k1' }], HL.drawnHand); add('drawnHand', [{ hand: 'ink', strength: '0.5', key: 'k1' }], HL.drawnHand);

// ---- sheet-own-notes
for (const r of [undefined, null, {}, { id: 'notes-12', name: '  Gen\u0001eral   notes ', text: 'a\r\nb\rc\u0007d' }, { id: 'notes-12345', name: 5, text: 'x'.repeat(9000) }, { id: 'notes-7', privateTo: 'ab12', name: 'x' }, { id: 'notes-7', privateTo: 'Ab', name: 'x' }, { id: 'notes-7', privateTo: 'a'.repeat(13) }, { id: ' notes-1', text: null }, { name: 'n'.repeat(100), text: ['a', 'b'] }]) { add('cleanSet', [r], ON.cleanSet); add('cleanCalcSet', [r], ON.cleanCalcSet); }
add('cleanSet', [{ id: 'calc-1', name: 'x' }], ON.cleanSet); add('cleanCalcSet', [{ id: 'calc-12', name: 'x', text: 'y'.repeat(5000) }], ON.cleanCalcSet);
const placed = [{ set: 'notes-1', columns: 2, x: 10, y: 20, width: 90, from: 3.6 }, { set: 'notes-2', columns: 9 }, { set: 'notes-2', columns: 0 }, { set: 'notes-2', columns: 'x', x: '5', y: 5000, width: 5 }, { set: 'nope' }, { set: 'notes-3', columns: -4, x: null, y: 4 }, { set: 'notes-4', width: '1e9' }, null, 7, { set: 'notes-5', x: '', y: 3 }];
add('cleanPlaced', [placed], ON.cleanPlaced); add('cleanPlaced', [Array.from({ length: 12 }, (_, i) => ({ set: 'notes-' + i }))], ON.cleanPlaced); add('cleanPlaced', [null], ON.cleanPlaced); add('cleanPlaced', ['x'], ON.cleanPlaced);
add('cleanCalcPlaced', [[{ set: 'calc-1', x: 3, y: 4, width: 10 }, { set: 'calc-2', width: 5000 }, { set: 'notes-1' }, { set: 'calc-12345' }]], ON.cleanCalcPlaced);
for (const r of [null, undefined, 5, {}, [], { x: 1, y: 2, lines: true, fills: 1, columns: 3.4 }, { columns: 99, lines: 'true' }, { x: 'a', y: 1 }, 'str']) { add('cleanSymbolPlace', [r], ON.cleanSymbolPlace); add('cleanLegendFit', [r], ON.cleanLegendFit); }
add('cleanLegendFit', [{ max: 5 }], ON.cleanLegendFit); add('cleanLegendFit', [{ max: 9999 }], ON.cleanLegendFit); add('cleanLegendFit', [{ max: -1 }], ON.cleanLegendFit);
const markup = ['# Title\n1. first note\n2) second\n   continues here\n- bullet\n* another\n\nplain paragraph\njoined line\n\n## Heading two\n1. restart\n\n\n\n3. gap', '', '   \n\n', 'x\n   indented\n  more\nnext', '#### too deep\n#nospace\n1.nospace\n-no\n- ok\n\t tab line\n## H\n100. big\n1000. toobig', 'one\r\ntwo\rthree\u0001four\n\n\n# A\n\n1. x'];
for (const m of markup) add('parseMarkup', [m], ON.parseMarkup);
for (const [t, v] of [['Sheet {sheet.number} of {date} {x.y} {a.b.c} {name}', { 'sheet.number': 'A-101', date: ' 2026-01-02 ', 'x.y': '' }], ['{a}{b}{c}', { a: 1, b: null, c: 'z\u0001z' }], ['no fields', {}], ['{a}', null], ['{A} {1a} {a.1}', { a: 'q', '1a': 'r', 'a.1': 's' }], ['{toString} {constructor}', {}]]) add('fillFields', [t, v ?? {}], (a, b) => ON.fillFields(a, b));
const meas = { est: undefined, alt: (s, size, bold) => s.length * size * 0.4 + (bold ? 1 : 0) };
const M = (id) => meas[id];
for (const [t, room, size, bold, mid] of [['the quick brown fox jumps over the lazy dog', 30, 7, false, 'est'], ['averyveryverylongwordthatdoesnotfit anywhere', 20, 7, false, 'est'], ['short', 100, 7, true, 'alt'], ['', 10, 7, false, 'est'], ['a b c d e f g h i j', 5, 7, false, 'alt'], ['x  y   z', 12, 9, false, 'alt'], ['\u00e9\u00e9\u00e9\u00e9\u00e9\u00e9\u00e9\u00e9\u00e9\u00e9\u00e9\u00e9', 15, 7, false, 'est'], ['w', 0.01, 7, false, 'est']]) add('wrapText', [t, room, size, bold, mid], (a, b, c, d, e) => ON.wrapText(a, b, c, M(e), d));
const note = { id: 'notes-1', name: 'General', text: '# General notes\n1. All dimensions are in millimetres unless noted otherwise. Check on site before ordering any materials.\n2. Do not scale from drawings.\n3. Report discrepancies to the architect.\n   Continued line for the third note.\n\n## Fire\n- Doors shall be fire rated as shown on the schedule and the fire strategy drawing.\n- Penetrations sealed.\n\nPlain closing paragraph for {sheet.number} dated {date} {missing.field}.\n1. Again one\n2. Again two\n3. three\n4. four\n5. five\n6. six\n7. seven' };
for (const [w, h, c, size, mid, skip] of [[70, 1e6, 1, 7, 'est', 0], [70, 60, 1, 7, 'est', 0], [150, 1e6, 3, 7, 'alt', 0], [150, 40, 2, 8, 'alt', 0], [60, 20, 4, 7, 'est', 0], [70, 1e6, 1, 7, 'est', 2], [40, 5, 2, 7, 'est', 0], [10, 1e6, 2, 7, 'est', 0], [200, 1e6, 9, 6, 'alt', 0], [70, 1e6, 'x', 7, 'est', 0]]) { add('layOutNotes', [note, w, h, c, size, mid, skip], (s, ww, hh, cc, sz, m, sk) => ON.layOutNotes(s, { width: ww, height: hh, columns: cc, size: sz, measure: M(m), values: { 'sheet.number': 'A-101', date: '2026-12-28' }, skip: sk })); }
add('layOutNotes', [{ text: '' }, 70, 1e6, 1, 7, 'est', 0], (s, ww, hh, cc, sz, m, sk) => ON.layOutNotes(s, { width: ww, height: hh, columns: cc, size: sz, measure: M(m), skip: sk }));
add('layOutNotes', [null, 70, 1e6, 1, 7, 'est', 0], (s, ww, hh, cc, sz, m, sk) => ON.layOutNotes(s, { width: ww, height: hh, columns: cc, size: sz, measure: M(m), skip: sk }));
const lay = ON.layOutNotes(note, { width: 150, columns: 2, measure: undefined, values: {} });
add('ownNotesItems', [lay, 20, 250], (l, x, y) => ON.ownNotesItems(l, { x, y }));
const calc = { rows: [{ name: 'Area', formula: 'w * h', text: '12.5 m2' }, { note: 'A note row that is rather long and wraps across the table width several times' }, { name: 'Bad', formula: '1/', error: 'syntax error here', text: '' }, { name: 'Last', formula: 'a+b', text: '7' }] };
for (const [c, w, h, size, mid] of [[calc, 120, 1e6, 7, 'est'], [calc, 90, 30, 7, 'alt'], [{ rows: [], error: 'Cannot read the calc' }, 120, 1e6, 7, 'est'], [null, 120, 1e6, 7, 'est'], [{ rows: [{ note: 'only note' }] }, 20, 1e6, 8, 'est']]) add('layOutCalc', [{ name: 'Calc set one' }, c, w, h, size, mid], (s, cc, ww, hh, sz, m) => ON.layOutCalc(s, cc, { width: ww, height: hh, size: sz, measure: M(m) }));
add('layOutCalc', [null, calc, 120, 1e6, 7, 'est'], (s, cc, ww, hh, sz, m) => ON.layOutCalc(s, cc, { width: ww, height: hh, size: sz, measure: M(m) }));
const cl = ON.layOutCalc({ name: 'Calc' }, calc, {});
add('calcItems', [cl, 10, 200], (l, x, y) => ON.calcItems(l, { x, y }));

// ---- stair-plan-graphics
for (const s of [undefined, null, 5, {}, [], { detail: 'full', text: true, numbers: 'all', breakLine: false, above: false }, { detail: 'bogus', text: 'true', numbers: 'zz', breakLine: 0, above: null }, { numbers: 'fifth' }, { numbers: 'ends', above: 'x' }]) { add('cleanStairSettings', [s], SG.cleanStairSettings); add('sameStairSettings', [s, {}], SG.sameStairSettings); add('sameStairSettings', [s, s], SG.sameStairSettings); }
for (const v of [null, {}, { stairs: { detail: 'full' } }, { stairs: { detail: 'scale' }, scale: 20 }, { scale: 50 }, { scale: 75 }, { scale: 100 }, { scale: 199 }, { scale: 200 }, { scale: 500 }, { scale: 0 }, { scale: '100' }, { stairs: { detail: 'outline' }, scale: 20 }, { scale: -5 }]) add('stairDetailFor', [v], SG.stairDetailFor);
const tr = (x0, y0, w, h) => [[x0, y0], [x0 + w, y0], [x0 + w, y0 + h], [x0, y0 + h]];
const flight = (n) => ({ kind: 'flight', treads: Array.from({ length: n }, (_, i) => ({ poly: tr(i * 280, 0, 280, 1000), z: 175 * (i + 1), i: i + 1 })) });
const layout = { riser: 175, outline: [tr(0, 0, 2800, 1000)], pieces: [flight(10)], walk: [[100, 500], [1500, 500], [2600, 500]], sides: [[[0, 0], [2800, 0]], [[0, 1000], [2800, 1000]]] };
const layout2 = { riser: 175, outline: [tr(0, 0, 3000, 2000)], pieces: [flight(5), { kind: 'landing', poly: tr(1400, 0, 1000, 1000), z: 875 }, { kind: 'winders', treads: [{ poly: [[0, 0], [100, 0], [100, 100]], z: 1050, i: 6 }, { poly: [[0, 0], [100, 100], [0, 100]], z: 1225, i: 7 }] }, { kind: 'flight', spiral: true, treads: [{ poly: tr(0, 0, 50, 50), z: 1400, i: 8 }] }], walk: [[0, 0], [10, 10]], built: { mode: 'stringers', plate: 40 } };
const stairs = [{ layout }, { layout: layout2 }, { layout: { ...layout, error: 'x' }, outline: [tr(0, 0, 10, 10)] }, { outline: [tr(0, 0, 100, 100)] }, { layout: { pieces: [] }, outline: [] }, null, { layout: { ...layout, built: { mode: 'stringers', plate: 70 } } }];
for (const st of stairs) for (const o of [{ detail: 'outline', cutZ: 1000 }, { detail: 'simple', cutZ: 1000 }, { detail: 'full', cutZ: 900, show: { numbers: 'all', text: true } }, { cutZ: 'x' }, { detail: 'full', cutZ: 800, show: { numbers: 'fifth', above: false, breakLine: false, text: true }, upText: 'DOWN' }, { detail: 'zz', cutZ: 1500, show: { numbers: 'ends' } }, {}, { detail: 'full', cutZ: 5000 }, { detail: 'full', cutZ: -10 }]) add('stairPlanGraphics', [st, o], SG.stairPlanGraphics);

// ---- plan-regions
let seed = 12345; const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const sq = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const R = (id, pts, o = {}) => ({ id, pts, cut: 1200, top: 0, bottom: 0, depth: 50, ...o });
const lists = [undefined, null, 'x', [], [R('r1', sq(0, 0, 5000, 3000)), R('r1', sq(10000, 0, 2000, 2000)), R('x', sq(0, 5000, 3000, 3000), { top: -5, depth: -5 }), R(undefined, sq(9000, 9000, 2000, 2000))], [R('r2', [[0, 0], [10, 0]]), R('r3', [[0, 0], [100, 0], [100, 10], [0, 10]]), R('r4', [[0, 0], [1000, 0], [0, 1000], [1000, 1000]]), R('r5', sq(0, 0, 500, 500), { cut: 'x' }), R('r6', sq(0, 0, 500, 500), { cut: '1200', top: null, bottom: '5' }), null, 5, R('r7', [['a', 1], [1, 2], [3, 4]])], [R('r1', sq(0.004, 0.006, 1000.555, 999.995))], Array.from({ length: 110 }, (_, i) => R('r' + (i + 1), sq(i * 1000, 0, 500, 500))), [R('r9', sq(0, 0, 500, 500)), { ...R('r9', sq(1000, 0, 500, 500)) }, R('r1234567', sq(2000, 0, 500, 500)), R('r0003', sq(3000, 0, 500, 500))]];
for (const l of lists) { add('cleanRegions', [l], PR.cleanRegions); add('serializeRegions', [l], PR.serializeRegions); }
for (const t of [undefined, '', null, 'not json', JSON.stringify(lists[4]), '{"a":1}', '[]', JSON.stringify(lists[6])]) add('parseRegions', [t], PR.parseRegions);
for (const [r, h] of [[R('a', sq(0, 0, 500, 500)), 3000], [R('a', sq(0, 0, 500, 500), { top: 1000, cut: 2000 }), 3000], [R('a', sq(0, 0, 500, 500), { bottom: 5000 }), 3000], [R('a', sq(0, 0, 500, 500), { depth: -1 }), 3000], [R('a', sq(0, 0, 50, 50)), 3000], [R('a', [[0, 0], [1000, 0], [0, 1000], [1000, 1000]]), 3000], [R('a', [[0, 0], [1, 1]]), 3000], [{ pts: null }, 3000], [null, 3000], [R('a', sq(0, 0, 500, 500)), undefined], [R('a', sq(0, 0, 500, 500), { top: 800 }), 1e9]]) add('regionProblem', [r, h], (a, b) => PR.regionProblem(a, b));
for (const p of [sq(0, 0, 10, 10), [[0, 0], [10, 0], [10, 10], [0, 10]].reverse(), [[0, 0], [4, 0], [4, 4], [2, 1]], [[0, 0]], []]) add('area', [p], PR.area);
const L = [[0, 0], [100, 0], [100, 100], [50, 50], [0, 100]];
for (const [x, y] of [[50, 20], [50, 80], [-5, 5], [100, 50], [100.005, 50], [100.5, 50], [50, 50], [0, 0], [30, 100], [50, 100.2]]) add('inOutline', [x, y, L], PR.inOutline);
const flat = [-20, 10, 120, 10, 50, 40, 50, 90, 0, 0, 100, 100, 30, -10, 30, 150, 100, 0, 100, 100, -50, 50, 150, 50];
add('clipSegments', [flat, L, true], PR.clipSegments); add('clipSegments', [flat, L, false], PR.clipSegments); add('clipSegments', [[], L, true], PR.clipSegments); add('clipSegments', [null, L, true], PR.clipSegments); add('clipSegments', [[0, 0, 1], L, true], PR.clipSegments);
const A = sq(0, 0, 100, 100), B = sq(50, 50, 100, 100), C = sq(25, 25, 50, 50), D = sq(200, 200, 10, 10), Z = [[0, 0], [100, 0], [100, 100], [0, 100], [0, 0]];
for (const [loops, poly] of [[[A], B], [[B], A], [[A], C], [[C], A], [[A], D], [[A, C], B], [[A], A], [[A], [[100, 0], [200, 0], [200, 100], [100, 100]]], [[A], [[0, 50], [100, 50], [100, 150], [0, 150]]], [[A, B], sq(20, 20, 200, 30)], [[[[0, 0], [100, 0], [50, 100]]], [[0, 40], [100, 40], [100, 60], [0, 60]]], [[A, sq(10, 10, 80, 80)], sq(40, -10, 20, 120)], [[], A], [[[[0, 0], [1, 1]]], A], [[L], sq(40, 40, 30, 30)], [[sq(0, 0, 1000, 1000), sq(100, 100, 300, 300)], sq(200, 200, 500, 500)], [[Z], B]]) for (const op of ['and', 'sub']) { add('booleanLoops', [loops, poly, op], PR.booleanLoops); add('booleanPieces', [loops, poly, op], (a, b, c) => PR.booleanPieces(a, b, c)); }
for (let k = 0; k < 12; k++) { const rp = (n) => Array.from({ length: n }, (_, i) => { const a = (i / n) * 2 * Math.PI, r = 20 + rnd() * 60; return [50 + r * Math.cos(a) + rnd(), 50 + r * Math.sin(a) + rnd()]; }); const a = rp(5 + (k % 5)), b = sq(rnd() * 40, rnd() * 40, 20 + rnd() * 60, 20 + rnd() * 60); for (const op of ['and', 'sub']) add('booleanLoops', [[a], b, op], PR.booleanLoops); add('regionsOverlap', [{ pts: a }, { pts: b }], PR.regionsOverlap); }
add('regionsOverlap', [{ pts: A }, { pts: D }], PR.regionsOverlap); add('regionsOverlap', [{ pts: A }, { pts: C }], PR.regionsOverlap); add('regionsOverlap', [{ pts: A }, { pts: sq(100, 0, 100, 100) }], PR.regionsOverlap);
const base = {
  walls: [{ pieces: [sq(0, 0, 400, 40), sq(0, 360, 400, 40)], layers: [{ polys: [sq(0, 0, 400, 40)], hatch: [0, 20, 400, 20], k: 1 }], boundaries: [{ paths: [[[0, 0], [400, 0], [400, 400]]] }], guid: 'w1' }, { poly: sq(100, 100, 50, 50) }, { pieces: [sq(1000, 1000, 40, 40)] }],
  symbols: [{ lines: [[0, 0, 400, 400]], thin: [[0, 200, 400, 200]], arcs: [{ c: [200, 200], r: 150, a0: 0, a1: 3 }], texts: [{ p: [50, 50], s: 'a' }, { p: [350, 350], s: 'b' }], solid: [sq(10, 10, 100, 100)] }, { poly: sq(0, 0, 10, 10) }, { poly: sq(500, 500, 10, 10) }, { lines: [[1000, 1000, 1100, 1100]] }],
  cut: [{ segs: [0, 0, 400, 0, 0, 100, 400, 100], loops: [[0, 0, 400, 0, 400, 400, 0, 400, 0, 0]] }, { segs: [], loops: [] }], below: [{ segs: [0, 300, 400, 300], pts: [[10, 10], [390, 390]] }], above: [{ segs: [10, 10, 20, 20] }], through: [{ pieces: [sq(100, 0, 100, 400)] }], rooms: [{ n: 1 }], dims: [{ n: 2 }],
};
const partScene = { walls: [{ pieces: [sq(0, 0, 400, 400)], guid: 'p1' }], symbols: [{ lines: [[0, 0, 400, 400]] }], cut: [{ segs: [0, 50, 400, 50], loops: [] }], below: [{ segs: [0, 60, 400, 60] }], above: [], through: [] };
add('mergeRegionScenes', [base, []], PR.mergeRegionScenes);
add('mergeRegionScenes', [base, [{ pts: sq(100, 100, 200, 200), scene: partScene }]], PR.mergeRegionScenes);
add('mergeRegionScenes', [base, [{ pts: sq(100, 100, 200, 200), scene: partScene }, { pts: sq(200, 0, 300, 300), scene: { ...partScene, walls: [{ pieces: [sq(0, 0, 400, 400)], guid: 'p2' }] } }]], PR.mergeRegionScenes);
add('mergeRegionScenes', [base, [{ pts: sq(5000, 5000, 100, 100), scene: partScene }]], PR.mergeRegionScenes);
add('mergeRegionScenes', [{}, [{ pts: sq(0, 0, 100, 100), scene: {} }]], PR.mergeRegionScenes);

fs.mkdirSync(path.dirname(path.resolve(process.argv[2])), { recursive: true });
fs.writeFileSync(process.argv[2], JSON.stringify({ source: 'bimcraft-0.17.0 app/{view-display,hand-lines,sheet-own-notes,stair-plan-graphics,plan-regions}.js', cases }));
console.log(cases.length, 'cases', cases.filter((c) => c.out && c.out.$throws).length, 'throw');

// The Node oracle for plan-annos.js (BimCraft 0.17.0): runs the JavaScript on chosen (and hostile) inputs and writes
// tests/data/fp19f2_c_oracle.json.
//   node tests/fp19f2_c_oracle.mjs tests/data/fp19f2_c_oracle.json <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const PA = await imp('plan-annos.js'), WF = await imp('wall-faces.js'), MW = await imp('model-walls.js'), WD = await imp('wall-dimensions.js'), TS = await imp('tag-style.js');
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
let CTX = null, WALLS = null, SMALLPRIMS = null;
const dc = (a) => (a === undefined ? undefined : JSON.parse(JSON.stringify(a)));
const add = (fn, args, f) => { let out; try { out = clean(f(...args.map(dc))); } catch (e) { out = { $throws: true }; } cases.push({ fn, args: clean(args.map((a) => (a !== null && a === CTX ? { $fx: 'ctx' } : a === WALLS && WALLS !== null ? { $fx: 'walls' } : a !== null && a === SMALLPRIMS ? { $fx: 'prims' } : a))), out }); };

// ------------------------------------------------------------ the context
const ASM = { layers: [{ t: 50 }, { t: 100, core: true }, { t: 50 }] };
CTX = {
  storey: 1,
  levels: [{ id: 1, name: 'Level 1', elevation: 0 }, { id: 2, name: 'Level 2', elevation: 2700 }, { id: 3, name: '', elevation: -300 }],
  walls: [
    { guid: 'W1', storey: 1, a: [0, 0], b: [5000, 0], t: 200, extSide: 'left', name: 'Wall 1', typeName: 'Brick', mark: 'W-01', fixedHeight: 2700 },
    { guid: 'W2', storey: 1, a: [5000, 0], b: [5000, 4000], t: 200, extSide: 'right', assembly: ASM, name: 'Wall 2', typeName: 'Block', mark: '' },
    { guid: 'W3', storey: 1, a: [0, 4000], b: [5000, 4000], t: 200, bulge: 0.3, extSide: 'left' },
    { guid: 'W4', storey: 1, a: [0, 0], b: [0, 4000], t: 300, extSide: 'left', assembly: ASM },
    { guid: 'W5', storey: 2, a: [0, 0], b: [3000, 0], t: 200 },
    { guid: 'W6', storey: 1, a: [0, 100], b: [3000, 100], t: 200, referenceIssue: true },
    { guid: 'W7', storey: 1, a: [0, 500], b: [5000, 500], t: 200 },
    { guid: 'W8', storey: 1, a: [10, 10], b: [10, 10.0005], t: 200 },
    { guid: 'W9', storey: 1, a: [0, 0], b: [4000, 4000], t: 0 },
    { guid: 'W10', storey: 1, a: [0, 2000], b: [1000, 2000], t: 200, bulge: 5 },
    { guid: 'W11', storey: 1, a: [0, 3000], b: [1000, 3000], t: 200, bulge: 2, extSide: 'right' },
    { guid: 'W12', storey: 1, a: [0, 6000], b: [1000, 6500], t: 200, bulge: 'x' },
  ],
  openings: [
    { guid: 'O1', wallGuid: 'W1', offset: 1000, width: 900, name: 'Door 1', typeName: 'Single', mark: 'D1', height: 2100 },
    { guid: 'O2', wallGuid: 'W2', offset: 500, width: 1200, name: 'Window', typeName: 'Slider', mark: 'W1', height: 1200 },
    { guid: 'O3', wallGuid: 'W5', offset: 100, width: 800 }, { guid: 'O4', wallGuid: 'NOPE', offset: 0, width: 1 },
  ],
  columns: [
    { guid: 'C1', storey: 1, at: [2000, 2000], width: 400, depth: 300, angle: 30, name: 'Col', type: 'Concrete 400', mark: 'C-1', height: 3000 },
    { guid: 'C2', storey: 1, at: [3000, 2500], width: 500, shape: 'round', typeName: 'Round 500' },
    { guid: 'C3', storey: 2, at: [1000, 1000], width: 300 },
  ],
  grids: [{ tag: 'A', a: [0, -1000], b: [0, 6000] }, { tag: '1', a: [-1000, 0], b: [6000, 0] }, { tag: '2', a: [-1000, 3000], b: [6000, 3000] }, { tag: 'B', a: [4000, -1000], b: [4000, 6000] }, { tag: 'Z', a: [0, 0], b: [100, 0] }, { tag: 'Y', a: [0, 10], b: [5000, 10] }],
  propTable: { W1: { 'Pset.Fire': '2h', 'Pset.Num': 12.5, 'Pset.Empty': '', 'Pset.Spaced': '  a \n b\t' }, O1: { 'Pset_Door.Rating': 'EI30' }, C1: { 'Pset.Load': 90 } },
};
const mkctx = (c) => ({ ...c, propOf: (src, ps, nm) => { const v = c.propTable?.[src?.guid]?.[ps + '.' + nm]; return v === undefined || v === null || v === '' ? undefined : v; } });
const refPt = (c, R, st) => PA.refPoint(R, mkctx(c), st);
const CX = (extra = {}) => ({ ...CTX, ...extra });
const P = (p) => ({ k: 'p', p });
const W = (wall, reference = 'center', station = 0.5, c) => ({ k: 'w', wall, reference, station, ...(c ? { c } : {}) });
const O = (open, edge = 'c', reference = 'center') => ({ k: 'o', open, edge, reference });
const C = (col, at = 'c') => ({ k: 'c', col, at });
const G = (grid, s) => ({ k: 'g', grid, s });
const X = (a, b) => ({ k: 'x', grids: [a, b] });

// ------------------------------------------------------------ the pure helpers
for (const c of [CTX.columns[0], CTX.columns[1], CTX.columns[2], { at: [0, 0], width: 100, depth: 0 }, { at: [1, 2] }, { at: [0, 0], width: 100, angle: 90, depth: 200 }, { at: [5, 5], width: 100, shape: 'round', angle: 45 }]) add('columnPoints', [c], PA.columnPoints);
for (const [a, b, c, d] of [[[0, 0], [1, 0], [0, 1], [0, 2]], [[0, 0], [1, 0], [0, 1], [1, 1]], [[0, 0], [1, 1], [0, 1], [1, 0]], [[0, 0], [1, 0], [0, 5], [1, 5]], [[0, 0], [1e-6, 0], [0, 0], [0, 1e-6]], [[0, 0], [10, 0], [3, -5], [3, 5]]]) add('lineCross', [a, b, c, d], PA.lineCross);
for (const [a, b, e] of [[1, 1.005, undefined], [1, 1.02, undefined], [1, 1.5, 0.5], [NaN, 1, 1], [0, 0, 0]]) add('near', [a, b, e], PA.near);
for (const r of ['exterior', 'interior', 'center', 'coreExterior', 'coreInterior', 'coreCenter', 'layer1', 'layer9', 'layer10', 'layer99', 'layer0', 'layer100', 'layer01', 'left', 'right', '', null, undefined, 5, 'Layer1', 'layer1 ']) add('isWallReference', [r], WF.isWallReference);
for (const [j, t, e, asm] of [['left', 200, 'left'], ['right', 200, 'left'], ['exterior', 200, 'left'], ['exterior', 200, 'right'], ['interior', 200, 'right'], ['center', 200, 'left'], ['other', 200, 'left'], ['layer1', 200, 'left', ASM], ['layer2', 200, 'right', ASM], ['layer3', 200, 'left', ASM], ['layer1', 200, 'left'], ['coreExterior', 200, 'left', ASM], ['coreInterior', 200, 'right', ASM], ['coreCenter', 200, 'left', ASM], ['coreCenter', 200, 'left'], ['coreX', 300, 'left', { layers: [{ t: 10 }, { t: 20, core: true }, { t: 30, core: true }, { t: 40 }] }], ['layer12', 400, 'left', { layers: Array.from({ length: 14 }, () => ({ t: 20 })) }], [null, 100, 'left'], [undefined, 100, 'left']]) add('locationOffset', [j, t, e, asm], MW.locationOffset);
WALLS = CTX.walls;
for (const [rf, lv] of [[{ wall: 'W1', reference: 'center', station: 0.5 }, 1], [{ wall: 'W1', reference: 'exterior', station: 0 }, 1], [{ wall: 'W1', reference: 'interior', station: 1 }, 1], [{ wall: 'W1', reference: 'center', station: 1.0001 }, 1], [{ wall: 'W1', reference: 'center', station: -0.1 }, 1], [{ wall: 'W1', reference: 'center', station: '0.5' }, 1], [{ wall: 'W1', reference: 'center', station: 0.5 }, 2], [{ wall: 'W1', reference: 'center', station: 0.5 }, null], [{ wall: 'W2', reference: 'coreExterior', station: 0.25 }, 1], [{ wall: 'W2', reference: 'layer1', station: 0.25 }, 1], [{ wall: 'W2', reference: 'layer3', station: 0.25 }, 1], [{ wall: 'W3', reference: 'center', station: 0.5 }, 1], [{ wall: 'W3', reference: 'exterior', station: 0.9 }, 1], [{ wall: 'W3', reference: 'interior', station: 0.1 }, 1], [{ wall: 'W4', reference: 'coreCenter', station: 0.5 }, 1], [{ wall: 'W6', reference: 'center', station: 0.5 }, 1], [{ wall: 'W8', reference: 'center', station: 0.5 }, 1], [{ wall: 'W9', reference: 'center', station: 0.5 }, 1], [{ wall: 'W10', reference: 'center', station: 0.5 }, 1], [{ wall: 'W11', reference: 'center', station: 0.5 }, 1], [{ wall: 'W11', reference: 'exterior', station: 0.5 }, 1], [{ wall: 'W12', reference: 'center', station: 0.5 }, 1], [{ wall: 'NOPE', reference: 'center', station: 0.5 }, 1], [{ wall: 'W1', reference: 'bogus', station: 0.5 }, 1], [null, 1], [{ wall: 'W1', reference: 'center' }, 1]]) add('referencePoint', [rf, WALLS, lv], WD.referencePoint);
add('referencePoint', [{ wall: 'W1', reference: 'center', station: 0.5 }, [...WALLS, { ...WALLS[0] }], 1], WD.referencePoint);
add('referencePoint', [{ wall: 'W1', reference: 'center', station: 0.5 }, WALLS], WD.referencePoint);

// ------------------------------------------------------------ points
const REFS = [P([10, 20]), P([1, NaN]), P('x'), W('W1'), W('W1', 'exterior', 0), W('W2', 'coreCenter', 0.3), W('W3', 'center', 0.5), W('W5'), W('NOPE', 'center', 0.5, [7, 8]), W('NOPE', 'center', 0.5), W('W1', 'bogus', 0.5, [1, 2]), W('W6', 'center', 0.5, [4, 5]),
  O('O1'), O('O1', 's'), O('O1', 'e', 'exterior'), O('O2', 'c', 'layer1'), O('O2', 'e', 'interior'), O('O3'), O('O4'), O('NOPE', 'c', 'center'), O('O1', 'c', 'bogus'),
  C('C1'), C('C1', '0'), C('C1', '1'), C('C1', '3'), C('C1', '4'), C('C1', '5'), C('C1', 'x'), C('C2', '2'), C('C3'), C('NOPE', 'c'),
  G('A', 0.5), G('A', 0), G('1', 1), G('Q', 0.5), G('A', 'x'), G('A'), X('A', '1'), X('A', 'B'), X('1', '2'), X('1', 'Z'), X('Z', 'A'), X('A', 'Q'), { k: 'x', grids: ['A'] }, { k: 'x' },
  { k: 'm', el: 'e1' }, { k: 'q' }, {}, null, 5, 'str', [], { k: 'g', grid: 'A', s: 0.5, c: [3, 3] }, { k: 'g', grid: 'Q', s: 0.5, c: [3, 3] }];
for (const R of REFS) { add('refPoint', [CTX, R, 1], refPt); }
add('refPoint', [CTX, W('W5'), 2], refPt); add('refPoint', [CTX, C('C3'), 2], refPt); add('refPoint', [CTX, O('O3'), 2], refPt);
add('refPoint', [{ ...CTX, grids: undefined, columns: undefined, openings: undefined }, G('A', 0.5), 1], refPt);

// ------------------------------------------------------------ notes
const probe = (e, keys) => { if (!e) return null; const o = { ...e }; delete o.props; o.probe = Object.fromEntries(keys.map((k) => [k, e.props[k] === undefined ? null : e.props[k]])); return o; };
const PROBES = ['Pset.Fire', 'Pset.Num', 'Pset.Empty', 'Pset.Spaced', 'Pset_Door.Rating', 'Pset.Load', 'Pset.Missing', '.x', 'nodot'];
for (const [R, st] of [[O('O1'), 1], [O('O2'), 1], [O('O3'), 2], [W('W1'), 1], [W('W2'), 1], [W('W5'), 2], [C('C1'), 1], [C('C2'), 1], [C('C3'), 2], [W('NOPE'), 1], [P([1, 2]), 1], [G('A', 0), 1], [null, 1], [5, 1], [C('C1'), 99], [C('C2'), undefined]]) add('refElement', [CTX, R, st, PROBES], (c, r, s, keys) => probe(PA.refElement(r, mkctx(c), s), keys));
const NOTES = ['plain', '{name}', '{type} / {mark}', '{level}', '{width} x {height}', '{thickness}', '{p:Pset.Fire}', '{p:Pset.Num}|{p:Pset.Empty}|{p:Pset.Spaced}|{p:Pset.Missing}', '{unknown}', '{a}', '{abcdefghijklm}', '{abcdefghijkl}', '{Name}', '{p:}', '{p:x}', '{p:' + 'q'.repeat(150) + '}', '{p:' + 'q'.repeat(151) + '}', '{{name}}', '{name', 'name}', 'a\n{mark}\r\n{type}', '{p:Pset_Door.Rating}', '{p:Pset.Load}', '{}', '{p:a b}', '{name}{name}', '{p:\u{1F600}.x}'];
for (const text of NOTES) for (const [R, st, u] of [[O('O1'), 1, 'mm'], [W('W1'), 1, 'ftin'], [C('C1'), 1, 'm'], [null, 1, 'mm'], [W('NOPE'), 1, 'mm']]) add('noteText', [CTX, { text, ref: R }, st, u], (c, rec, s, un) => PA.noteText(rec, mkctx(c), s, un));
add('noteText', [CTX, { text: '{width}', ref: O('O1') }, 1, undefined], (c, rec, s, un) => PA.noteText(rec, mkctx(c), s, un));
add('noteText', [CTX, { text: '{width}' }, 1, 'mm'], (c, rec, s, u) => PA.noteText(rec, mkctx(c), s, u));
add('noteText', [CTX, { ref: O('O1') }, 1, 'mm'], (c, rec, s, u) => PA.noteText(rec, mkctx(c), s, u));
for (const [t, el, u] of [['{width}', { width: 0 }, 'mm'], ['{width}', { width: -5 }, 'mm'], ['{width}', { width: '' }, 'mm'], ['{width}', { width: '900' }, 'ftin'], ['{width}', { width: 'abc' }, 'mm'], ['{height}', { height: 2100.55 }, 'in'], ['{thickness}', { thickness: 1234.5 }, 'ftdec'], ['{name}', { name: 12 }, 'mm'], ['{name}', { name: 0 }, 'mm'], ['{name}', { name: null }, 'mm'], ['{name}', { name: ' x\u00A0\u2003y ' }, 'mm']]) add('fillFields', [t, el, u], (a, b, c) => TS.fillFields(a, b, c));
add('fillFields', ['{name}', null, 'mm'], (a, b, c) => TS.fillFields(a, b, c));

// ------------------------------------------------------------ validSpec and the numbers
const V = 'plan:L1';
const dim = (o = {}) => ({ version: 1, kind: 'dim', view: V, refs: [P([0, 0]), P([1000, 0])], axis: 'x', offset: 500, ...o });
const SPECS = [dim(), dim({ axis: 'y' }), dim({ axis: 'aligned' }), dim({ axis: 'z' }), dim({ offset: '5' }), dim({ offset: NaN }), dim({ refs: [P([0, 0])] }), dim({ refs: [P([0, 0]), P([1, 1]), P([2, 2])] }), dim({ refs: 'x' }), dim({ refs: [P([0, 0]), { k: 'q' }] }), dim({ refs: [P([0, 0]), null] }),
  dim({ version: 2 }), dim({ version: '1' }), dim({ view: 'rcp:x' }), dim({ view: 'callout:3' }), dim({ view: 'drafting:d' }), dim({ view: 'plan:' }), dim({ view: 'plan:\n' }), dim({ view: 'other:1' }), dim({ view: '' }), dim({ view: null }), dim({ view: 5 }), dim({ kind: 'zzz' }), dim({ kind: 'broken' }), null, 5, [], 'x',
  dim({ along: [P([0, 0]), P([1, 1])] }), dim({ along: [P([0, 0])] }), dim({ along: 'x' }), dim({ along: null }), { ...dim({ kind: 'text', p: [0, 0], text: 'a' }), along: [P([0, 0]), P([1, 1])] },
  { ...dim(), kind: 'chain', refs: [P([0, 0]), P([1, 0]), P([2, 0])] }, { ...dim(), kind: 'chain', refs: Array.from({ length: 64 }, (_, i) => P([i, 0])) }, { ...dim(), kind: 'chain', refs: Array.from({ length: 65 }, (_, i) => P([i, 0])) },
  { version: 1, kind: 'angle', view: V, mode: 'walls', walls: ['W1', 'W2'], signs: [1, -1], r: 500 }, { version: 1, kind: 'angle', view: V, mode: 'walls', walls: ['W1'], signs: [1, -1], r: 500 }, { version: 1, kind: 'angle', view: V, mode: 'walls', walls: ['W1', 'W2'], signs: [1], r: 500 }, { version: 1, kind: 'angle', view: V, mode: 'walls', walls: 'ab', signs: [1, 2], r: 500 },
  { version: 1, kind: 'angle', view: V, mode: 'pts', refs: [P([0, 0]), P([1, 0]), P([0, 1])], r: 300 }, { version: 1, kind: 'angle', view: V, mode: 'pts', refs: [P([0, 0]), P([1, 0])], r: 300 }, { version: 1, kind: 'angle', view: V, mode: 'pts', refs: [P([0, 0]), P([1, 0]), P([0, 1])], r: 0 }, { version: 1, kind: 'angle', view: V, mode: 'pts', refs: [P([0, 0]), P([1, 0]), P([0, 1])], r: '5' }, { version: 1, kind: 'angle', view: V, mode: 'zzz', r: 5 },
  { version: 1, kind: 'spot', view: V, ref: P([0, 0]), z: 100 }, { version: 1, kind: 'spot', view: V, ref: P([0, 0]) }, { version: 1, kind: 'spot', view: V, ref: P([0, 0]), z: null }, { version: 1, kind: 'spot', view: V, ref: P([0, 0]), z: '5' }, { version: 1, kind: 'spot', view: V, ref: null, z: 1 }, { version: 1, kind: 'spot', view: V, ref: { k: 'm' }, z: 1 }, { version: 1, kind: 'spot', view: V, ref: { k: 'g' }, z: NaN },
  { version: 1, kind: 'text', view: V, p: [0, 0], text: 'hi' }, { version: 1, kind: 'text', view: V, p: [0, 0], text: '' }, { version: 1, kind: 'text', view: V, p: [0, 0], text: 5 }, { version: 1, kind: 'text', view: V, p: [0], text: 'x' }, { version: 1, kind: 'text', view: V, p: [0, 0], text: 'x', ref: P([1, 1]) }, { version: 1, kind: 'text', view: V, p: [0, 0], text: 'x', ref: { k: 'z' } }, { version: 1, kind: 'text', view: V, p: [0, 0], text: 'x', ref: 0 },
  { version: 1, kind: 'symbol', view: V, p: [1, 2], rot: 90, family: 'fam.1' }, { version: 1, kind: 'symbol', view: V, p: [1, 2], rot: '90', family: 'fam.1' }, { version: 1, kind: 'symbol', view: V, p: [1, 2], rot: 0, family: 'bad family' }, { version: 1, kind: 'symbol', view: V, p: [1, 2], rot: 0, family: 'f'.repeat(64) }, { version: 1, kind: 'symbol', view: V, p: [1, 2], rot: 0, family: 'f'.repeat(65) }, { version: 1, kind: 'symbol', view: V, p: [1, 2], rot: 0 }, { version: 1, kind: 'symbol', view: V, p: [1, 2], rot: 0, family: 'a\n' },
  { version: 1, kind: 'mark', view: V, of: 'door', ref: O('O1'), offset: [0, 0] }, { version: 1, kind: 'mark', view: V, of: 'wall', ref: W('W1'), offset: [1, 2] }, { version: 1, kind: 'mark', view: V, of: 'wall', ref: O('O1'), offset: [1, 2] }, { version: 1, kind: 'mark', view: V, of: 'pipe', ref: { k: 'm', el: 'e' }, offset: [1, 2] }, { version: 1, kind: 'mark', view: V, of: 'pipe', ref: { k: 'm' }, offset: [1, 2] }, { version: 1, kind: 'mark', view: V, of: 'sofa', ref: O('O1'), offset: [1, 2] }, { version: 1, kind: 'mark', view: V, of: 'door', ref: O('O1'), offset: [1] }, { version: 1, kind: 'mark', view: V, of: 'door', ref: O('O1'), offset: [1, '2'] }, { version: 1, kind: 'mark', view: V, of: 'door', ref: O('O1') },
  { version: 1, kind: 'mark', view: V, of: 'step', ref: { k: 's', el: 'st', step: 3 }, at: [1, 2], offset: [0, 0] }, { version: 1, kind: 'mark', view: V, of: 'step', ref: { k: 's', el: 'st', step: 0 }, at: [1, 2], offset: [0, 0] }, { version: 1, kind: 'mark', view: V, of: 'step', ref: { k: 's', el: 'st', step: 1.5 }, at: [1, 2], offset: [0, 0] }, { version: 1, kind: 'mark', view: V, of: 'step', ref: { k: 's', el: 'st', step: 2 }, offset: [0, 0] }, { version: 1, kind: 'mark', view: V, of: 'step', ref: { k: 'o', el: 'st', step: 2 }, at: [1, 2], offset: [0, 0] }];
for (const s of SPECS) add('validSpec', [s], PA.validSpec);
for (const d of [0, 90, 33.74, 45.04, 45.05, 179.99, 12.25, 0.04, -5, 1e-9, 359.96, 100, 22.5, 90.0000001]) add('fmtDeg', [d], PA.fmtDeg);
for (const u of ['mm', 'cm', 'm', 'ftin', 'in', 'ftdec', 'zz']) for (const v of [0, 0.4, -0.4, 0.5, -0.5, 2700, -150, 3047.6, 123456.789, 999.9995, -1234]) add('fmtSpot', [v, u], PA.fmtSpot);
for (const [s, st] of [[{ z: 100 }, 1], [{ z: 100, rel: true }, 1], [{ z: -50 }, 2], [{}, 2], [{ z: '40' }, 2], [{ z: NaN }, 1], [{ z: 5 }, 3], [{ z: 5 }, 99], [{ z: 5, rel: 1 }, 2], [{ z: null }, 2]]) add('spotValue', [CTX, s, st], (c, a, b) => PA.spotValue(a, c, b));

// ------------------------------------------------------------ geometry
for (const [a, b, ax] of [[[0, 0], [1000, 500], 'x'], [[0, 0], [1000, 500], 'y'], [[0, 0], [1000, 500], 'aligned'], [[0, 0], [1000, 500], 'zzz'], [[5, 5], [5, 5], 'x'], [[0, 0], [-300, -400], 'aligned']]) add('dimLine', [a, b, ax], PA.dimLine);
const PTS = [[0, 0], [1000, 0], [3000, 200], [1000.2, 50], [2000, -100], [5000, 0]];
for (const [pts, ax, off, ov, gap, base] of [[PTS, 'x', 500, false, 350], [PTS, 'x', 500, true, 350], [PTS, 'x', -500, true, 350], [PTS, 'y', 300, true, 350], [PTS, 'aligned', 300, true, 350], [PTS.slice(0, 2), 'aligned', 300, true, 350], [PTS.slice(0, 2), 'x', 0, true, 0], [[[0, 0], [0.3, 0], [0.6, 0]], 'x', 1, true, 1], [PTS, 'aligned', 100, true, 350, [[0, 0], [0, 1000]]], [PTS, 'x', 100, true, 350, [[10, 0], [20, 0]]], [PTS, 'aligned', 100, false, 350, [[500, 500], [500, 500.5]]], [[[0, 0]], 'x', 0, true, 1], [[[0, 0], [0, 0]], 'aligned', 0, true, 1], [[[0, 0], [5, 5]], 'aligned', 0, true, 1]]) add('chainDims', [pts, ax, off, ov, gap, base], PA.chainDims);

// the dimension frame and the point edits: `at` resolves a ref against CTX
const AT = (c, st) => { const x = mkctx(c); return (r) => PA.refPoint(r, x, st)?.p || null; };
const FRAME_SPECS = [dim({ kind: 'dim', axis: 'aligned', refs: [P([0, 0]), P([4000, 0])], offset: 300 }), { ...dim({ axis: 'x' }), refs: [P([1000, 0]), P([0, 100])] }, { ...dim({ axis: 'y' }), refs: [P([0, 1000]), P([100, 0])] },
  { ...dim(), kind: 'chain', axis: 'x', refs: [P([0, 0]), P([1000, 0]), P([3000, 0])], offset: 400, overall: true }, { ...dim(), kind: 'chain', axis: 'aligned', refs: [P([0, 0]), P([1000, 1000]), P([3000, 3000])], offset: -200 },
  { ...dim(), kind: 'chain', axis: 'aligned', refs: [P([0, 0]), P([1000, 0]), P([3000, 0])], offset: 100, along: [P([0, 0]), P([3000, 0])] }, { ...dim(), axis: 'aligned', refs: [P([0, 0]), P([1000, 0])], offset: 100, along: [P([0, 0]), P([0, 1000])] },
  { ...dim(), axis: 'aligned', refs: [P([0, 0]), P([1000, 0])], offset: 100, along: [P([5, 5]), P([5, 5])] }, { ...dim(), axis: 'aligned', refs: [W('W1'), W('W2', 'center', 0.5)], offset: 100 }, { ...dim(), axis: 'x', refs: [C('C1'), C('C2')], offset: 50, id: 5, guid: 'g', storey: 1, geometry: 'sig', issue: 'x', privateTo: 'me' },
  { ...dim(), axis: 'x', refs: [P([0, 0]), W('NOPE')], offset: 5 }, { ...dim(), axis: 'x', refs: [P([0, 0]), W('NOPE', 'center', 0.5, [9, 9])], offset: 5 }];
for (const s of FRAME_SPECS) add('dimFrame', [CTX, s, 1], (c, sp, st) => { const f = PA.dimFrame(sp, AT(c, st)); return f; });
const NEWREFS = [P([500, 0]), P([2000, 0]), P([1000.5, 0]), P([0, 500]), P([6000, 0]), P([-500, 0]), W('W7', 'center', 0.2), O('O1'), G('A', 0.5), P([2000, 1500]), W('NOPE'), P([NaN, 0])];
for (const s of FRAME_SPECS) for (const R of NEWREFS) add('addRef', [CTX, s, R, 1], (c, sp, r, st) => PA.addRef(sp, r, AT(c, st)));
add('addRef', [CTX, { ...FRAME_SPECS[3], refs: Array.from({ length: 64 }, (_, i) => P([i * 100, 0])) }, P([1e5, 0]), 1], (c, sp, r, st) => PA.addRef(sp, r, AT(c, st)));
for (const s of FRAME_SPECS) for (const i of [0, 1, 2, 3, 99]) add('removeRef', [CTX, s, i, 1], (c, sp, ix, st) => PA.removeRef(sp, ix, AT(c, st)));
for (const s of FRAME_SPECS) for (const i of [0, 2, 7]) for (const R of [P([700, 0]), P([3000, 5]), O('O2'), W('NOPE')]) add('moveRef', [CTX, s, i, R, 1], (c, sp, ix, r, st) => PA.moveRef(sp, ix, r, AT(c, st)));

// angles
const ANG = [{ mode: 'walls', walls: ['W1', 'W2'], signs: [1, 1], r: 600 }, { mode: 'walls', walls: ['W1', 'W2'], signs: [-1, 1], r: 600 }, { mode: 'walls', walls: ['W1', 'W4'], signs: [1, 1], r: 400 }, { mode: 'walls', walls: ['W1', 'W7'], signs: [1, 1], r: 400 }, { mode: 'walls', walls: ['W1', 'W3'], signs: [1, 1], r: 400 }, { mode: 'walls', walls: ['W1', 'W5'], signs: [1, 1], r: 400 }, { mode: 'walls', walls: ['W1', 'NOPE'], signs: [1, 1], r: 400 }, { mode: 'walls', walls: ['W2', 'W4'], signs: [-1, -1], r: 300 },
  { mode: 'pts', refs: [P([0, 0]), P([1000, 0]), P([0, 1000])], r: 500 }, { mode: 'pts', refs: [P([0, 0]), P([1000, 0]), P([1000, 1000])], r: 500 }, { mode: 'pts', refs: [P([0, 0]), P([1000, 0]), P([-1000, 1])], r: 500 }, { mode: 'pts', refs: [P([0, 0]), P([1000, 0]), P([-1000, 0])], r: 500 }, { mode: 'pts', refs: [P([0, 0]), P([1000, 0]), P([2000, 0.5])], r: 500 }, { mode: 'pts', refs: [P([0, 0]), P([1000, 0]), P([1000, 0])], r: 500 }, { mode: 'pts', refs: [P([0, 0]), P([0, 0]), P([1000, 0])], r: 500 }, { mode: 'pts', refs: [P([0, 0]), P([1000, 0]), W('NOPE')], r: 500 }, { mode: 'pts', refs: [P([0, 0]), P([-1000, 10]), P([0, -1000])], r: 500 }, { mode: 'pts', refs: [P([0, 0]), P([0, -1000]), P([-10, 1000])], r: 500 }, { mode: 'pts', refs: [C('C1'), G('A', 0.5), X('1', 'B')], r: 250 }];
for (const s of ANG) { const spec = { version: 1, kind: 'angle', view: V, ...s }; add('angleBasis', [CTX, spec, 1], (c, sp, st) => PA.angleBasis(sp, mkctx(c), st)); add('angleSweep', [CTX, spec, 1], (c, sp, st) => PA.angleSweep(sp, mkctx(c), st)); }

// annoGeometry
const OPTS = [{ view: V, ratio: 50, units: 'mm' }, { view: V, ratio: 100, units: 'ftin', turn: 90 }, { view: V, ratio: 20, units: 'm', turn: 30, key: 'K1' }, { view: V, ratio: 0, units: 'in', turn: -45 }, { view: V, ratio: 200, units: 'cm', fmt: 'r1', gap: 3 }, { view: V, ratio: 50, units: 'ftdec', turn: 180 }, { view: V, ratio: -3, units: 'mm', turn: 270 }];
const GSPECS = [...FRAME_SPECS, dim({ units: 'm' }), dim({ units: 'mm' }), dim({ units: 'ftin' }), dim({ units: 'bogus' }), dim({ refs: [P([0, 0]), P([0.2, 0])] }), dim({ refs: [P([0, 0]), W('NOPE')] }), { ...dim(), kind: 'chain', refs: [P([0, 0]), P([0.1, 0])], axis: 'x' }, { ...dim(), kind: 'chain', refs: [P([0, 0]), P([1000, 0]), P([1000, 0])], axis: 'aligned', overall: true },
  ...ANG.map((s) => ({ version: 1, kind: 'angle', view: V, ...s })),
  ...[[P([1000, 1000]), 2700, false, 1, '', ''], [W('W1', 'center', 0.5), 150, true, -1, 'FFL', 'sill'], [C('C1', '2'), -300, false, 1, '', 'x'], [P([0, 0]), 0.2, false, -1, 'EL', ''], [W('NOPE'), 1, true, 1, '', ''], [G('A', 0.5), 1234.5, false, 1, '', '']].map(([ref, z, rel, side, prefix, suffix]) => ({ version: 1, kind: 'spot', view: V, ref, z, rel, side, prefix, suffix })),
  { version: 1, kind: 'spot', view: V, ref: P([1, 1]), z: 100, units: 'ftin' }, { version: 1, kind: 'spot', view: V, ref: P([1, 1]), z: 100, units: 'm' }, { version: 1, kind: 'spot', view: V, ref: P([1, 1]), z: 100, units: 'in' }, { version: 1, kind: 'spot', view: V, ref: P([1, 1]), z: 100, units: 'ftdec', prefix: 'P' }, { version: 1, kind: 'spot', view: V, ref: P([1, 1]), z: 100, units: 'cm' },
  ...[['Note', null, 0, 1, undefined], ['Two\nlines', P([2000, 2000]), 0, 1, 'box'], ['Three\r\nlines\r\nhere {name}', O('O1'), 30, 2.5, 'circle'], ['{mark} {width}', W('W1'), 90, 0.5, 'hex'], ['pill', C('C1'), -45, 1, 'pill'], ['x', P([5, 5]), 0, 1, 'nope'], ['{p:Pset.Fire}', W('W1'), 180, 1.0000001, 'box'], ['far leader', P([-9000, 4000]), 10, 1, undefined], ['lead at self', P([0, 0]), 0, 1, undefined], ['gone', W('NOPE'), 0, 1, 'box'], ['', null, 0, 1, undefined], ['empty\n\nmid', P([100, 100]), 270, 20, 'circle']].map(([text, ref, rot, size, frame]) => ({ version: 1, kind: 'text', view: V, p: [100, 200], text, ...(ref ? { ref } : {}), rot, size, ...(frame ? { frame } : {}) })),
  { version: 1, kind: 'symbol', view: V, p: [0, 0], rot: 0, family: 'f1' }, { version: 1, kind: 'zzz' }, {}, null];
for (const [oi, o] of OPTS.entries()) for (const [si, s] of GSPECS.entries()) if (oi === 0 || si % 5 === oi % 5) add('annoGeometry', [CTX, { ...s, storey: 1 }, o], (c, rec, op) => { const oo = { ...op }; if (oo.fmt === 'r1') oo.fmt = (mm) => String(Math.round(mm * 10) / 10); return PA.annoGeometry(rec, mkctx(c), oo); });
for (const s of GSPECS.slice(0, 40)) add('annoGeometry', [CTX, { ...s, storey: 2 }, OPTS[0]], (c, rec, op) => PA.annoGeometry(rec, mkctx(c), op));
// annoCurves of drawings
const DRAWN = []; for (const s of GSPECS) { try { const g = PA.annoGeometry({ ...s, storey: 1 }, mkctx(CTX), { ratio: 50, units: 'mm', turn: 0 }); if (g) DRAWN.push(g); } catch (e) { /* none */ } }
for (const [gi, g] of DRAWN.entries()) if (gi % 2 === 0) add('annoCurves', [g], PA.annoCurves);
add('annoCurves', [{ dims: [{ a: [0, 0], b: [0.1, 0], off: 5 }, { a: [0, 0], b: [100, 0], off: 5, witnesses: [[0, 0], [100, 0]] }, { a: [0, 0], b: [100, 0], witnesses: [[0, 0], [100, NaN]] }], prims: [{ t: 'poly', pts: [[0, 0], [1, NaN]] }, { t: 'poly', pts: [[0, 0]] }, { t: 'paper', at: [0, 0], geom: [] }, { t: 'arc', c: [0, 0], r: 10, a0: 0, a1: 0.01 }, { t: 'sym', at: [1, 1], off: [[0, 0], [1, 1], [2, 0]], rot: 0.5 }, { t: 'sym', at: [1, 1], off: [[0, 0], [1, 1], [2, 0]], closed: true }, { t: 'sym', at: [1, 1], off: [[0, 0], [1, 1], [2, 0]], fill: true, closed: true }, { t: 'sym', at: [1, 1], off: [], closed: true }, { t: 'text', at: [0, 0], s: 'x', kind: 'dimension' }] }], PA.annoCurves);
add('annoCurves', [{}], PA.annoCurves); add('annoCurves', [{ dims: null, prims: null }], PA.annoCurves);
// annoItems: one drawing code (P: plan mm -> sheet mm)
const PRIMS = SMALLPRIMS = DRAWN.flatMap((g) => g.prims).filter((p) => p.t !== 'paper').filter((p, i) => i % 6 === 0);
for (const [s, dx, dy, fl] of [[1, 0, 0, 1], [0.02, 10, 200, -1], [0.5, -3, 4, 1]]) add('annoItems', [PRIMS, s, dx, dy, fl], (prims, sc, ox, oy, f) => PA.annoItems(prims, (p) => [p[0] * sc + ox, f * p[1] * sc + oy], sc));
add('annoItems', [[{ t: 'text', at: [1, 2], s: 'a', kind: 'text', k: 2, bold: 1, dx: 3, dy: 1, rot: 0.3, align: 'left' }, { t: 'text', at: [1, 2], s: 'b', kind: 'weird', mid: true }, { t: 'text', at: [1, 2], s: 'c', kind: 'tag', mid: true, dy: -2 }, { t: 'poly', pts: [[0, 0], [1, 1]], dash: [2, 1], w: 0.5 }, { t: 'zzz' }, { t: 'arc', c: [0, 0], r: 3, a0: 1, a1: -2, w: 0.2 }], 1, 0, 0, 1], (prims, sc, ox, oy, f) => PA.annoItems(prims, (p) => [p[0] * sc + ox, f * p[1] * sc + oy], sc));
add('annoItems', [null, 1, 0, 0, 1], (prims, sc, ox, oy, f) => PA.annoItems(prims, (p) => [p[0] * sc + ox, f * p[1] * sc + oy], sc));

// ------------------------------------------------------------ cleanSpec
const base = { view: V };
const CS = [dim(), dim({ refs: [P([0.00049, 1.0006]), W('W1', 'exterior', 0.123456789)], axis: undefined, offset: '12.5' }), dim({ units: 'm' }), dim({ units: 'xx' }), dim({ along: [P([0, 0]), P([1, 1])], axis: 'aligned' }), dim({ along: [P([0, 0]), P([1, 1])], axis: 'x' }),
  { ...dim(), kind: 'chain', refs: [P([0, 0]), O('O1', 's', 'exterior'), C('C1', '2'), G('A', 0.33333333), X('A', '1')], overall: 1, units: 'ftin' }, { ...dim(), kind: 'chain', refs: [{ k: 'm', el: 12 }, { k: 's', el: 'st', step: 4 }], overall: 0 },
  { ...base, kind: 'angle', mode: 'walls', walls: ['W1', 'W2'], signs: [-5, 0], r: '300' }, { ...base, kind: 'angle', mode: 'pts', refs: [P([0, 0]), P([1, 0]), P([0, 1])], r: 200 }, { ...base, kind: 'angle', mode: 'pts', refs: [P([0, 0]), P([1, 0]), P([0, 1])], r: -1 }, { ...base, kind: 'angle', mode: 'walls', walls: ['W1', 'W2'], r: 200 },
  { ...base, kind: 'spot', ref: P([1, 2]), z: '100', rel: 1, prefix: 'EL', suffix: 5, side: -1, units: 'm' }, { ...base, kind: 'spot', ref: P([1, 2]), side: '-1' }, { ...base, kind: 'spot', ref: P([1, 2]), z: 'abc', prefix: null },
  { ...base, kind: 'text', p: [1.234, 5.678], text: 'Hello', rot: '45', ref: W('W1'), frame: 'hex', size: 2 }, { ...base, kind: 'text', p: [0, 0], text: 'Hi', size: 1.0000001 }, { ...base, kind: 'text', p: [0, 0], text: 'Hi', size: 100 }, { ...base, kind: 'text', p: [0, 0], text: 'Hi', size: 0.01 }, { ...base, kind: 'text', p: [0, 0], text: 'Hi', size: 0.33333333 }, { ...base, kind: 'text', p: [0, 0], text: 'Hi', frame: 'none', ref: null }, { ...base, kind: 'text', p: [0, 0], text: '' }, { ...base, kind: 'text', p: [0, 0], text: 12 },
  { ...base, kind: 'symbol', p: [1.005, 2.004], rot: -90, family: 'f1', text: ' a\u0001b\u007fc ' + 'x'.repeat(60) }, { ...base, kind: 'symbol', p: [1, 2], rot: 725, family: 'f1', text: '   ' }, { ...base, kind: 'symbol', p: [1, 2], rot: 'q', family: 'f1' }, { ...base, kind: 'symbol', p: [1, 2], rot: 0, family: 'bad fam' }, { ...base, kind: 'symbol', p: [1, 2], rot: 0, family: 'f1', text: '\u{1F600}'.repeat(30) },
  { ...base, kind: 'mark', of: 'door', ref: O('O1'), src: 'type', shape: 'hex', offset: [1.234, 5.678], leader: 1, text: 'x'.repeat(100) }, { ...base, kind: 'mark', of: 'wall', ref: W('W1'), src: 'layers', shape: 'zzz' }, { ...base, kind: 'mark', of: 'pipe', ref: { k: 'm', el: 'e1' }, src: 'bogus', shape: 'none', offset: ['3', 4] }, { ...base, kind: 'mark', of: 'step', ref: { k: 's', el: 'st', step: 2 }, at: ['1.234', 5], going: 1, rise: 0, offset: [0, 0] }, { ...base, kind: 'mark', of: 'step', ref: { k: 's', el: 'st', step: 2 }, offset: [0, 0] }, { ...base, kind: 'mark', of: 'door', ref: O('O1'), offset: 'x' },
  { ...base, kind: 'zzz' }, { ...base, kind: 'dim', refs: 'x' }, { ...base, kind: 'dim', refs: [P([0, 0])], axis: 'x' }, { kind: 'dim', refs: [P([0, 0]), P([1, 1])] }, { ...dim(), view: 'nope:1' }, { ...dim(), refs: [{ k: 'p' }, P([1, 1])] }, { ...dim(), refs: [{ k: 'x' }, P([1, 1])] }, { ...dim(), refs: [P([1, 1]), { ...W('W1'), c: [1.234, 'x'] }] }, { ...dim(), refs: [P([1, 1]), { ...W('W1'), c: [1.234, 5.678] }] }, { ...dim(), refs: [P([1, 1]), { k: 'g', grid: 'A', s: 0.5, c: [1, 2, 3] }] }, null, 5, 'x'];
for (const s of CS) add('cleanSpec', [s], PA.cleanSpec);

// ------------------------------------------------------------ framePoints
for (const [sh, cx, cy, hw, hh] of [['box', 0, 0, 10, 5], ['circle', 1, 2, 3, 4], ['hex', 0, 0, 10, 8], ['hex', 5, 5, 10, 2], ['pill', 0, 0, 10, 4], ['none', 0, 0, 1, 1], ['box', 0, 0, 0, 1], ['box', 0, 0, 1, -1], ['box', 0, 0, NaN, 1], [undefined, 0, 0, 1, 1]]) add('framePoints', [sh, cx, cy, hw, hh], TS.framePoints);

const doc = { generator: 'fp19f2_c_oracle.mjs', fixtures: { ctx: CTX, walls: WALLS, prims: SMALLPRIMS }, cases };
fs.writeFileSync(process.argv[2], JSON.stringify(doc));
console.log('cases', cases.length, fs.statSync(process.argv[2]).size);

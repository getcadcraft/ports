// The Node oracle for `bodies.js` (0.17.0), the rows listed in tests/bodies_oracle.rs: runs them on inputs I chose (good and hostile) and
// saves what they answered in tests/data/bodies_oracle.json. The functions bodies.js does not export are reached through a copy of the
// module with one extra export line (in a temporary folder that links the other files of the app). The language catalog is the app's own
// lang/en.json without the keys no Rust catalog has yet, so a missing word reads as its key on both sides.
// Run from the crate directory:
//   node tests/bodies_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/bodies_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync, writeFileSync, mkdtempSync, symlinkSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const appDir = path.resolve(process.argv[2] || '.');
const tmp = mkdtempSync(path.join(tmpdir(), 'bodies-'));
for (const f of readdirSync(appDir)) if (f !== 'bodies.js') symlinkSync(path.join(appDir, f), path.join(tmp, f));
writeFileSync(path.join(tmp, 'bodies.js'), readFileSync(path.join(appDir, 'bodies.js'), 'utf8') + '\nexport const __hook = { goodOpacity, moveRefDeps, frameRotation, chordStations, readPick, keeps, readSketchTool, readPanelSteps, badRef };\n');
const url = (f) => pathToFileURL(path.join(tmp, f)).href;
const MISSING = ['model.bodies.dowel_n', 'model.bodies.original_of', 'model.bodies.removed', 'model.bodies.separate_n', 'model.bodies.path.chord_round', 'model.bodies.path.chord_short', 'model.bodies.path.chord_zero', 'model.bodies.match.axis', 'model.bodies.match.diam_even', 'model.bodies.match.fixed_flat', 'model.bodies.match.flat', 'model.bodies.match.kinds', 'model.bodies.match.loop', 'model.bodies.match.no_gap', 'model.bodies.match.own', 'model.bodies.match.parallel', 'model.bodies.match.pick_both', 'model.bodies.match.round', 'model.bodies.match.straight',
  'hardware.body.channel', 'hardware.body.channel_lid', 'hardware.body.standoff_plate', 'hardware.body.strap'];
const I18N = await import(url('i18n.js'));
const strings = JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8'));
for (const k of MISSING) delete strings[k];
I18N.init({ locale: 'en', strings });
const B = await import(url('bodies.js'));
const H = B.__hook;

const cases = [];
const clone = (x) => (x === undefined ? undefined : JSON.parse(JSON.stringify(x)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : v }; } catch (e) { return { err: String(e && e.message) }; } };
// a big input (a part, a rebuild) is kept once in `fixtures` and the case names it ({ $fx: n }), so the file stays small
const fixtures = [], fxAt = new Map();
const slim = (args) => Object.fromEntries(Object.entries(clone(args)).map(([k, v]) => {
  if (v && typeof v === 'object') { const text = JSON.stringify(v); if (text.length > 100) { if (!fxAt.has(text)) { fxAt.set(text, fixtures.length); fixtures.push(v); } return [k, { $fx: fxAt.get(text) }]; } }
  return [k, v];
}));
// the operations that run over a product of inputs keep every third case (the file stays small; the inputs are still all there)
const BULK = new Set(['isWeldBody', 'isReferenceBody', 'isBodyHidden', 'isShapeLocked', 'bodyEditable', 'newOriginals', 'copyTargetLook', 'setBodyName', 'setBodyDisplay', 'setBodiesHidden', 'setBodyMaterial', 'setBodyReference', 'setShapeLock', 'resetBodyDisplay',
  'joinedWith', 'invertHiddenPlan', 'invertBodiesHidden', 'lockBroken', 'bodyLook', 'hiddenGeometry', 'pathStations', 'samePrint', 'shapePrint', 'stepNext', 'frameMatrix', 'lineMatrix', 'faceMatrix', 'minimalRotation', 'bodyJoins', 'mixedJoins', 'referenceIds', 'lockPrints']);
const seen = new Map();
const C = (op, args, fn) => { if (BULK.has(op)) { const n = seen.get(op) || 0; seen.set(op, n + 1); if (n % 3) return; } cases.push({ op, args: slim(args), out: run(fn) }); };
const regenOf = (r) => { if (!r) return r; const o = clone(r); if (o.results) o.results = new Map(Object.entries(o.results)); return o; };
const set = (s) => (s ? [...s] : s);

// ---- parts for the "uses" tests
const mk = (...features) => ({ features });
const parts = [
  mk(), mk({ id: 'f1', type: 'extrude' }),
  mk({ id: 'f1', type: 'weld', plug: true }), mk({ id: 'f1', type: 'weld', picked: true }), mk({ id: 'f1', type: 'weld', picked: false, plug: 1 }), mk({ id: 'f1', type: 'weld', along: [] }), mk({ id: 'f1', type: 'weld' }),
  mk({ id: 'f1', type: 'weld', process: 'mig' }), mk({ id: 'f1', type: 'weld', process: '' }), mk({ id: 'f1', type: 'weld', stitch: true }), mk({ id: 'f1', type: 'weld', passes: 3 }), mk({ id: 'f1', type: 'weld', passes: 1 }),
  mk({ id: 'f1', type: 'weld', spots: true }), mk({ id: 'f1', type: 'weld', seam: true }), mk({ id: 'f1', type: 'weld', projections: true }), mk({ id: 'f1', type: 'weld', flare: true }), mk({ id: 'f1', type: 'weld', flare: 1 }),
  mk({ id: 'f1', type: 'combine', sides: { axis: 'z' } }), mk({ id: 'f1', type: 'offsetbody', sides: { ref: { kind: 'face' } } }), mk({ id: 'f1', type: 'extrude', sides: { axis: 'x' } }), mk({ id: 'f1', type: 'offsetbody' }),
  { features: [{ id: 'f1', type: 'combine', op: 'cut', gap: 0.5 }] }, { features: [{ id: 'f1', type: 'combine', op: 'join', gap: 0.5 }] }, { features: [{ id: 'f1', type: 'combine', op: 'cut', gap: 0 }] },
  { features: [{ id: 'f1', type: 'combine', op: 'join' }], params: { links: [{ target: 'f1.gap' }] } }, { features: [{ id: 'f1', type: 'combine', op: 'join' }], params: { links: [{ target: 'f2.gap' }] } }, { features: [{ id: 'f1', type: 'combine' }], params: null },
  mk({ id: 'f1', type: 'combine', opts: { tol: 0.1 } }), mk({ id: 'f1', type: 'combine', opts: { merge: 'flat' } }), mk({ id: 'f1', type: 'combine', opts: { merge: true } }), mk({ id: 'f1', type: 'combine', opts: { each: true } }), mk({ id: 'f1', type: 'combine', opts: { tol: 0, merge: '', each: false } }),
  mk({ id: 'f1', type: 'combine', opts: [] }), mk({ id: 'f1', type: 'extrude', opts: { tol: 1 } }),
  mk({ id: 'f1', type: 'combine', keepTarget: true }), mk({ id: 'f1', type: 'combine', targets: ['f2'] }), mk({ id: 'f1', type: 'combine', targets: [] }),
  mk({ id: 'f1', type: 'web', draft: 2 }), mk({ id: 'f1', type: 'web', draft: 0 }),
  mk({ id: 'f1', type: 'extrude', op: 'cut', keepRemoved: true }), mk({ id: 'f1', type: 'revolve', op: 'cut', keepRemoved: true }), mk({ id: 'f1', type: 'combine', op: 'cut', keepRemoved: true }), mk({ id: 'f1', type: 'extrude', op: 'add', keepRemoved: true }), mk({ id: 'f1', type: 'extrude', op: 'cut' }),
  mk({ id: 'f1', type: 'separate' }), mk({ id: 'f1', type: 'boundaryfill' }), mk({ id: 'f1', type: 'slidepocket' }),
  mk({ id: 'f1', type: 'split', pieces: 3 }), mk({ id: 'f1', type: 'split', pieces: 1 }), mk({ id: 'f1', type: 'split', connector: 'peg' }), mk({ id: 'f1', type: 'split', connector: 'none' }), mk({ id: 'f1', type: 'split' }),
  mk({ id: 'f1', type: 'split', offset: 5 }), mk({ id: 'f1', type: 'split', offset: 0 }), { features: [{ id: 'f1', type: 'split', offset: 0 }], params: { links: [{ target: 'f1.offset' }] } },
  mk({ id: 'f1', type: 'split', depth: 3 }), { features: [{ id: 'f1', type: 'split' }], params: { links: [{ target: 'f1.depth' }] } },
  { features: [], exportVisibleOnly: true }, { features: [], exportVisibleOnly: 1 }, mk({ id: 'f1', type: 'removebody' }), mk({ id: 'f1', type: 'envelope' }), mk({ id: 'f1', type: 'cells' }), mk({ id: 'f1', type: 'web' }), mk({ id: 'f1', type: 'panels' }), mk({ id: 'f1', type: 'weld' }),
  mk({ id: 'f1', type: 'pathpattern', spacing: 'length' }), mk({ id: 'f1', type: 'pathpattern', spacing: 'chord' }), mk({ id: 'f1', type: 'pathpattern', spacing: 'equal' }),
  mk({ id: 'f1', type: 'scalebody', match: { a: {}, b: {} } }), mk({ id: 'f1', type: 'scalebody' }), mk({ id: 'f1', type: 'movebody', mode: 'frames' }), mk({ id: 'f1', type: 'movebody', mode: 'space' }), mk({ id: 'f1', type: 'movebody', mode: 'translate', align: 'line' }),
  mk({ id: 'f1', type: 'movebody', mode: 'align', gap: 2 }), mk({ id: 'f1', type: 'movebody', mode: 'align', gap: 0 }), mk({ id: 'f1', type: 'movebody', fromFrame: { kind: 'corner' } }), mk({ id: 'f1', type: 'movebody', lines: [null, null] }), mk({ id: 'f1', type: 'movebody', mode: 'translate' }),
  mk({ id: 'f1', type: 'movebody', offset: [1, 2, 3] }), mk({ id: 'f1', type: 'movebody', offset: null }), mk({ id: 'f1', type: 'movebody', slide: true }), mk({ id: 'f1', type: 'movebody', from: { kind: 'mark' } }), mk({ id: 'f1', type: 'extrude', to: { kind: 'mark' } }), mk({ id: 'f1', type: 'movebody', from: null, to: {} }),
  { features: [], bodyInfo: { f1: { ref: true } } }, { features: [], bodyInfo: { f1: { ref: false, name: 'x' } } }, { features: [], bodyInfo: { f1: { shapeLocked: true }, f2: { shapeLocked: true, name: 'q' } } }, { features: [], bodyInfo: { f1: { shapeLocked: 1 } } },
  { features: [], bodyInfo: { f1: { material: { name: 'steel', density: 7.8 } } } }, { features: [], bodyInfo: { f1: { material: null } } }, { features: [], bodyInfo: {} },
  mk({ id: 'f1', type: 'import', mesh: true, reference: true }), mk({ id: 'f1', type: 'import', mesh: true, reference: true, suppressed: true }), mk({ id: 'f1', type: 'import', mesh: true, solids: [{}, {}, {}], refSolids: [2, 0, 0, 5, -1, 1.5] }), mk({ id: 'f1', type: 'import', mesh: true, solids: [{}, {}], refSolids: [1], op: 'cut' }),
  mk({ id: 'f1', type: 'import', mesh: true, solids: [{}, {}], refSolids: [1], op: 'add' }), mk({ id: 'f1', type: 'import', mesh: true, solids: [{}, {}], refSolids: [1], reference: false }), mk({ id: 'f1', type: 'import', solids: [{}, {}], refSolids: [1] }), mk({ id: 'f1', type: 'import', mesh: true, solids: [{}, {}], refSolids: [1], suppressed: true }),
  { features: [{ id: 'f1', type: 'extrude', op: 'new' }] }, { features: [{ id: 'f1', type: 'extrude', op: 'intersect' }] }, { features: [{ id: 'f1', type: 'extrude', op: 'add' }] }, { features: [{ id: 'f1', type: 'weld', bodies: ['f2'] }] }, { features: [{ id: 'f1', type: 'sketch', bodies: [] }] }, { features: [{ id: 'f1', type: 'combine' }] },
  { features: [{ id: 'f1', type: 'lpattern', bodies: ['f2'] }], bodyInfo: { f1: { name: 'a' } } },
];
const usesFns = ['usesWeldPlugPicked', 'usesWeldAlong', 'usesWeld', 'usesWeldProcess', 'usesWeldStitch', 'usesWeldPasses', 'usesWeldSpots', 'usesWeldSeam', 'usesWeldProjections', 'usesWeldFlare', 'usesOffsetSides', 'usesOffsetBody', 'usesCombineOpts',
  'usesFlatMerge', 'usesCombineTargets', 'usesWebDraft', 'usesKeepRemoved', 'usesSeparate', 'usesBoundaryFill', 'usesSlidePocket', 'usesSplitPieces', 'usesSplitOffset', 'usesSplitDepth', 'usesSplit', 'usesPathLength', 'usesPathChord', 'usesMoveFrames',
  'usesMoveOffset', 'usesSnapMarks', 'usesReferenceBodies', 'usesShapeLock', 'usesBodyMaterial', 'usesBodies', 'lockedIds', 'usesReferenceImport'];
const REF = await import(url('refimport.js'));
for (const part of parts) {
  C('usesAll', { part }, () => ({ ...Object.fromEntries(usesFns.map((fn) => [fn, fn === 'usesReferenceImport' ? REF.usesReferenceImport(part) : B[fn](part)])), importReferenceIds: set(REF.importReferenceIds(part)), carvedIds: set(REF.carvedIds(part)) }));
  C('idsAll', { part }, () => Object.fromEntries(['f1', 'f2', 'f1:2', 'f1@f2#1', ''].map((id) => [id, [B.isWeldBody(part, id), B.isReferenceBody(part, id), B.isBodyHidden(part, id), B.isShapeLocked(part, id), B.bodyEditable(part, id)]])));
}

// ---- feature-level
const feats = [null, undefined, {}, { type: 'combine' }, { type: 'combine', op: 'cut', gap: 2 }, { type: 'combine', op: 'cut', gap: -1, sides: { axis: 'y' } }, { type: 'combine', op: 'cut', gap: 1, sides: { axis: 'y' } }, { type: 'combine', op: 'join', gap: 1, sides: { axis: 'y' } },
  { type: 'offsetbody', sides: { ref: {} } }, { type: 'offsetbody', sides: null }, { type: 'offsetbody', sides: 0 }, { type: 'extrude', sides: { axis: 'x' } },
  { type: 'combine', opts: { tol: 2, merge: true, each: true } }, { type: 'combine', opts: { tol: -2, merge: 'flat' } }, { type: 'combine', opts: { merge: 'all' } }, { type: 'combine', opts: { merge: 'x', each: 1 } }, { type: 'combine', opts: 5 }, { type: 'combine', opts: 'abc' }, { type: 'combine', opts: [] }, { type: 'extrude', opts: { tol: 1 } },
  { type: 'combine', shared: 'surface' }, { type: 'combine', shared: 'identical' }, { type: 'combine', shared: 'full' }, { type: 'split', shared: 'surface' },
  { id: 'f9', type: 'combine', target: 'f1', targets: ['f2', 'f1', 'f3', 'f2'] }, { id: 'f9', type: 'combine', target: '', targets: ['f2'] }, { id: 'f9', type: 'combine', targets: ['f2'] }, { id: 'f9', type: 'combine', target: 'f1' }, { id: 'f9', type: 'combine', target: 'f1', targets: 'abc' }, { id: 'f9', type: 'extrude', target: 'f1' },
  { id: 'f9', type: 'combine', keepTarget: true, target: 'f1', targets: ['f2'] }, { id: 'f9', type: 'combine', keepTarget: true, target: 'f1', targets: ['f2', 'f3'] }, { id: 'f9', type: 'combine', keepTarget: true, target: 'f2' }, { id: 'f9', type: 'combine', keepTarget: false, target: 'f1' },
  { type: 'extrude', op: 'cut' }, { type: 'extrude', op: 'cut', keepRemoved: true }, { type: 'revolve', op: 'cut', keepRemoved: true }, { type: 'combine', op: 'cut', keepRemoved: true }, { type: 'combine', op: 'join', keepRemoved: true }, { type: 'sketch', op: 'cut', keepRemoved: true }, { type: 'extrude', op: 'cut', keepRemoved: 1 }];
for (const f of feats) {
  C('cutGap', { f }, () => B.cutGap(f)); C('sidesOf', { f }, () => B.sidesOf(f)); C('combineOpts', { f }, () => B.combineOpts(f)); C('sharedFaces', { f }, () => B.sharedFaces(f));
  C('combineTargets', { f }, () => B.combineTargets(f)); C('canKeepRemoved', { f }, () => B.canKeepRemoved(f)); C('keepsRemoved', { f }, () => B.keepsRemoved(f));
  C('keptOriginalId', { f, target: 'f1' }, () => B.keptOriginalId(f || {}, 'f1'));
  for (const g of feats.slice(24, 30)) if (f && g && g.type === 'combine' && f.type === 'combine') C('newOriginals', { before: f, after: g }, () => B.newOriginals(f, g));
  C('newOriginals', { before: null, after: f }, () => B.newOriginals(null, f)); C('newOriginals', { before: f, after: null }, () => B.newOriginals(f, null));
}
for (const v of [true, false, 'all', 'flat', '', 'x', 1, 0, null, undefined, {}]) C('combineMergeLevel', { v: v === undefined ? null : v }, () => B.combineMergeLevel(v));
for (const o of [null, undefined, {}, { tol: 1 }, { tol: 0, merge: true }, { merge: 'flat' }, { merge: 'all', each: true }, { each: true }, { each: 1 }, { tol: -1, merge: 'bad' }, { tol: '3' }, 0, '', 5, []]) C('cleanCombineOpts', { o: o === undefined ? null : o }, () => B.cleanCombineOpts(o));
for (const s of [0, 1, 10, 1000, -5, 1e-12, NaN]) C('combineTolMax', { size: s }, () => B.combineTolMax(s));
for (const shape of ['round', 'ring', 'oval', 'x']) for (const k of ['projInto', 'projDiameter', 'projRing', 'projLength', 'projWidth', 'projTurn']) C('projUses', { shape, k }, () => B.projUses(shape, k));
const picks = [null, 5, 'x', {}, { sketch: 's1', line: 'l1' }, { sketch: 's1' }, { sketch: 's'.repeat(65), line: 'a' }, { sketch: 's', line: 'a'.repeat(65) }, { sketch: 5, line: 'a' },
  { body: 'f1', edge: { faces: ['a', 'b'], at: [1, 2, 3] } }, { body: 'f1', edge: { faces: ['a', 'b'], at: [1, 2, 3], lines: [[0, 0, 0, 1, 1, 1]] } }, { body: 'f1', edge: { faces: ['a', 'b'], at: [1, 2, 3], lines: new Array(9).fill(1) } },
  { body: 'f1', edge: { faces: ['a', 'b'], at: [1, 2, 3], lines: ['x'.repeat(2100)] } }, { body: 'f1', edge: { faces: ['a'], at: [1, 2, 3] } }, { body: 'f1', edge: { faces: ['a', 5], at: [1, 2, 3] } }, { body: 'f1', edge: { faces: ['a', 'b'], at: [1, 2] } },
  { body: 'f1', edge: { faces: ['a', 'b'], at: [1, 2, null] } }, { body: 5, edge: { faces: ['a', 'b'], at: [1, 2, 3] } }, { body: 'b'.repeat(201), edge: { faces: ['a', 'b'], at: [1, 2, 3] } }, { body: 'f1', edge: { faces: ['a'.repeat(301), 'b'], at: [1, 2, 3] } }, { body: 'f1' }, { body: 'f1', edge: null }];
for (const p of picks) C('readPick', { p: p === undefined ? null : p }, () => H.readPick(p));
for (const v of [0.1, 0.05, 0.5, 0.99, 1, 1.5, NaN, Infinity, '0.5', null, undefined, 0]) C('goodOpacity', { v: v === undefined ? null : v }, () => H.goodOpacity(v));

// ---- bodyInfo edits
const infos = [undefined, {}, { f1: { name: 'Base' } }, { f1: { hidden: true } }, { f1: { name: 'x', hidden: true, opacity: 0.5, nopick: true, wire: true, ref: true, shapeLocked: true, material: { name: 'm' } } }, { f1: { opacity: 0.4 }, f2: { hidden: true } }, { f2: { hidden: true } }, { f1: null }, { f1: { name: 'Base' }, f0: { opacity: 0.3 } }];
const sceneParts = (info) => ({ features: [{ id: 'f1', type: 'extrude', name: 'Base' }, { id: 'f2', type: 'extrude', name: 'Boss' }], ...(info === undefined ? {} : { bodyInfo: info }) });
const edit = (op, args, fn) => { const part = sceneParts(args.info); C(op, args, () => { fn(part); return clone(part); }); };
for (const info of infos) {
  for (const [id, name] of [['f1', 'New'], ['f1', 'Base'], ['f1', ''], ['f1', null], ['f2', '  spaced \u0001 name  '], ['f1', 'x'.repeat(1100)], ['f9', 'Ghost'], ['f1', undefined], ['f1', 5]]) edit('setBodyName', { info, id, name: name === undefined ? null : name }, (p) => B.setBodyName(p, id, name));
  for (const [id, m] of [['f1', { name: 'steel', density: 7.85 }], ['f1', null], ['f2', undefined], ['f1', 0]]) edit('setBodyMaterial', { info, id, material: m === undefined ? null : m }, (p) => B.setBodyMaterial(p, id, m));
  for (const [ids, h] of [[['f1'], true], [['f1', 'f2'], true], [['f1', 'f2'], false], [[], true], [[], false], [['f3'], false]]) edit('setBodiesHidden', { info, ids, hidden: h }, (p) => B.setBodiesHidden(p, ids, h));
  for (const [id, key, v] of [['f1', 'opacity', 0.5], ['f1', 'opacity', 0.05], ['f1', 'opacity', 1], ['f1', 'opacity', 1.5], ['f1', 'opacity', null], ['f1', 'opacity', 0.456], ['f1', 'nopick', true], ['f1', 'nopick', false], ['f1', 'wire', 1], ['f1', 'wire', null], ['f0', 'opacity', 0.3], ['f0', 'wire', true], ['f1', 'bogus', true], ['f1', 'opacity', '0.5']]) edit('setBodyDisplay', { info, id, key, value: v }, (p) => B.setBodyDisplay(p, id, key, v));
  for (const [ids, on] of [[['f1'], true], [['f1', 'f2'], false], [[], true]]) { edit('setBodyReference', { info, ids, on }, (p) => B.setBodyReference(p, ids, on)); edit('setShapeLock', { info, ids, on }, (p) => B.setShapeLock(p, ids, on)); }
  for (const ids of [['f1'], ['f1', 'f2'], [], ['f9']]) edit('resetBodyDisplay', { info, ids }, (p) => B.resetBodyDisplay(p, ids));
}

// ---- regens
const face = (name) => ({ name });
const regenA = { bodies: [{ id: 'f1', volume: 1000, bbox: { min: [0, 0, 0], max: [10, 10, 10] } }, { id: 'f2', volume: 500, bbox: { min: [20, 0, 0], max: [30, 10, 10] } }, { id: 'f3', volume: 125, colour: '#fff' }],
  faces: [face('f1.top'), face('f1.bottom'), face('f1.side'), face('f2.top'), face('f2.side'), face('f3.top'), face('f3.end')], faceBody: ['f1', 'f1', 'f1', 'f2', 'f2', 'f3', 'f3'],
  edges: [{ faces: ['f1.top', 'f1.side'], at: [5, 0, 10], len: 10 }, { faces: ['f1.bottom', 'f1.side'], at: [5, 0, 0], len: 10 }, { faces: ['f2.top', 'f2.side'], at: [25, 0, 10], len: 10, circ: { r: 2 } }, { faces: ['f3.top', 'f3.end'], at: [40, 0, 0], len: 3 }, { faces: ['f1.top', 'f2.top'], at: [15, 0, 10], len: 1 }, { faces: [], at: [0, 0, 0] }, { at: [1, 1, 1], len: 2 }],
  results: { f1: { status: 'ok', bodies: ['f1'] }, f2: { status: 'ok', bodies: ['f1', 'f2'] }, f3: { status: 'ok', bodies: ['f1', 'f2', 'f3'] } } };
const regenOne = { bodies: [{ id: 'f1', volume: 10 }], faces: [face('f1.a')], faceBody: ['f1'], edges: [], results: {} };
const regenNoFB = { bodies: [{ id: 'f1' }, { id: 'f2' }], faces: [], results: {} };
const regenImp = { bodies: [{ id: 'f1' }, { id: 'f2' }], faces: [face('f1.a'), face('f2.a')], importFaceBody: ['f1', 'f2'], edges: [] };
const regenJoin = { bodies: [{ id: 'f1' }, { id: 'f2' }], faces: [face('f1.a'), face('f1.b'), face('f2.a'), face('f3.a')], faceBody: ['f1', 'f1', 'f2', 'f3'], results: { f1: { status: 'ok', bodies: ['f1'] }, f2: { status: 'ok', bodies: ['f1', 'f2'] }, f3: { status: 'ok', bodies: ['f2', 'f4'] }, f4: { status: 'failed', bodies: ['f2'] }, f5: { status: 'ok', bodies: 'x' } } };
const regenJoin2 = { bodies: [{ id: 'f2' }], faces: [face('f1.a'), face('f2.a'), face('f3.a')], faceBody: ['f2', 'f2', 'f2'], results: { f1: { status: 'ok', bodies: ['f1', 'f9'] }, f2: { status: 'ok', bodies: ['f2'] }, f3: { status: 'ok', bodies: ['f3'] } } };
const regens = { regenA, regenOne, regenNoFB, regenImp, regenJoin, regenJoin2, none: null };
const pAll = (info, extra = {}) => ({ features: [{ id: 'f1', type: 'extrude' }, { id: 'f2', type: 'extrude', op: 'new' }, { id: 'f3', type: 'extrude', op: 'new' }, { id: 'f4', type: 'combine', op: 'join', target: 'f1', tools: ['f2', 'f3'] }], ...(info ? { bodyInfo: info } : {}), ...extra });
const pJoin = (info) => ({ features: [{ id: 'f1', type: 'extrude' }, { id: 'f2', type: 'combine', op: 'join', target: 'f1', tools: ['f9'] }, { id: 'f3', type: 'extrude' }, { id: 'f4', type: 'union' }, { id: 'f5', type: 'extrude' }], ...(info ? { bodyInfo: info } : {}) });
const infosR = [undefined, { f1: { hidden: true }, f3: { hidden: true } }, { f2: { opacity: 0.3, nopick: true, wire: true } }, { f1: { ref: true }, f3: { ref: true } }, { f2: { ref: true }, f9: { ref: true } }, { f0: { opacity: 0.4, nopick: true } }, { f1: { shapeLocked: true }, f2: { shapeLocked: true }, f1h: 0 }];
for (const [rn, regen] of Object.entries(regens)) {
  const R = () => regenOf(regen);
  C('bodiesListed', { rn, regen }, () => B.bodiesListed(R())); C('displayIds', { rn, regen }, () => B.displayIds(R()));
  C('stepIds', { rn, regen, part: pAll({ f1: { hidden: true } }), hiddenToo: false }, () => B.stepIds(pAll({ f1: { hidden: true } }), R(), false));
  C('stepIds', { rn, regen, part: pAll({ f1: { hidden: true } }), hiddenToo: true }, () => B.stepIds(pAll({ f1: { hidden: true } }), R(), true));
  for (const rr of [regen?.bodies?.[0], undefined]) C('hasDisplay', { e: rr || null }, () => B.hasDisplay(rr));
  for (const info of infosR) {
    for (const [pn, mkp] of [['all', pAll], ['join', pJoin]]) {
      const joinOnly = pn === 'join';
      const part = mkp(info);
      const base = { rn, regen, part };
      if (!joinOnly) C('invertHiddenPlan', { ...base, extra: [] }, () => B.invertHiddenPlan(part, R(), []));
      if (!joinOnly) C('invertHiddenPlan', { ...base, extra: ['f7'] }, () => B.invertHiddenPlan(part, R(), ['f7']));
      if (!joinOnly) C('invertBodiesHidden', { ...base }, () => { const p = clone(part); B.invertBodiesHidden(p, B.invertHiddenPlan(p, R(), [])); return p; });
      if (!joinOnly) C('bodyLook', { ...base, focus: null }, () => { const l = B.bodyLook(part, R(), null); return l && { clear: l.clear.map((c) => ({ ...c, faces: set(c.faces) })), nopick: l.nopick instanceof Set ? set(l.nopick) : l.nopick, noEdges: set(l.noEdges), wire: l.wire instanceof Set ? set(l.wire) : l.wire }; });
      if (!joinOnly) for (const focus of ['f1', 'f2']) C('bodyLook', { ...base, focus }, () => { const l = B.bodyLook(part, R(), focus); return l && { clear: l.clear.map((c) => ({ ...c, faces: set(c.faces) })), nopick: l.nopick instanceof Set ? set(l.nopick) : l.nopick, noEdges: set(l.noEdges), wire: l.wire instanceof Set ? set(l.wire) : l.wire }; });
      if (!joinOnly) C('hiddenGeometry', { ...base, shown: null, ids: null }, () => { const g = B.hiddenGeometry(part, R(), null, null); return g && { faces: set(g.faces), edges: set(g.edges), bodies: set(g.bodies) }; });
      if (!joinOnly) C('hiddenGeometry', { ...base, shown: 'f1', ids: null }, () => { const g = B.hiddenGeometry(part, R(), 'f1', null); return g && { faces: set(g.faces), edges: set(g.edges), bodies: set(g.bodies) }; });
      if (!joinOnly) C('hiddenGeometry', { ...base, shown: null, ids: ['f2', 'f3'] }, () => { const g = B.hiddenGeometry(part, R(), null, ['f2', 'f3']); return g && { faces: set(g.faces), edges: set(g.edges), bodies: set(g.bodies) }; });
      C('bodyJoins', base, () => B.bodyJoins(part, R()));
      C('mixedJoins', base, () => B.mixedJoins(part, R()));
      C('referenceIds', base, () => B.referenceIds(part, R()));
      for (const id of ['f1', 'f2', 'f9']) C('joinedWith', { ...base, id }, () => B.joinedWith(part, R(), id));
      if (!joinOnly) C('lockPrints', base, () => [...B.lockPrints(part, R())]);
      if (!joinOnly) C('lockBroken', { ...base, other: 'regenOne', regen2: regenOne }, () => { const pr = B.lockPrints(part, R()); return B.lockBroken(part, regenOf(regenOne), pr); });
      if (!joinOnly) C('lockBroken', { ...base, other: 'same' }, () => { const pr = B.lockPrints(part, R()); return B.lockBroken(part, R(), pr); });
    }
  }
  for (const under of [{ face: 0 }, { face: 3 }, { face: 5 }, { face: 99 }, { edge: 0 }, { edge: 2 }, { edge: 3 }, { edge: 5 }, { edge: 6 }, { edge: 99 }, {}, null]) C('bodyEdgeSet', { rn, regen, under }, () => { const r = B.bodyEdgeSet(R(), under); return r && { key: r.key, edges: set(r.edges) }; });
  for (const id of ['f1', 'f2', 'f3', 'f9']) { C('shapePrint', { rn, regen, id }, () => B.shapePrint(R(), id)); for (const id2 of ['f1', 'f2']) C('samePrint', { rn, regen, id, id2 }, () => B.samePrint(B.shapePrint(R(), id), B.shapePrint(R(), id2))); }
  for (const id of ['f1', 'f2']) for (const [rn2, r2] of Object.entries(regens)) C('samePrint', { rn, regen, id, rn2, regen2: r2, id2: id }, () => B.samePrint(B.shapePrint(R(), id), B.shapePrint(regenOf(r2), id)));
}
// a moved or reshaped body
const moved = clone(regenA); moved.edges.forEach((e) => { if (e.at) e.at = [e.at[0] + 100, e.at[1] + 7, e.at[2]]; }); moved.bodies[0].bbox = { min: [100, 7, 0], max: [110, 17, 10] };
const shorter = clone(regenA); shorter.edges[0].len = 9; const vol = clone(regenA); vol.bodies[0].volume = 1000.0001; const vol2 = clone(regenA); vol2.bodies[0].volume = 1000.1;
for (const [n, r] of Object.entries({ moved, shorter, vol, vol2 })) for (const id of ['f1', 'f2']) C('samePrint', { rn: 'regenA', regen: regenA, id, rn2: n, regen2: r, id2: id }, () => B.samePrint(B.shapePrint(regenOf(regenA), id), B.shapePrint(regenOf(r), id)));
for (const [a, b] of [[[], []], [['a'], ['a', 'b']], [['a', 'b', 'c'], ['a', 'b', 'c']]]) for (const cur of ['a', 'b', 'c', 'z', null]) for (const dir of [1, -1]) for (const order of [undefined, ['c', 'z', 'a', 'b', 'y']]) {
  C('stepNext', { ids: b, cur, dir, order: order || null }, () => B.stepNext(b, cur, dir, order === undefined ? b : order));
}
for (const cur of ['a', 'b', 'q', null, 'z']) for (const dir of [1, -1]) for (const order of [['z', 'y', 'q', 'a'], ['q'], []]) C('stepNext', { ids: ['a', 'b'], cur, dir, order }, () => B.stepNext(['a', 'b'], cur, dir, order));

// ---- copyTargetLook
const ctl = (info, colors, regen) => ({ features: [{ id: 'f1', type: 'extrude' }, { id: 'f9', type: 'combine', keepTarget: true, target: 'f1' }], ...(info ? { bodyInfo: info } : {}), ...(colors ? { faceColors: colors } : {}) });
for (const info of [undefined, { f1: { material: { name: 'm' }, shapeLocked: true, opacity: 0.5, ref: true, name: 'n', hidden: true } }, { f1: { name: 'n' } }, { f1: { material: { name: 'm' } }, 'f1@f9#1': { name: 'taken' } }, { f2: { material: 1 } }])
  for (const colors of [undefined, [], [{ name: 'f1.top', color: '#f00' }, { name: 'f2.top', color: '#0f0' }], [{ name: 'f1.top', color: '#f00' }, { name: 'f1.top@f9#1', color: '#00f' }]])
    for (const [rn, regen] of Object.entries({ regenA, none: null })) for (const ids of [['f1'], ['f1', 'f2'], []]) {
      const f = { id: 'f9', type: 'combine' };
      C('copyTargetLook', { info: info || null, colors: colors || null, rn, regen, ids }, () => { const p = ctl(info, colors); B.copyTargetLook(p, f, ids, regenOf(regen)); return clone(p); });
    }

// ---- labels
const lp = { features: [
  { id: 'f1', type: 'extrude', name: 'Base' }, { id: 'f2', type: 'extrude', name: 'Pocket', op: 'cut', keepRemoved: true }, { id: 'f3', type: 'split', name: 'Cut', pieces: 3 }, { id: 'f4', type: 'split', name: 'SketchCut', tool: { kind: 'sketch', sketch: 's' } },
  { id: 'f5', type: 'cells', name: 'Cells' }, { id: 'f6', type: 'panels', name: 'Boards', steps: [{ n: 1, name: 'Left' }, { n: 2 }, { n: 3, name: '' }] }, { id: 'f7', type: 'separate', name: 'Sep' }, { id: 'f8', type: 'combine', name: 'Merge', keepTarget: true },
  { id: 'f9', type: 'import', name: 'Imp', solids: [{ name: 'Bolt' }, { name: '' }, {}, null] }, { id: 'f10', type: 'hardware', kind: 'clamp', standoff: true, name: 'Strap' }, { id: 'f11', type: 'hardware', kind: 'cablechannel', fitting: 'path', lid: true, name: 'Chan' },
  { id: 'f12', type: 'hardware', kind: 'cablechannel', fitting: 'path', lid: false, name: 'Chan2' }, { id: 'f13', type: 'lpattern', name: 'Rows' }, { id: 'f14', type: 'split', name: 'Plain' }, { id: 'f15', type: 'extrude' }, { id: 'f16', type: 'hardware', kind: 'clamp', name: 'Clamp' },
  { id: 'f17', type: 'combine', name: 'Merge2' }, { id: 'f18', type: 'hardware', kind: 'cablechannel', fitting: 'path', name: 'Chan3' }],
  bodyInfo: { f1: { name: 'Renamed base' }, 'f1@f8#1': { name: 'Own' }, f15: { hidden: true } } };
const labelIds = ['f1', 'f1:2', 'f1@f3#1', 'f1@f3#2', 'f1@f4#3', 'f1@f5#4', 'f1@f6#1', 'f1@f6#2', 'f1@f6#3', 'f1@f6#0', 'f1@f6#9', 'f1@f7#2', 'f1@f8#1', 'f1@f8#2', 'f9', 'f9:2', 'f9:3', 'f9:4', 'f9:5', 'f9:1', 'f10', 'f10:2', 'f11', 'f11:2', 'f11:3', 'f11:4', 'f11:5', 'f12', 'f12:2', 'f12:3', 'f18', 'f18:2', 'f2', 'f2:2', 'f2@f3#1', 'f14:2', 'f14', 'f99', 'f1@f99#1', 'f1@f13#2', 'f13:2', 'f15', 'f16', 'f16:2', 'f17@f8#1', 'f1@f3#1@f8#1', 'f1@f8#1@f3#2', 'f1@f3#1@f6#2', 'f1@f3#1@f7#1@f5#2', 'xyz', '', 'f1@', 'f01', 'f1:0', 'f1:', 'F1', 'f1@f3', 'f1@f3#', 'f1:2@f3#1', 'f1:2:3'];
for (const id of labelIds) { C('autoBodyLabel', { id, part: lp }, () => B.autoBodyLabel(lp, id)); C('bodyLabel', { id, part: lp }, () => B.bodyLabel(lp, id)); }
C('autoBodyLabel', { id: null, part: lp }, () => B.autoBodyLabel(lp, null));
for (const [f, n, block] of [[lp.features[5], '1', 'X'], [lp.features[5], '2', 'X'], [lp.features[5], '3', 'X'], [lp.features[5], '0', 'X'], [lp.features[5], '7', 'X'], [{}, '1', 'X'], [{ steps: [] }, '0', 'B'], [lp.features[5], '01', 'X']]) C('panelWords', { f, n, block }, () => B.panelWords(f, n, block));
for (const s of ['abc', '  pad  ', 'a\u0000b\u001fc\u007fd', 'x'.repeat(1200), '', null, undefined, 42, true, { a: 1 }, ['x', 'y'], '\ufeff bom \u00a0', '\u0085nel']) C('cleanBodyName', { s: s === undefined ? null : s }, () => B.cleanBodyName(s));

// ---- dependsOn
const sample = [{}, { type: 'weld', along: [{ sketch: 's1' }, { sketch: 's2' }] }, { type: 'weld', projections: true, projSketch: 'sp' }, { type: 'weld', plug: true, studSketch: 'ss' }, { type: 'weld', picked: true, picks: [{ sketch: 'k1' }, { body: 'f4@f5#1' }, { body: 'junk' }, {}] },
  { type: 'combine', target: 'f1', tools: ['f2', 'f3:2', 'bad'], targets: ['f6@f7#1'] }, { type: 'combine', target: 5, tools: [], targets: [] }, { type: 'extrude', bodies: ['f2'], tools: ['f3'], target: 'f4' }, { type: 'lpattern', bodies: ['f2@f3#1'] }, { type: 'cpattern', bodies: 'x' },
  { type: 'split', tool: { kind: 'ref', feature: 'f8' } }, { type: 'split', tool: { kind: 'sketch', sketch: 'f9' } }, { type: 'split', tool: { kind: 'face', feature: 'f4', name: 'f5.top@f6#1' } }, { type: 'split', tool: null }, { type: 'split', tool: 'x' },
  { type: 'cells', planes: [{ kind: 'ref', feature: 'f1' }, { kind: 'face', feature: 'f2', name: 'f3.a' }, null, 5] }, { type: 'boundaryfill', planes: [{ kind: 'sketch', sketch: 'f1' }], bodies: ['f2'] }, { type: 'slidepocket', dir: { kind: 'face', face: { name: 'f4.top', faces: ['f5.a'] } } },
  { type: 'slidepocket', dir: { kind: 'edge', edge: { faces: ['f6.a', 'f7.b'] } } }, { type: 'slidepocket', dir: { kind: 'ref', feature: 'f8' } }, { type: 'slidepocket', dir: null }, { type: 'offsetbody', sides: { ref: { kind: 'axis', feature: 'f9' } } }, { type: 'combine', sides: { ref: { kind: 'face', face: { name: 'f1.x' } } } },
  { type: 'movebody', fromFrame: { kind: 'corner', x: { faces: ['f1.a', 'f2.b'] }, y: { faces: ['f3.a', 'f1.b'] } }, toFrame: { kind: 'points', origin: { kind: 'vertex', edge: { faces: ['f4.a'] } } }, lines: [{ kind: 'edge', edge: { faces: ['f5.a'] } }, null] },
  { type: 'movebody', mode: 'space', edge: { faces: ['f6.a'] } }, { type: 'movebody', mode: 'translate', edge: { faces: ['f6.a'] } }, { type: 'scalebody', match: { a: { edge: { faces: ['f2.a'] } }, b: { faces: [{ name: 'f3.a' }, { name: 'f4.a' }] } }, fixed: { name: 'f5.z' } },
  { type: 'movebody', axis: { kind: 'ref', feature: 'f1' }, from: { kind: 'axis', feature: 'f2' }, to: { kind: 'line', sketch: 'f3' }, point: { kind: 'sketch', sketch: 'f4' } }, { type: 'scalebody', point: { kind: 'vertex', edge: { faces: ['f5.a', 'f6.b'] } } },
  { type: 'movebody', from: { kind: 'mark', edge: { faces: ['f7.a'] }, face: { name: 'f8.a' }, bodies: ['f9@f1#1', 'f2'] }, to: { kind: 'mark' } }, { type: 'movebody', from: { kind: 'vertex', edge: { faces: 'x' } } }, { type: 'movebody', axis: 5, from: null, to: undefined }];
for (const f of sample) C('bodiesDeps', { f }, () => B.bodiesDeps(f));
for (const v of [null, 5, {}, [], { sketch: 's' }, { kind: 'ref', feature: 'f3' }, { kind: 'axis', feature: 'f4', sketch: 'f5' }, { faces: ['f1.a', 'f2.b'], name: 'f3.c' }, { faces: 'x', name: 5 }, [{ sketch: 'a' }, [{ kind: 'ref', feature: 'b' }]], { deep: { deeper: { sketch: 'z', faces: ['f9.x'] }, list: [{ name: 'f8.n' }] } }, { kind: 'ref' }])
  C('moveRefDeps', { v: v === undefined ? null : v }, () => set(H.moveRefDeps(v)));

// ---- arithmetic
const vecs = [[1, 0, 0], [0, 1, 0], [0, 0, 1], [-1, 0, 0], [0, -1, 0], [0, 0, -1], [0.6, 0.8, 0], [1 / Math.sqrt(3), 1 / Math.sqrt(3), 1 / Math.sqrt(3)], [-0.267261241912, 0.534522483825, -0.801783725737], [0.999999999999, 1e-6, 0]];
for (const a of vecs) for (const b of vecs) { C('minimalRotation', { a, b }, () => B.minimalRotation(a, b)); }
for (const a of vecs.slice(0, 7)) C('minimalRotation', { a, b: a.map((x) => -x), perp: [0, 0, 1] }, () => B.minimalRotation(a, a.map((x) => -x), [0, 0, 1]));
C('minimalRotation', { a: [1, 0, 0], b: [-1, 0, 0], perp: [0, 1, 0] }, () => B.minimalRotation([1, 0, 0], [-1, 0, 0], [0, 1, 0]));
for (const k of vecs.slice(0, 8)) for (const ang of [0, 0.3, Math.PI / 2, Math.PI, -2.1, 7]) C('axisRotation', { k, ang }, () => B.axisRotation(k, ang));
const m3 = [[1, 2, 3], [0, 1, 4], [5, 6, 0]], m3b = [[0.5, 0, 1], [2, 1, 0], [0, 3, 1]];
C('mat3Mul', { A: m3, B: m3b }, () => B.mat3Mul(m3, m3b)); C('mat3Apply', { A: m3, v: [1, 2, 3] }, () => B.mat3Apply(m3, [1, 2, 3]));
for (const [R, c, t] of [[B.axisRotation([0, 0, 1], 0.5), [1, 2, 3], [4, 5, 6]], [B.axisRotation([0, 1, 0], 1), undefined, undefined], [B.axisRotation([1, 0, 0], 2), [0, 0, 0], [1, 0, 0]]]) C('rigid', { R, c: c || null, t: t || null }, () => B.rigid(R, c, t));
C('scaleAbout', { c: [1, 2, 3], sx: 2, sy: 0.5, sz: 3 }, () => B.scaleAbout([1, 2, 3], 2, 0.5, 3));
const fr = (o, xv, yv) => B.frameFromVectors(o, xv, yv);
for (const [o, xv, yv] of [[[0, 0, 0], [1, 0, 0], [0, 1, 0]], [[1, 2, 3], [2, 0, 0], [1, 1, 0]], [[0, 0, 0], [1, 0, 0], [2, 0, 0]], [[0, 0, 0], [0, 0, 0], [0, 1, 0]], [[0, 0, 0], [1, 0, 0], [0, 0, 0]], [[0, 0, 0], [1, 0, 0], [1, 1e-7, 0]], [[0, 0, 0], [1, 0, 0], [1, 1e-5, 0]], [[5, 5, 5], [0, 0, -3], [0, 2, 1]], [[0, 0, 0], [NaN, 0, 0], [0, 1, 0]]]) {
  C('frameFromVectors', { o, xv, yv }, () => fr(o, xv, yv));
  const F = fr(o, xv, yv);
  if (F) C('frameRotation', { o, xv, yv }, () => H.frameRotation(F));
}
const F1 = fr([0, 0, 0], [1, 0, 0], [0, 1, 0]), F2 = fr([10, 5, -3], [0, 1, 0], [-1, 0, 0]), F3 = fr([1, 2, 3], [1, 1, 0], [0, 1, 1]);
for (const [a, b] of [[F1, F2], [F2, F1], [F3, F2], [F1, F1], [F3, F3]]) for (const off of [[0, 0, 0], [1, 2, 3]]) for (const turn of [[0, 0, 0], [90, 0, 0], [0, 180, 0], [0, 0, 45], [10, 20, 30], [360, 90, 270]]) {
  C('frameMatrix', { from: a, to: b, offset: off, turn }, () => B.frameMatrix(a, b, off, turn));
}
C('frameMatrix', { from: F1, to: F2 }, () => B.frameMatrix(F1, F2));
const lines = [{ o: [0, 0, 0], d: [1, 0, 0] }, { o: [0, 5, 0], d: [0, 1, 0] }, { o: [1, 2, 3], d: [0, 0, -1] }, { o: [0, 0, 0], d: [-1, 0, 0] }, { o: [3, 3, 3], d: [0.577350269, 0.577350269, 0.577350269] }];
for (const a of lines) for (const b of lines) for (const flip of [false, true]) for (const about of [null, [2, 0, 0]]) C('lineMatrix', { a, b, flip, about }, () => B.lineMatrix(a, b, flip, about));
const faces = [{ o: [0, 0, 0], n: [0, 0, 1] }, { o: [0, 0, 5], n: [0, 0, -1] }, { o: [1, 1, 1], n: [1, 0, 0], center: [1, 2, 3] }, { o: [0, 0, 0], n: [0, 3, 0] }, { o: [2, 0, 0], n: [0.6, 0, 0.8] }];
for (const a of faces) for (const b of faces) for (const flip of [false, true]) for (const gap of [0, 2]) C('faceMatrix', { a, b, flip, gap }, () => B.faceMatrix(a, b, flip, gap));
C('faceMatrix', { a: faces[0], b: faces[1], flip: true }, () => B.faceMatrix(faces[0], faces[1], true));
const R0 = { fail: (m) => { throw new Error(m); } };
for (const [e, p, gap] of [[{ a: [0, 0, 5], b: [10, 0, 5] }, { o: [0, 0, 0], n: [0, 0, 1] }, 0], [{ a: [0, 0, 5], b: [10, 0, 6] }, { o: [0, 0, 0], n: [0, 0, 1] }, 2], [{ a: [0, 0, -5], b: [10, 3, -4] }, { o: [0, 0, 0], n: [0, 0, 1] }, 1], [{ a: [0, 0, 0], b: [0, 0, 5] }, { o: [0, 0, 0], n: [0, 0, 1] }, 0], [{ a: [1, 1, 1], b: [1, 1, 1] }, { o: [0, 0, 0], n: [0, 0, 1] }, 0],
  [{ a: [0, 0, 0], b: [1, 0, 0] }, { o: [0, 0, 0], n: [0, 0, 0] }, 0], [{ a: [0, 0, 0], b: [1, 1, 1] }, { o: [1, 0, 0], n: [1, 1, 0] }, 0.5], [{ a: [0, 0, 1e-12], b: [1, 0, 1e-12] }, { o: [0, 0, 0], n: [0, 0, 1] }, undefined], [{ a: [0, 0, 0], b: [1, 0, 0] }, { o: [0, 0, 0], n: [0, 0, 1] }, null], [{ a: [0, 0, 2], b: [5, 1, 2] }, { o: [0, 0, 0], n: [0, 0, 2] }, 0]])
  C('edgeOntoPlane', { e, p, gap: gap === undefined ? null : gap }, () => B.edgeOntoPlane(e, p, gap, R0));
for (const items of [[{ id: 'a', lo: 0, hi: 10 }, { id: 'b', lo: 12, hi: 20 }, { id: 'c', lo: 50, hi: 60 }], [{ id: 'a', lo: 0, hi: 10 }, { id: 'b', lo: 30, hi: 40 }], [{ id: 'c', lo: 50, hi: 60 }, { id: 'a', lo: 0, hi: 10 }, { id: 'm', lo: 20, hi: 25 }, { id: 'n', lo: 22, hi: 30 }, { id: 'b', lo: 100, hi: 110 }], [{ id: 'a', lo: 0, hi: 10 }, { id: 'b', lo: 5, hi: 15 }, { id: 'c', lo: 7, hi: 17 }], [{ id: 'a', lo: 0, hi: 10 }, { id: 'b', lo: 0, hi: 12 }, { id: 'c', lo: 20, hi: 20 }]])
  C('spaceShifts', { items }, () => B.spaceShifts(items));
for (const d of [[1, 0, 0], [0, 1, 0], [0, 0, 1], [-1, 0, 0], [3, 4, 0], [1, 1, 1], [0, 0, -2]]) C('alongX', { d }, () => B.alongX(d));
const M0 = B.rigid(B.axisRotation([0, 0, 1], 0.7), [1, 2, 3], [4, 5, 6]);
for (const p of [[0, 0, 0], [1, 2, 3], [-5, 7, 0.5]]) C('unmove', { M: M0, p }, () => B.unmove(M0, p));
for (const c of [[1, 2, 3], [0, 0, 0]]) for (const fixed of [null, { n: [0, 0, 1], o: [0, 0, 5] }, { n: [0.6, 0.8, 0], o: [1, 1, 1] }]) C('scaleCentre', { c, fixed }, () => B.scaleCentre(c, fixed));
const IDm = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
for (const f of [{ offset: [1, 2, 3], mode: 'rotate' }, { offset: [1, 2, 3], mode: 'translate' }, { offset: [1, 2, 3], mode: 'space' }, { mode: 'rotate' }, { offset: null, mode: 'align' }, { offset: [0, 0, 0], mode: 'align' }]) C('withOffset', { f, M4: IDm }, () => B.withOffset(f, IDm));

// ---- path stations
const pts = {
  line: (s) => [s, 0, 0], circle: (s) => [50 * Math.cos(s / 50), 50 * Math.sin(s / 50), 0], wave: (s) => [s, 10 * Math.sin(s / 10), 0],
};
const psCases = [];
for (const [kind, L, closed] of [['line', 200, false], ['circle', 2 * Math.PI * 50, true], ['wave', 300, false], ['line', 1, false]]) {
  for (const spacing of ['equal', 'distance', 'length', 'chord', 'bogus']) for (const count of [1, 2, 4]) for (const reverse of [false, true]) for (const s0 of [0, L / 4]) for (const d of [20, L / 3, NaN]) {
    if (kind !== 'line' && L === 1) continue;
    if (kind === 'wave' && s0 === L / 4 && d === 1e-12) continue;
    psCases.push({ kind, L, closed, spacing, count, reverse, s0, d });
  }
}
for (const c of psCases) C('pathStations', c, () => { const r = B.pathStations({ L: c.L, s0: c.s0, closed: c.closed, count: c.count, spacing: c.spacing, d: c.d, reverse: c.reverse, pointAt: pts[c.kind] }); return r; });


// ---- frames, lines and Match size (the refs carry the geometry the kernel would answer: `g` for edges, faces and directions, `p` for points)
const MOCK = { point: (r) => r.p, edge: (r) => r.g, face: (r) => r.g, dir: (r) => r.g, fail: (m) => { throw new Error(m); }, bodyOf: (n) => (typeof n === 'string' && n.startsWith('f') ? n.split('.')[0] : null) };
const ln = (a, b, faces) => ({ g: { type: 'line', a, b }, ...(faces ? { faces } : {}) });
const pl = (n, at, name) => ({ g: { type: 'plane', n, at }, ...(name ? { name } : {}) });
const pt = (p) => ({ p });
const frames = {
  cornerA: { kind: 'corner', x: ln([0, 0, 0], [10, 0, 0]), y: ln([0, 0, 0], [0, 5, 0]) }, cornerB: { kind: 'corner', x: ln([0, 0, 0], [10, 0, 0]), y: ln([10, 0, 0], [10, 5, 0]) }, cornerC: { kind: 'corner', x: ln([0, 0, 0], [10, 0, 0]), y: ln([10, 0, 0], [10, -5, 0]) },
  cornerFar: { kind: 'corner', x: ln([0, 0, 0], [10, 0, 0]), y: ln([50, 0, 0], [50, 5, 0]) }, cornerPar: { kind: 'corner', x: ln([0, 0, 0], [10, 0, 0]), y: ln([0, 0, 0], [-4, 0, 0]) }, cornerCircle: { kind: 'corner', x: { g: { type: 'circle', a: [0, 0, 0], b: [1, 0, 0] } }, y: ln([0, 0, 0], [0, 5, 0]) },
  cornerTiny: { kind: 'corner', x: ln([0, 0, 0], [10, 0, 0]), y: ln([5e-7, 0, 0], [5e-7, 5, 0]) },
  faceA: { kind: 'face', face: pl([0, 0, 1], [0, 0, 0]), edge: ln([0, 0, 0], [10, 0, 0]), end: 0 }, faceB: { kind: 'face', face: pl([0, 0, 2], [0, 0, 0]), edge: ln([0, 0, 0], [10, 3, 4]), end: 1 }, faceC: { kind: 'face', face: pl([0, 0, 1], [0, 0, 0]), edge: ln([0, 0, 0], [0, 0, 5]), end: 0 },
  faceD: { kind: 'face', face: { g: { type: 'cylinder', n: [0, 0, 1] } }, edge: ln([0, 0, 0], [10, 0, 0]) }, faceE: { kind: 'face', face: { g: { type: 'plane' } }, edge: ln([0, 0, 0], [10, 0, 0]) }, faceF: { kind: 'face', face: pl([1, 0, 0], [0, 0, 0]), edge: { g: { type: 'arc', a: [0, 0, 0], b: [1, 1, 0] } } },
  faceG: { kind: 'face', face: pl([0, 0, 1], [0, 0, 0]), edge: ln([1, 1, 1], [1, 1, 1]) },
  pointsA: { kind: 'points', origin: pt([0, 0, 0]), x: pt([1, 0, 0]), xy: pt([0, 1, 0]) }, pointsB: { kind: 'points', origin: pt([1, 2, 3]), x: pt([4, 2, 3]), xy: pt([1, 6, 3]) }, pointsC: { kind: 'points', origin: pt([0, 0, 0]), x: pt([1, 0, 0]), xy: pt([2, 0, 0]) },
  pointsD: { kind: 'points', origin: pt([0, 0, 0]), x: pt([0, 0, 0]), xy: pt([0, 1, 0]) }, pointsE: { kind: 'points', origin: pt([5, 5, 5]), x: pt([5, 5, 9]), xy: pt([5, 8, 9]) },
};
const fnames = Object.keys(frames);
for (const a of fnames) for (const b of ['pointsA', 'pointsB', 'cornerA', 'faceA', a]) {
  C('frameMove', { f: { fromFrame: frames[a], toFrame: frames[b] } }, () => { const r = B.frameMove({ fromFrame: frames[a], toFrame: frames[b] }, MOCK); return { from: r.from, to: r.to, M: r.M }; });
}
for (const extra of [{ ox: 1, oy: 2, oz: 3 }, { rx: 90, ry: 45, rz: 10 }, { ox: 5, rz: 180 }, { ox: '2', rx: NaN }]) C('frameMove', { f: { fromFrame: frames.pointsB, toFrame: frames.cornerA, ...extra } }, () => { const f = { fromFrame: frames.pointsB, toFrame: frames.cornerA, ...extra }; const r = B.frameMove(f, MOCK); return { from: r.from, to: r.to, M: r.M }; });
for (const f of [{}, { fromFrame: frames.pointsA }, { toFrame: frames.pointsA }, { fromFrame: null, toFrame: frames.pointsA }]) C('frameMove', { f }, () => B.frameMove(f, MOCK));
const lrefs = [{ kind: 'edge', edge: ln([0, 0, 0], [10, 0, 0]) }, { kind: 'edge', edge: ln([0, 0, 0], [0, 0, 0]) }, { kind: 'edge', edge: { g: { type: 'circle', axis: { o: [1, 2, 3], d: [0, 0, 2] } } } }, { kind: 'edge', edge: { g: { type: 'circle' } } }, { kind: 'edge', edge: { g: { type: 'circle', axis: { o: [0, 0, 0], d: [0, 0, 0] } } } }, { kind: 'edge', edge: { g: { type: 'arc', a: [0, 0, 0], b: [1, 0, 0] } } },
  { kind: 'round', face: { g: { type: 'cylinder', axis: { o: [0, 1, 0], d: [3, 4, 0] } } } }, { kind: 'round', face: { g: { type: 'cone', axis: { o: [0, 1, 0], d: [0, 0, -1] } } } }, { kind: 'round', face: { g: { type: 'plane', axis: { o: [0, 0, 0], d: [1, 0, 0] } } } }, { kind: 'round', face: { g: { type: 'cylinder' } } },
  { kind: 'axis', g: { o: [1, 1, 1], d: [0, 5, 0] } }, { kind: 'ref', g: { o: [0, 0, 0], d: [0, 0, 0] } }, { g: { o: [2, 2, 2], d: [1, 1, 1] } }];
for (const r of lrefs) C('lineOf', { r }, () => B.lineOf(r, MOCK));
const srefs = [null, {}, { edge: ln([0, 0, 0], [10, 0, 0], ['f1.a', 'f1.b']) }, { edge: ln([0, 0, 0], [3, 4, 0], ['f1.a', 'f1.b']) }, { edge: { g: { type: 'circle' }, faces: ['f1.a'] } }, { edge: ln([1, 1, 1], [1, 1, 1], ['f1.a']) },
  { face: { g: { type: 'cylinder', r: 5 }, name: 'f1.cyl' } }, { face: { g: { type: 'cylinder', r: 0 }, name: 'f1.cyl' } }, { face: { g: { type: 'plane', r: 5 }, name: 'f1.cyl' } }, { face: { g: { type: 'cylinder' }, name: 'f1.cyl' } },
  { faces: [pl([0, 0, 1], [0, 0, 0], 'f1.a'), pl([0, 0, -1], [0, 0, 7], 'f1.b')] }, { faces: [pl([0, 0, 1], [0, 0, 0], 'f1.a'), pl([0, 1, 0], [0, 0, 7], 'f1.b')] }, { faces: [pl([0, 0, 1], [0, 0, 0], 'f1.a'), pl([0, 0, 3], [0, 0, 0], 'f1.b')] },
  { faces: [pl([0, 0, 1], [0, 0, 0], 'f1.a'), { g: { type: 'cylinder', n: [0, 0, 1] }, name: 'f1.b' }] }, { faces: [{ g: { type: 'plane', n: [0, 0, 1], o: [0, 0, 1] }, name: 'f1.a' }, { g: { type: 'plane', n: [0, 0, 1], o: [0, 0, 6] }, name: 'f1.b' }] }, { faces: [pl([0, 0, 1], [0, 0, 0], 'f1.a')] }];
for (const sp of srefs) C('sizeOf', { sp }, () => B.sizeOf(sp, MOCK));
const e = (a, b, faces) => ln(a, b, faces);
const msF = [
  { match: { a: { edge: e([0, 0, 0], [10, 0, 0], ['f1.a', 'f1.b']) }, b: { edge: e([0, 0, 0], [20, 0, 0], ['f2.a', 'f2.b']) } } },
  { match: { a: { edge: e([0, 0, 0], [10, 0, 0], ['f1.a', 'f1.b']) }, b: { edge: e([0, 0, 0], [20, 0, 0], ['f2.a', 'f2.b']) }, along: true } },
  { match: { a: { edge: e([0, 0, 0], [0, 10, 0], ['f1.a', 'f1.b']) }, b: { edge: e([0, 0, 0], [5, 0, 0], ['f2.a']) }, along: true } },
  { match: { a: { edge: e([0, 0, 0], [0, 0, -10], ['f1.a']) }, b: { edge: e([0, 0, 0], [20, 0, 0], ['f2.a']) }, along: true } },
  { match: { a: { edge: e([0, 0, 0], [6, 8, 0], ['f1.a']) }, b: { edge: e([0, 0, 0], [20, 0, 0], ['f2.a']) }, along: true } },
  { match: { a: { edge: e([0, 0, 0], [10, 0, 0], ['f3.a']) }, b: { edge: e([0, 0, 0], [20, 0, 0], ['f2.a']) } } },
  { match: { a: { edge: e([0, 0, 0], [10, 0, 0], ['f1.a']) }, b: { edge: e([0, 0, 0], [20, 0, 0], ['f1.b']) } } },
  { match: { a: { edge: e([0, 0, 0], [10, 0, 0], ['x.a']) }, b: { edge: e([0, 0, 0], [20, 0, 0], ['f2.a']) } } },
  { match: { a: { edge: e([0, 0, 0], [10, 0, 0], ['f1.a']) }, b: { edge: e([0, 0, 0], [20, 0, 0], ['y.a']) } } },
  { match: { a: { face: { g: { type: 'cylinder', r: 5 }, name: 'f1.c' } }, b: { face: { g: { type: 'cylinder', r: 8 }, name: 'f2.c' } } } },
  { match: { a: { face: { g: { type: 'cylinder', r: 5 }, name: 'f1.c' } }, b: { face: { g: { type: 'cylinder', r: 8 }, name: 'f2.c' } }, along: true } },
  { match: { a: { face: { g: { type: 'cylinder', r: 5 }, name: 'f1.c' } }, b: { edge: e([0, 0, 0], [20, 0, 0], ['f2.a']) } } },
  { match: { a: { faces: [pl([0, 0, 1], [0, 0, 0], 'f1.a'), pl([0, 0, 1], [0, 0, 4], 'f1.b')] }, b: { faces: [pl([1, 0, 0], [0, 0, 0], 'f2.a'), pl([1, 0, 0], [12, 0, 0], 'f2.b')] }, along: true } },
  { match: { a: { edge: e([0, 0, 0], [10, 0, 0], ['f1.a']) }, b: { edge: e([0, 0, 0], [20, 0, 0], ['f2.a']) } }, fixed: pl([0, 0, 2], [0, 0, 5]) },
  { match: { a: { edge: e([0, 0, 0], [10, 0, 0], ['f1.a']) }, b: { edge: e([0, 0, 0], [20, 0, 0], ['f2.a']) } }, fixed: { g: { type: 'plane', n: [0, 0, 1], o: [1, 2, 3] } } },
  { match: { a: { edge: e([0, 0, 0], [10, 0, 0], ['f1.a']) }, b: { edge: e([0, 0, 0], [20, 0, 0], ['f2.a']) } }, fixed: { g: { type: 'cylinder', n: [0, 0, 1] } } },
  { match: { a: { edge: e([0, 0, 0], [10, 0, 0], ['f1.a']) } } }, { match: null }, {}, { match: { b: { edge: e([0, 0, 0], [10, 0, 0], ['f1.a']) } } },
];
for (const f of msF) for (const own of [['f1'], ['f1', 'f3'], []]) C('matchScale', { f, own }, () => B.matchScale(f, MOCK, own));
const ids = ['f1', 'f2', 'f3'], types = [['f1', 'sketch'], ['f2', 'extrude'], ['f3', 'sketch']];
for (const r of [{ sketch: 'f1' }, { sketch: 'f2' }, { sketch: 'f9' }, {}, { sketch: 'f3', extra: 1 }, { sketch: null }]) C('readSketchTool', { r, ids }, () => H.readSketchTool(r, { ids: new Set(ids), types: new Map(types) }));
const stp = (o = {}) => ({ n: 1, dir: [0, 0, 1], d: 5, t: null, setback: 0, ...o });
for (const v of [[], [stp()], [stp(), stp({ n: 2, dir: [1, 0, 0], name: 'Left', skip: true })], [stp(), stp()], [stp({ n: 0 })], [stp({ n: 10000 })], [stp({ n: 1.5 })], [stp({ dir: [0, 0, 2] })], [stp({ dir: [0, 1] })], [stp({ dir: [0, 0, 'a'] })], [stp({ d: undefined })], [stp({ d: null, t: undefined })], [stp({ t: 2, setback: 3 })], [stp({ t: 0 })], [stp({ t: -1 })], [stp({ setback: -1 })], [stp({ setback: null })],
  [stp({ name: 'x'.repeat(100) })], [stp({ name: '' })], [stp({ name: 5 })], [stp({ skip: 1 })], [null], [5], [[]], [stp({ dir: [0.6, 0.8, 0] })], [stp({ dir: [0.6, 0.8, 1e-7] })], [stp({ d: 'x' })], [stp({ t: 1e7 })]]) C('readPanelSteps', { v }, () => H.readPanelSteps(v));
C('badRef', {}, () => H.badRef());
for (const [part, id] of [[{ savedViews: [{ id: 'v1', hide: {} }, { id: 'v2' }], exportSavedView: 'v2' }, undefined], [{ savedViews: [{ id: 'v1' }], exportSavedView: 'v2' }, undefined], [{ savedViews: [{ id: 'v1' }, { id: 'v2' }] }, 'v1'], [{ savedViews: [{ id: 'v1' }] }, null], [{ savedViews: [{ id: 'v1' }] }, 'zz'], [{}, undefined], [{ savedViews: [{ id: 1 }], exportSavedView: 1 }, undefined], [{ savedViews: [{}], exportSavedView: undefined }, undefined]])
  C('exportView', { part, id: id === undefined ? { $none: true } : id }, () => B.exportView(part, id));

// the answers (not the inputs) are written to 13 significant digits (the Rust test compares at 1e-9) to keep the file small
const short = (k, v) => (typeof v === 'number' && Number.isFinite(v) && !Number.isInteger(v) ? Number(v.toPrecision(13)) : v);
process.stdout.write(JSON.stringify({ fixtures, cases: cases.map((c) => ({ ...c, out: JSON.parse(JSON.stringify(c.out, short)) })) }));
rmSync(tmp, { recursive: true, force: true });

// Node oracle for part.js (0.17.0) readPart on the step types the Rust reader gained in FP22.37xx: pipe, toolgroove, formfill, the sheet
// steps (loft, roll, gusset, flat cut, projected cut), sketch3d, hardware, outlines, edgeprofile, braille, qrcode, shape, heal, moveface,
// splitface, offsetface, mergefaces, resizehole, tabslot, plainthread, reblend, pointpattern, addonfeature; and addFeature's starting values
// of every step type. Run: node tests/oracle_js/read_steps17_oracle.mjs <partcraft-0.17.0>/app > tests/data/read_steps17_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const P = await import(pathToFileURL(path.join(appDir, 'part.js')).href);
const HW = await import(pathToFileURL(path.join(appDir, 'hardware.js')).href);
const J = (x) => JSON.parse(JSON.stringify(x));   // undefined keys are dropped, as a saved file drops them

const sketch = (id, pts) => {
  const e = [];
  pts.forEach(([x, y], i) => e.push({ id: 'p' + i, type: 'point', x, y }));
  pts.slice(1).forEach((_, i) => e.push({ id: 'l' + (i + 1), type: 'line', p1: 'p' + i, p2: 'p' + (i + 1) }));
  return { id, type: 'sketch', name: id, plane: { kind: 'base', name: 'front' }, sketch: { seq: 99, entities: e, constraints: [] } };
};
const partOf = (features, extra = {}) => ({ format: 'partcraft', version: 2, name: 'R', units: 'mm', resolution: 32, seq: 100, rollback: null, ...extra, features });
const S1 = () => sketch('f1', [[0, 0], [100, 0], [100, 50], [0, 50], [0, 0]]);
const S2 = () => sketch('f2', [[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]]);
const E3 = () => ({ id: 'f3', type: 'extrude', name: 'E3', sketch: 'f1', op: 'add', end: 'blind', depth: 5, reverse: false });
// every case is a prefix of steps (named in `pres`, compared once on its own) and the step under test; the answer kept is that step
const cases = [], pres = {};
const preName = (pre) => { const k = pre.map((f) => f.id).join('+'); pres[k] = pres[k] || J(pre); return k; };
const run = (name, features, extra = {}, errName = null) => {
  const pre = features.slice(0, -1), stepF = J(features[features.length - 1]);
  const key = preName(pre);
  const raw = J(partOf(features, extra));
  try { const r = J(P.readPart(JSON.stringify(raw))); cases.push({ name, pre: key, step: stepF, extra: J(extra), ok: r.features[r.features.length - 1], seq: r.seq }); } catch (e) { cases.push({ name, pre: key, step: stepF, extra: J(extra), err: String(e.message), errName }); }
};
// one step after a sketch, an extrude and a plane
const PL = () => ({ id: 'f4', type: 'plane', name: 'Plane1', mode: 'offset', planes: [{ kind: 'base', name: 'top' }], d: 20, angle: 30, axis: null, points: [], face: null, edge: null, flip: false });
const base = () => [S1(), S2(), E3(), PL()];
const step = (name, f, errName = 'S', pre = base()) => run(name, [...pre, { id: 'f9', name: 'S', ...f }], {}, errName);
const F = (n = 'f3.flat:1', at) => ({ name: n, ...(at ? { at } : {}) });

// ---- addFeature's starting values, after a sketch
const START = 'sketch3d pointpattern addonfeature reblend braille outlines pipe toolgroove formfill split separate removebody offsetbody envelope cells web panels weld slidepocket boundaryfill sheetloft sheetroll sheetgusset sheetflatcut sheetprojcut plainthread heal shape moveface splitface offsetface mergefaces resizehole tabslot qrcode edgeprofile hardware boxlid cellgrid member generated'.split(' ');
const starts = [];
const nStart = new Set();
for (const type of START) {
  for (const props of type === 'shape' ? ['box', 'cylinder', 'cone', 'sphere', 'torus', 'tube', 'pyramid', 'wedge', 'ellipsoid', 'dome', 'nope'].map((kind) => ({ kind })) : type === 'hardware' ? [...HW.HARDWARE_KINDS, 'nope'].map((kind) => ({ kind })) : type === 'boxlid' ? [{}, { mode: 'opening' }] : [{}]) {
    const part = P.newPart('T');
    part.features.push(S1()); part.seq = 50;
    let f = null;
    try { f = P.addFeature(part, type, props); } catch (e) { starts.push({ name: 'starting values of ' + type, type, props, part: null, skip: String(e.message) }); continue; }
    const before = J(partOf([S1()], { seq: 50 }));
    const part2 = J(before); part2.rollback = null;
    const label = 'starting values of ' + type + ' ' + JSON.stringify(props);
    starts.push({ name: label, type, props, part: part2, feature: J(f), seq: part.seq });
    if (type !== 'hardware' || ['standoff', 'cablechain', 'nope'].includes(props.kind)) run('read ' + label, part.features, { seq: part.seq }, f.name);
  }
}
// with a Print clearance: a hole, a thread, a cable chain follow it
for (const [type, props] of [['hardware', { kind: 'cablechain' }], ['hardware', { kind: 'standoff' }]]) {
  const part = P.newPart('T'); part.features.push(S1()); part.seq = 50; part.printClearance = 0.25;
  const before = J(part);
  const f = P.addFeature(part, type, props);
  starts.push({ name: 'with a print clearance ' + type + ' ' + props.kind, type, props, part: before, feature: J(f), seq: part.seq });
}

// ---- outlines
step('outlines ok', { type: 'outlines', sketches: ['f1', 'f2'], op: 'add' });
step('outlines empty', { type: 'outlines', sketches: [], op: 'cut' });
step('outlines four', { type: 'outlines', sketches: ['f1', 'f2', 'f1', 'f2'], op: 'add' });
step('outlines not a sketch', { type: 'outlines', sketches: ['f1', 'f3'], op: 'add' });
step('outlines bad op', { type: 'outlines', sketches: ['f1'], op: 'zap' });
// ---- heal
step('heal ok', { type: 'heal', body: 'f3', loose: 0.01, sliver: 0.1, flip: false, close: true, join: 0.05, report: { looseRemoved: 2, welded: 5, junk: 1, flipped: 'x', volumeAfter: 12.5 } });
step('heal join absent', { type: 'heal', body: 'f3', loose: 0, sliver: 1e-9 });
step('heal bad body', { type: 'heal', body: '', loose: 0.01, sliver: 0.1 });
step('heal bad loose', { type: 'heal', body: 'x', loose: 0.9, sliver: 0.1 });
step('heal bad sliver', { type: 'heal', body: 'x', loose: 0.1, sliver: 0 });
step('heal bad join', { type: 'heal', body: 'x', loose: 0.1, sliver: 0.1, join: -1 });
step('heal report array', { type: 'heal', body: 'x', loose: 0.1, sliver: 0.1, report: [1] });
// ---- splitface
const sf = (tool, extra = {}) => ({ type: 'splitface', faces: [F()], tool, ...extra });
step('splitface base', sf({ kind: 'base', name: 'top' }));
step('splitface base bad', sf({ kind: 'base', name: 'back' }));
step('splitface ref', sf({ kind: 'ref', feature: 'f4' }));
step('splitface ref not a plane', sf({ kind: 'ref', feature: 'f3' }));
step('splitface face', sf({ kind: 'face', face: F('f3.flat:2', [1, 2, 3]) }));
step('splitface face bad', sf({ kind: 'face', face: { name: 'zz' } }));
step('splitface sketch', sf({ kind: 'sketch' }, { sketch: 'f2' }));
step('splitface sketch bad', sf({ kind: 'sketch' }, { sketch: 'f3' }));
step('splitface no tool', sf(undefined));
step('splitface bad face at', { type: 'splitface', faces: [F('f3.flat:1', [1, 2])], tool: { kind: 'base', name: 'top' } });
step('splitface unknown feature', { type: 'splitface', faces: [F('f77.flat:1')], tool: { kind: 'base', name: 'top' } });
// ---- offsetface, mergefaces
step('offsetface ok', { type: 'offsetface', faces: [F(), F('f3.flat:2', [0, 0, 1])], distance: -2.5 });
step('offsetface to plane', { type: 'offsetface', faces: [F()], distance: 0, to: { kind: 'ref', feature: 'f4' } });
step('offsetface to bad', { type: 'offsetface', faces: [F()], distance: 1, to: { kind: 'nope' } });
step('offsetface bad distance', { type: 'offsetface', faces: [F()], distance: 'x' });
step('mergefaces ok', { type: 'mergefaces', faces: [F()], all: true });
step('mergefaces bad all', { type: 'mergefaces', faces: [F()], all: 1 });
step('mergefaces none', { type: 'mergefaces', faces: [] });
// ---- resizehole, reblend
step('resizehole ok', { type: 'resizehole', faces: [F('f3.cyl:1', [1, 2, 3])], diameter: 8, moveU: 1.5, moveV: -2 });
step('resizehole defaults', { type: 'resizehole', faces: [F()] });
step('resizehole two faces', { type: 'resizehole', faces: [F(), F()], diameter: 8 });
step('resizehole bad', { type: 'resizehole', faces: [F()], diameter: -1 });
step('reblend ok', { type: 'reblend', faces: [F()], kind: 'fillet', size: 2 });
step('reblend empty kind', { type: 'reblend', faces: [], kind: '', size: 0 });
step('reblend bad kind', { type: 'reblend', faces: [F()], kind: 'round', size: 2 });
step('reblend bad size', { type: 'reblend', faces: [F()], kind: 'chamfer', size: 1e6 });
// ---- tabslot
const ts = (extra = {}) => ({ type: 'tabslot', faces: [F(), F('f3.flat:2')], layout: 'count', count: 3, spacing: 30, length: 0, margin: 5, gap: 0.1, relief: 0, ...extra });
step('tabslot ok', ts());
step('tabslot spacing', ts({ layout: 'spacing', count: undefined }));
step('tabslot finger', ts({ style: 'finger', count: 4 }));
step('tabslot finger one', ts({ style: 'finger', count: 1 }));
step('tabslot tab style kept off', ts({ style: 'tab' }));
step('tabslot bad style', ts({ style: 'box' }));
step('tabslot bad layout', ts({ layout: 'all' }));
step('tabslot count too big', ts({ count: 101 }));
step('tabslot one face', { ...ts(), faces: [F()] });
step('tabslot bad gap', ts({ gap: 200 }));
// ---- moveface
const mf = (extra = {}) => ({ type: 'moveface', faces: [F()], dir: 'normal', distance: 5, ...extra });
step('moveface ok', mf());
step('moveface default dir', mf({ dir: undefined }));
step('moveface axis', mf({ dir: 'z', distance: -3 }));
step('moveface edge dir', mf({ dir: { edge: { faces: ['f3.flat:1', 'f3.flat:2'], at: [0, 1, 2] } } }));
step('moveface edge bad', mf({ dir: { edge: { faces: ['f3.flat:1'] } } }));
step('moveface vec', mf({ dir: { v: [1, 2, 3] }, distance: 99 }));
step('moveface vec bad', mf({ dir: { v: [1, 2] } }));
step('moveface curved', mf({ curved: true }));
step('moveface turn axis', mf({ turn: { axis: 'x', angle: 30 }, curved: true }));
step('moveface turn edge through', mf({ turn: { axis: { edge: { faces: ['f3.flat:1', 'f3.flat:2'] } }, angle: -20, through: { kind: 'fixed', p: [1, 2, 3] } } }));
step('moveface turn bad angle', mf({ turn: { axis: 'x', angle: 90 } }));
step('moveface turn bad through', mf({ turn: { axis: 'x', angle: 10, through: { kind: 'zzz' } } }));
step('moveface copy', mf({ copy: true, x: 1, y: 2, z: 3, angle: 45, axis: 'face', dir: undefined, distance: undefined }));
step('moveface copy bad', mf({ copy: true, x: 1, y: 2, z: 3, angle: 45, axis: 'w' }));
step('moveface copy false', mf({ copy: false }));
step('moveface same face twice', mf({ faces: [F(), F()] }));
step('moveface bad distance', mf({ distance: 'far' }));
step('moveface bad dir', mf({ dir: 'up' }));
// ---- plainthread
const pt = (extra = {}) => ({ type: 'plainthread', side: 'outside', o: [0, 0, 0], d: [0, 1, 0], len: 10, r: 4, k: 0, core: 3, reach: 4.5, ...extra });
step('plainthread ok', pt());
step('plainthread inside', pt({ side: 'inside', reach: 5, core: undefined }));
step('plainthread cone', pt({ k: 0.1 }));
step('plainthread bad side', pt({ side: 'left' }));
step('plainthread bad radii', pt({ core: 5 }));
step('plainthread bad axis', pt({ d: [0, 0, 0] }));
step('plainthread end gone', pt({ k: -0.5, len: 10 }));
// ---- qrcode, braille
const qr = (extra = {}) => ({ type: 'qrcode', plane: { kind: 'base', name: 'top' }, at: [1, 2], angle: 10, text: 'hello', ecc: 'Q', size: 25, depth: 0.6, op: 'add', quiet: true, nozzle: 0.4, lines: 2, ...extra });
step('qrcode ok', qr());
step('qrcode bad ecc', qr({ ecc: 'X' }));
step('qrcode bad plane', qr({ plane: { kind: 'zzz' } }));
step('qrcode too long', qr({ text: 'x'.repeat(1001) }));
step('qrcode bad lines', qr({ lines: 11 }));
step('qrcode quiet not boolean', qr({ quiet: 1 }));
const br = (extra = {}) => ({ type: 'braille', plane: { kind: 'base', name: 'top' }, at: [0, 0], angle: 0, text: 'abc', dotDia: 1.5, dotHeight: 0.5, dotSpacing: 2.5, cellSpacing: 6, lineSpacing: 10, plate: true, margin: 3, plateHeight: 0.6, ...extra });
step('braille ok', br());
step('braille grade 1', br({ grade: '1' }));
step('braille grade 2', br({ grade: '2', cells: [[[1], [1, 2], [1, 4, 5]], [[3]]] }));
step('braille grade 2 bad cells', br({ grade: '2', cells: [[[2, 1]]] }));
step('braille brf', br({ grade: 'brf', page: 3, text: 'x'.repeat(600) }));
step('braille brf page 1', br({ grade: 'brf', page: 1 }));
step('braille brf bad page', br({ grade: 'brf', page: 0 }));
step('braille too long', br({ text: 'x'.repeat(501) }));
step('braille lines', br({ text: 'a\n'.repeat(21) }));
step('braille bad size', br({ dotDia: 50 }));
step('braille bad grade', br({ grade: '3' }));
step('braille bad plane', br({ plane: null }));
// ---- edgeprofile
const ep = (bit, extra = {}) => ({ type: 'edgeprofile', edges: [{ faces: ['f3.flat:1', 'f3.flat:2'], at: [1, 2, 3] }], bit, depth: 2, flip: true, ...extra });
for (const [k, sizes] of Object.entries({ roundover: { r: 6, s: 1 }, cove: { r: 5 }, ogee: { r1: 4, r2: 3, s: 0 }, romanogee: { r1: 4, r2: 4 }, bead: { r: 4, s: 2 }, rabbet: { w: 10, d: 6 }, chamfer: { a: 45, h: 6 }, vgroove: { a: 90, d: 4 } })) step('edgeprofile ' + k, ep({ kind: k, name: 'my\u0001 bit', id: 'x-1', shank: 8, ...sizes }));
step('edgeprofile bead no s', ep({ kind: 'bead', r: 4 }));
step('edgeprofile outward cove', ep({ kind: 'cove', r: 5 }, { outward: true }));
step('edgeprofile outward roundover', ep({ kind: 'roundover', r: 5, s: 0 }, { outward: true }));
step('edgeprofile outward false', ep({ kind: 'cove', r: 5 }, { outward: false }));
step('edgeprofile bad angle', ep({ kind: 'chamfer', a: 90, h: 6 }));
step('edgeprofile bad kind', ep({ kind: 'saw' }));
step('edgeprofile bad id', ep({ kind: 'cove', r: 5, id: 'a b' }));
step('edgeprofile no bit', ep(undefined));
step('edgeprofile bad edge', { ...ep({ kind: 'cove', r: 5 }), edges: [{ faces: ['f3.flat:1'] }] });
step('edgeprofile bad depth', ep({ kind: 'cove', r: 5 }, { depth: -1 }));
// ---- shape
const sh = (kind, extra = {}) => ({ type: 'shape', plane: { kind: 'base', name: 'top' }, at: [1, 2], angle: 5, op: 'add', reverse: false, ...P.addFeature(P.newPart('x'), 'shape', { kind }), ...extra });
const shape = (name, kind, extra = {}) => {
  const f = J(sh(kind, extra)); delete f.id; delete f.name;
  for (const [k, v] of Object.entries(extra)) if (v === undefined) delete f[k];
  step(name, f);
};
for (const k of ['box', 'cylinder', 'cone', 'sphere', 'torus', 'tube', 'pyramid', 'wedge', 'ellipsoid', 'dome']) shape('shape ' + k, k);
shape('shape box frame', 'box', { frame: true, bar: 2, radius: 1, openX: true, footFlare: 1, topFlare: 2, footFlareKind: 'chamfer', topFlareHeight: 1 });
shape('shape box centred false', 'box', { centred: false, reverse: true });
shape('shape box bad size', 'box', { length: 0 });
shape('shape box bad bar', 'box', { frame: 'yes' });
shape('shape cylinder slice', 'cylinder', { sweep: 90, start: 10 });
shape('shape cylinder bad sweep', 'cylinder', { sweep: 400 });
shape('shape cone flat', 'cone', { diameter: 0, diameter2: 0 });
shape('shape cone sharp', 'cone', { diameter2: 0 });
shape('shape torus tube bigger', 'torus', { diameter2: 40 });
shape('shape torus options', 'torus', { sweep: 180, tubeSweep: 90, tubeStart: 5, wall: 1 });
shape('shape tube square', 'tube', { outer: 'square', across: 20, inner: 'round', bore: 10, corner: 2 });
shape('shape tube oval', 'tube', { outer: 'ellipse', length: 30, width: 20, inner: 'none' });
shape('shape tube oval missing', 'tube', { outer: 'slot' });
shape('shape tube poly', 'tube', { outer: 'poly', sides: 7, across: 20, inner: 'poly', boreSides: 5, bore: 8, roundEnds: true });
shape('shape tube sides bad', 'tube', { sides: 2 });
shape('shape tube inner missing bore', 'tube', { inner: 'square' });
shape('shape tube bad outer', 'tube', { outer: 'star' });
shape('shape pyramid rect', 'pyramid', { base: 'rect' });
shape('shape pyramid bad base', 'pyramid', { base: 'star' });
shape('shape dome ellipsoid', 'dome', { form: 'ellipsoid' });
shape('shape dome bad form', 'dome', { form: 'cube' });
shape('shape bad kind', 'box', { kind: 'blob' });
shape('shape bad op', 'box', { op: 'xor' });
shape('shape bad at', 'box', { at: [1] });
shape('shape bad angle', 'box', { angle: 1e6 });
step('shape bad plane', { ...J(sh('box')), plane: { kind: 'face', feature: 'zz' } });
// ---- point pattern
const pp = (extra = {}) => ({ type: 'pointpattern', seeds: ['f3'], sketch: 'f2', centers: true, ...extra });
step('pointpattern ok', pp());
step('pointpattern no sketch', pp({ sketch: null }));
step('pointpattern skip moved values', pp({ skip: [3, 1, 2, 2], moved: { 2: [1, 0, 0], 1: [0, 0, 0], 3: [0, 0, 2] }, values: { 2: { 'f3.depth': 4, 'f3.d': ' =w ', bad: 1, 'f3.x': '' }, 0: { 'f3.depth': 1 }, 5: {} } }));
step('pointpattern skip bad', pp({ skip: [0] }));
step('pointpattern skip empty', pp({ skip: [] }));
step('pointpattern moved bad', pp({ moved: { x: [1, 2, 3] } }));
step('pointpattern moved bad offset', pp({ moved: { 1: [1, 2] } }));
step('pointpattern values nothing', pp({ values: { 1: { 'f3.depth': '' } } }));
step('pointpattern seed gone', pp({ seeds: ['f77'] }));
step('pointpattern sketch gone', pp({ sketch: 'f77' }));
// ---- addon feature
const af = (extra = {}) => ({ type: 'addonfeature', addon: 'my.addon', kind: 'thing', v: 2, label: ' <My> thing ', addonName: '', by: '1.2.3', inputs: { w: 5, on: true, t: 'x', refs: [{ name: 'f3.flat:1', at: [1, 2, 3] }] }, ...extra });
step('addonfeature ok', af());
step('addonfeature bad id', af({ addon: 'X' }));
step('addonfeature bad kind', af({ kind: '-a' }));
step('addonfeature bad v', af({ v: 0 }));
step('addonfeature inputs bad key', af({ inputs: { '1a': 1 } }));
step('addonfeature inputs bad value', af({ inputs: { a: null } }));
step('addonfeature inputs missing', af({ inputs: undefined }));
step('addonfeature sketch', af({ sketch: 'f2', stamp: 'ab.12', refs: 'zz.9', fail: ' it <broke> ' }));
step('addonfeature sketch bad', af({ sketch: 'f3' }));
step('addonfeature out', af({ out: { tools: [{ op: 'add', solid: { type: 'box', min: [0, 0, 0], max: [1, 2, 3] } }, { op: 'cut', solid: { type: 'cylinder', at: [0, 0, 0], r: 1, h: 2 } }, { op: 'intersect', solid: { type: 'prism', loops: [[[0, 0], [1, 0], [1, 1]]], from: 3, to: 1 } }, { op: 'add', solid: { type: 'mesh', positions: [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1], indices: [0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3] } }] } }));
step('addonfeature out bad box', af({ out: { tools: [{ op: 'add', solid: { type: 'box', min: [0, 0, 0], max: [0, 2, 3] } }] } }));
step('addonfeature out bad op', af({ out: { tools: [{ op: 'new', solid: { type: 'box', min: [0, 0, 0], max: [1, 2, 3] } }] } }));
step('addonfeature out empty', af({ out: { tools: [] } }));
step('addonfeature out bad mesh', af({ out: { tools: [{ op: 'add', solid: { type: 'mesh', positions: [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1], indices: [0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 9] } }] } }));
step('addonfeature script', { type: 'addonfeature', addon: 'cadcraft.script', kind: 'script', v: 1, label: 'Script', addonName: 'Scripts', by: '0', inputs: {}, script: { lang: 'lua', text: 'x', op: 'cut' }, fail: { code: 'E1', line: 3, message: 'no' } });
step('addonfeature script bad', { type: 'addonfeature', addon: 'cadcraft.script', kind: 'script', v: 1, inputs: {}, script: { lang: 'ruby', text: 'x', op: 'cut' } });
// ---- sketch3d
const s3 = { points: [{ id: 'P1', x: 0, y: 0, z: 0 }, { id: 'P2', x: 10, y: 0, z: 5, bind: { kind: 'origin' } }, { id: 'P3', x: 0, y: 10, z: 5, bind: { kind: 'ref', feature: 'f3' } }], lines: [{ id: 'L1', a: 'P1', b: 'P2' }, { id: 'L2', a: 'P2', b: 'P3', construction: true }], constraints: [] };
step('sketch3d ok', { type: 'sketch3d', sketch3d: s3 });
step('sketch3d empty', { type: 'sketch3d', sketch3d: { points: [], lines: [], constraints: [] } });
step('sketch3d bad', { type: 'sketch3d', sketch3d: { points: [{ id: 'P1', x: 0, y: 0 }], lines: [], constraints: [] } });
step('sketch3d line to nothing', { type: 'sketch3d', sketch3d: { ...s3, lines: [{ id: 'L1', a: 'P1', b: 'P9' }] } });
step('sketch3d missing', { type: 'sketch3d' });
// ---- pipe, toolgroove
const pth = [{ sketch: 'f1', line: 'l1' }];
step('pipe ok', { type: 'pipe', path: pth, op: 'add', d: 10, wall: 1, bend: 20, capped: true });
step('pipe defaults', { type: 'pipe', path: pth, op: 'cut', d: 10 });
step('pipe bad d', { type: 'pipe', path: pth, op: 'add', d: 0 });
step('pipe bad op', { type: 'pipe', path: pth, op: 'xor', d: 4 });
step('pipe bad path', { type: 'pipe', path: 'x', op: 'add', d: 4 });
step('pipe bad wall', { type: 'pipe', path: pth, op: 'add', d: 4, wall: -1 });
step('toolgroove ok', { type: 'toolgroove', tool: { kind: 'bull', d: 10, cornerR: 2, name: 'my\u0002 tool' }, path: pth, depth: 1, shank: 30, op: 'cut' });
step('toolgroove defaults', { type: 'toolgroove', tool: { kind: 'flat', d: 6 }, op: 'add' });
step('toolgroove bull too round', { type: 'toolgroove', tool: { kind: 'bull', d: 10, cornerR: 6 }, path: pth, op: 'cut' });
step('toolgroove bad tool', { type: 'toolgroove', tool: { kind: 'saw', d: 10 }, path: pth, op: 'cut' });
step('toolgroove moves', { type: 'toolgroove', tool: { kind: 'ball', d: 3 }, path: [], op: 'cut', moves: [{ k: 'line', a: [0, 0, 0], b: [1, 1, 1] }, { k: 'arc', a: [0, 0, 0], b: [1, 1, 1], c: [0, 1], sweep: 90 }], frame: { o: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1] } });
step('toolgroove moves bad', { type: 'toolgroove', tool: { kind: 'ball', d: 3 }, path: [], op: 'cut', moves: [{ k: 'arc', a: [0, 0, 0], b: [1, 1, 1] }] });
step('toolgroove frame bad', { type: 'toolgroove', tool: { kind: 'ball', d: 3 }, path: [], op: 'cut', moves: [{ k: 'line', a: [0, 0, 0], b: [1, 1, 1] }], frame: { o: [0, 0, 0] } });
step('toolgroove bad depth', { type: 'toolgroove', tool: { kind: 'ball', d: 3 }, path: [], op: 'cut', depth: 'deep' });
// ---- formfill
const cage = P.addFeature(P.newPart('x'), 'formfill', {}).cage;
const ffill = (extra = {}) => ({ type: 'formfill', cage, hold: [[0, 0], [1, 0.5], [2, 1]], sides: 4, mode: 'replace', level: 1, rim: [{ faces: ['f3.flat:1', 'f3.flat:2'], at: [1, 2, 3] }], ...extra });
step('formfill rim', ffill());
step('formfill on', ffill({ rim: undefined, on: { name: 'f3.flat:1', at: [1, 2, 3] }, inner: { name: 'f3.flat:2', at: [0, 0, 0] }, want: { dir: [0, 0, 1], key: 'k' }, fids: [4, 3, 2, 1] }));
step('formfill sheet', ffill({ rim: undefined, sheet: 'f3' }));
step('formfill follow', ffill({ rim: undefined, on: { name: 'f3.flat:1', at: [1, 2, 3] }, follow: 'face', start: cage.verts, sig: [1, 2, 3] }));
step('formfill follow without on', ffill({ follow: 'face', start: cage.verts, sig: [1] }));
step('formfill bad hold', ffill({ hold: [[0, 0], [0, 1], [2, 1]] }));
step('formfill hold short', ffill({ hold: [[0, 0], [1, 1]] }));
step('formfill bad sides', ffill({ sides: 9 }));
step('formfill bad mode', ffill({ mode: 'x' }));
step('formfill bad cage', ffill({ cage: { format: 'nope' } }));
step('formfill no rim', ffill({ rim: undefined }));
step('formfill bad want', ffill({ want: { dir: [0, 1] } }));
step('formfill bad fids', ffill({ fids: [1, 1, 2, 3] }));
step('form fids', { type: 'form', cage, op: 'new', level: null, fids: [3, 2, 1, 0] });
step('form fids bad', { type: 'form', cage, op: 'new', level: null, fids: [3, 2, 1] });
// ---- sheet steps
const sb = { id: 'f5', type: 'sheetbase', name: 'Base', sketch: 'f1', t: 1, r: 1, k: 0.44, depth: 5, reverse: false };
const sheetStep = (name, f, errName = 'S') => run(name, [S1(), S2(), sb, { id: 'f9', name: 'S', ...f }], {}, errName);
for (const type of ['sheetloft', 'sheetroll', 'sheetgusset', 'sheetflatcut', 'sheetprojcut']) {
  const part = P.newPart('T'); part.features.push(S1(), S2(), sb); part.seq = 50;
  const f = P.addFeature(part, type, {});
  sheetStep('sheet starting values ' + type, J(f), f.name);
}
sheetStep('sheetloft ok', { type: 'sheetloft', a: 'f1', b: 'f2', tol: 0.5, output: 'bends', reverse: true, flipB: false, t: 1, r: 1, k: 0.44, reliefWidth: 2 });
sheetStep('sheetloft same', { type: 'sheetloft', a: 'f1', b: 'f1', tol: 0.5, output: 'bends', t: 1, r: 1, k: 0.44, reliefWidth: 2 });
sheetStep('sheetloft bad output', { type: 'sheetloft', a: 'f1', b: 'f2', tol: 0.5, output: 'flat', t: 1, r: 1, k: 0.44, reliefWidth: 2 });
sheetStep('sheetloft bad t', { type: 'sheetloft', a: 'f1', b: 'f2', tol: 0.5, output: 'bends', t: 0, r: 1, k: 0.44, reliefWidth: 2 });
const roll = { type: 'sheetroll', sketch: 'f1', axis: null, edge: null, angle: 90, reverse: false, flip: false, gap: 1, radius: 20, offsets: [0, 0], relief: 'rect', reliefWidth: 2, unroll: 'middle', unrollR: 50, unrollL: 100 };
sheetStep('sheetroll ok', roll);
sheetStep('sheetroll edge', { ...roll, edge: { faces: ['f5.flat:1', 'f5.flat:2'], at: [0, 0, 0] } });
sheetStep('sheetroll axis', { ...roll, axis: { kind: 'line', sketch: 'f1', line: 'l1' } });
sheetStep('sheetroll bad angle', { ...roll, angle: 9999 });
sheetStep('sheetroll bad relief', { ...roll, relief: 'round' });
sheetStep('sheetroll bad offsets', { ...roll, offsets: [1] });
sheetStep('sheetgusset ok', { type: 'sheetgusset', bend: { faces: ['f5.flat:1', 'f5.flat:2'], at: [0, 0, 0] }, style: 'flat', width: 6, reach: 8, count: 2, from: 10, spacing: 'even', flip: true });
sheetStep('sheetgusset bad style', { type: 'sheetgusset', bend: null, style: 'wavy', width: 6, reach: 8, count: 1, from: 10, spacing: 'even' });
sheetStep('sheetgusset bad count', { type: 'sheetgusset', bend: null, style: 'flat', width: 6, reach: 8, count: 0, from: 10, spacing: 'even' });
sheetStep('sheetflatcut ok', { type: 'sheetflatcut', sketch: 'f2', piece: 'piece-1' });
sheetStep('sheetflatcut bad piece', { type: 'sheetflatcut', sketch: 'f2', piece: 'x'.repeat(81) });
sheetStep('sheetprojcut ok', { type: 'sheetprojcut', sketch: 'f2', through: 'all', flip: true, tol: 0.01 });
sheetStep('sheetprojcut bad through', { type: 'sheetprojcut', sketch: 'f2', through: 'half', tol: 0.01 });
sheetStep('sheetprojcut bad tol', { type: 'sheetprojcut', sketch: 'f2', through: 'all', tol: 5 });
// ---- hardware: a few kinds' fields
{ const h = J(P.addFeature(P.newPart('x'), 'hardware', {})); delete h.id; delete h.name; step('hardware standoff', h); step('hardware bracket on a face', { ...h, kind: 'bracket', holeMode: 'clear', plane: { kind: 'face', feature: 'f3', name: 'f3.flat:1', at: [1, 2, 3] } }); }
step('hardware bad kind', { type: 'hardware', kind: 'rocket', op: 'add' });
step('hardware bad op', { type: 'hardware', kind: 'standoff', op: 'xor' });

console.log(JSON.stringify({ pres, cases, starts }));

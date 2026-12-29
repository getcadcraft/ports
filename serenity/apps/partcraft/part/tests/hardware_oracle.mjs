// The Node oracle for hardware.js (PartCraft 0.17.0): the refusals, geometry, read-outs, defaults, file reader and
// version tests of the kinds the Rust port covers. Writes tests/data/hardware_oracle.json, which tests/hardware_oracle.rs
// reads and compares at 1e-9 (relative).
//   node tests/hardware_oracle.mjs /path/to/js-apps/partcraft-0.17.0/app tests/data/hardware_oracle.json
// The language catalogs are the Rust crate's own, so the file reader's messages match cc_part::i18n::t at this tree
// (a key no catalog has answers with the key itself, in both).
import { readFileSync, writeFileSync } from 'node:fs';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node hardware_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
const json05 = JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8'));
const json014 = JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8'));
I18N.init({ locale: 'en', strings: { ...json014, ...json05 } });
const H = await import(new URL('hardware.js', appDir).href);
const P = await import(new URL('part.js', appDir).href);
const WM = await import(new URL('wallmount.js', appDir).href);
const SP = await import(new URL('slotpeg.js', appDir).href);
const DB = await import(new URL('drawerbox.js', appDir).href);
const AD = await import(new URL('adapter.js', appDir).href);

// JSON with the numbers JSON lacks spelled "$NaN", "$Inf", "$-Inf" (the Rust side spells its result the same way)
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
const encP = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');   // a patch: undefined deletes the key
const cases = [];
const add = (fn, input, out, extra = {}) => cases.push({ fn, input: enc(input), out: enc(out === undefined ? null : out), ...extra });
const tryit = (f) => { try { return f(); } catch (e) { return { error: e.message }; } };
const D = (kind) => H.HARDWARE_DEFAULTS.hardware(kind);
const KINDS = ['standoff', 'clip', 'hinge', 'knob', 'bracket', 'hook', 'bearing', 'spline', 'cableclip', 'magnetpocket', 'honeypanel', 'openbox', 'clamp', 'handle', 'plainbearing', 'tray', 'slotback', 'wallpeg', 'slotpeg', 'drawerbox', 'adapter'];

// ---- tables
add('screws', null, { names: H.SCREW_NAMES, screws: H.SCREWS, nuts: H.NUTS });
add('fields', null, Object.fromEntries(KINDS.map((k) => [k, H.hardwareFields(k)])));
add('fieldsOther', null, { bogus: H.hardwareFields('nonsense') });
for (const k of KINDS) add('defaults', k, D(k));
add('defaultsBogus', 'nonsense', D('nonsense'));

// ---- variants: every numeric field of a kind set to hostile values, one at a time, and the choices in combination
const grid = (spec) => Object.entries(spec).reduce((acc, [k, vs]) => acc.flatMap((a) => vs.map((v) => ({ ...a, [k]: v }))), [{}]);
const choices = {
  standoff: [...grid({ shape: ['hex', 'round'], holeMode: ['none', 'tap', 'clear', 'typed'], screw: ['M3', 'M5'] }), { flange: 14, fillet: 1.5, shape: 'round' }, { flange: 14, fillet: 1.5 }, { flange: 8 }, { stud: 3 }, { stud: 9 },
    ...grid({ ribs: [0, 2, 3, 4, 5], ribDraft: [0, 5, 70], flange: [0, 20] }), { size: 12, ribs: 4, ribT: 1.2, ribL: 9, flange: 20, ribAngle: 15 }, { depth: 20 }, { holeMode: 'typed', hole: 9 }, { fillet: 1, flange: 0, shape: 'round' },
    { shape: 'round', flange: 14, fillet: 1, flangeT: 11.5, height: 12 }, { shape: 'round', flange: 12, fillet: 3, size: 8 }, { flange: 14, flangeT: 13 }, { shape: 'round', size: 3, wall: 1.5, ribs: 6, ribT: 1.5, holeMode: 'none', ribH: 3 }, { ribs: 4, ribT: 1.5, wall: 1.2, size: 20 }, { ribs: 4, ribT: 1, ribH: 20, wall: 1.2 }, { ribs: 6, ribT: 3, wall: 3, size: 8, shape: 'round' }, { ribs: 6, ribT: 3, wall: 3, size: 8, shape: 'round', ribH: 11 }],
  clip: [...grid({ lead: [30, 85, 4, 60], ret: [90, 45, 20, 19], catch: [false, true], fillet: [0, 1], base: [0, 4] }), { hook: 5, length: 10 }, { tip: 3, thick: 2 }, { allow: 4 }, { tip: 2, thick: 2 }, { tip: 0.5, thick: 2, hook: 1 }, { tip: 1.99, thick: 2 }, { length: 0.001 }],
  hinge: [...grid({ mode: ['separate', 'inplace', 'clickon', 'living', 'other'], knuckles: [3, 5, 4, 15, 17], holes: [0, 2, 13] }), { mode: 'clickon', snap: 61 }, { mode: 'clickon', snap: 30, allow: 2 }, { mode: 'living', relief: 'flat' }, { mode: 'living', relief: 'x' },
    { mode: 'living', fold: 0.5 }, { mode: 'living', strip: 3 }, { mode: 'living', holes: 2 }, { mode: 'living', allow: 1 }, { clearance: 0 }, { mode: 'separate', clearance: 0 }, { holes: 3, screw: 'M3', thick: 1 }, { holes: 2, screw: 'M8' }, { holes: 2, screw: 'zzz' },
    { clearance: 0.05, nozzle: 0.4, layer: 0.2 }, { pin: 0.5, mode: 'clickon' }, { overhang: 80 }, { length: 200, mode: 'separate' }, { length: 3 }, { holes: 6, length: 40, screw: 'M3', width: 30, thick: 3 }, { holes: 1, screw: 'M3', width: 7, knuckle: 6 }, { holes: 2, screw: 'M3', width: 9, length: 60 }],
  knob: [...grid({ grip: ['round', 'fluted', 'lobed', 'pointer', 'x'], edge: ['none', 'chamfer', 'round'], shaft: ['round', 'd', 'hex'], setScrew: ['none', 'tap', 'typed'] }), { skirt: 30 }, { skirt: 10 }, { skirt: 30, skirtH: 12 }, { grip: 'fluted', flutes: 5 }, { grip: 'fluted', flutes: 12.5 },
    { grip: 'fluted', fluteD: 5 }, { grip: 'lobed', lobes: 2 }, { grip: 'lobed', fluteD: 8 }, { grip: 'pointer', pointW: 12 }, { shaft: 'd', flat: 6 }, { shaft: 'd', flat: 2 }, { edge: 'round', edgeS: 6 }, { setScrew: 'typed', setD: 9 }, { setScrew: 'tap', screw: 'zz' }, { setScrew: 'tap', setH: 1 }, { boreDepth: 12 }, { bore: 18 }, { skirt: 30, grip: 'pointer', edge: 'chamfer', shaft: 'd', setScrew: 'tap' }],
  bracket: [...grid({ corner: [45, 90, 135, 60, 44, 136], holeShape: ['plain', 'countersunk', 'slot'], gusset: ['none', 'middle', 'edges'], rows: [1, 2, 3] }), { fillet: 3 }, { fillet: 30 }, { fillet: 2, gusset: 'middle' }, { holesA: 0, holesB: 0 }, { holesA: 6, holesB: 6 }, { holesA: 7 }, { holesA: 1.5 }, { pitch: 5 }, { pitch: 0.5 },
    { first: 1 }, { first: 60 }, { legA: 5 }, { legA: 3, thick: 5, corner: 45 }, { gussetT: 30, gusset: 'middle' }, { gussetT: 9, gusset: 'edges' }, { gusset: 'middle', gussetT: 4, holesA: 3, gussetSize: 1 }, { holeMode: 'typed', hole: 5 }, { holeMode: 'typed', hole: 30 }, { holeMode: 'bad' }, { width: 6 }, { rows: 2, width: 50, gusset: 'edges' }, { holeShape: 'countersunk', thick: 1 }, { holeShape: 'slot', slot: 30 }, { screw: 'M8', holeShape: 'countersunk' }, { gussetSize: 0.1 }],
  hook: [...grid({ hookShape: ['j', 'u'], holes: [1, 2, 3], holeMode: ['clear', 'typed'], lip: [0, 3, 40] }), { reach: 8 }, { bend: 1 }, { bend: 4, arm: 6, tip: 9 }, { tipH: 3 }, { tipH: 20, hookShape: 'u' }, { tipH: 12, hookShape: 'u' }, { opening: 50 }, { radius: 40 }, { armAt: 2 }, { armAt: 50 }, { plateH: 20 }, { plateH: 30, holes: 2, armAt: 4 }, { width: 8 }, { holeMode: 'typed', hole: 20 }, { thick: 1 }, { hookShape: 'u', tipH: 60 }, { hookShape: 'u', plateH: 80, tipH: 40 }, { holes: 2, hookShape: 'u', armAt: 30, plateH: 100, tipH: 20 }, { screw: 'q' }, { tip: 1, arm: 3, reach: 20, bend: 3 }, { hookShape: 'q' }, { hookShape: 'u', plateH: 60, tipH: 30, radius: 0 }, { hookShape: 'j', lip: 14, tipH: 20, tip: 4, bend: 8 }, { hookShape: 'u', plateH: 60, tipH: 16, bend: 8, armAt: 12, arm: 3, tip: 3, holes: 2 }, { hookShape: 'u', holes: 1, plateH: 70, armAt: 10, tipH: 24, bend: 8, reach: 30 }],
  bearing: [...grid({ race: ['closed', 'open', 'x'], balls: [0, 3, 5, 12, 40, 201, 2.5], ball: [0, 5, 20] }), { clearance: 0 }, { od: 8 }, { od: 6 }, { wall: 5 }, { width: 3 }, { width: 30, race: 'open' }, { chamfer: 9 }, { bore: 30, od: 31 }, { balls: 3, od: 100, bore: 10 }, { clearance: 3 }, { width: 5, wall: 0.5, race: 'open', ball: 6 }, { balls: 2 }, { race: 'open', width: 4, wall: 2.5, ball: 3 }, { race: 'open', width: 2, ball: 8, od: 60 }, { balls: 1 }, { wall: 0, width: 2, ball: 3 }],
  spline: [...grid({ piece: ['shaft', 'hub', 'both', 'z'], op: ['add', 'cut', 'new'], teeth: [4, 8, 40, 3, 41, 7.5] }), { toothW: 5 }, { toothW: 1 }, { toothH: 6 }, { entry: 3 }, { entry: 0.2 }, { hubOd: 12 }, { hubOd: 14.5 }, { wall: 4 }, { clearance: 0.4 }, { length: 2, entry: 2 }, { piece: 'hub', hubLen: 1 }, { root: 40, teeth: 40, toothH: 4 }],
  cableclip: [...grid({ baseStyle: ['screw', 'flat', 'z'], count: [1, 2, 6, 0, 7, 2.5], mouth: [0.7, 0.3, 0.95, 0.2, 1] }), { hole: 9, width: 8 }, { hole: 6, width: 8 }, { cable: 20, count: 3, gap: 0 }, { wall: 4, cable: 3 }],
  magnetpocket: [{}, { wellD: 4 }, { wellD: 8 }, { wellH: 0 }, { wellD: 7, wellH: 0 }, { cover: 1 }, { cover: -1 }, { magnetH: 0 }, { clearance: -0.1 }, { op: 'add' }, { magnetD: 10, magnetH: 2, wellD: 20 }, { wellD: 6.1 }, { wellD: 0, wellH: 1 }, { wall: 0 }],
  honeypanel: [...grid({ cellTurn: [0, 30, 45], skin: [0, 1, 6, 7], rim: [3, 40, 50] }), { cell: 200 }, { length: 10, width: 10 }, { cellWall: 0 }, { cell: 8, rim: 3, width: 14 }, { thick: 0.5, skin: 0.5 }],
  openbox: [{}, { radius: 0 }, { radius: 30 }, { radius: 100 }, { wall: 30 }, { wall: 29 }, { bottom: 40 }, { bottom: 39 }, { bottom: 0 }, { length: 10, width: 8, wall: 3 }, { boxShape: 'rect' }, { boxShape: 'x' }, { boxShape: 'round', boxD: 70, boxFlat: 50 }, { labelOn: true }, { gripOn: true }, { labelOn: true, boxShape: 'round' }, { length: 0 }],
  clamp: [...grid({ clampStyle: ['ring', 'strap', 'pclip', 'x'], pieces: [1, 2], pipe2: [0, 30], screws: [1, 2, 3, 4] }), ...grid({ clampStyle: ['ring'], slots: [true], pieces: [1, 2], pipe2: [0, 30], slotW: [1.2, 0.3, 9, 3], slotPitch: [4, 0.5, 20], slotDepth: [2, 0.5, 5], wall: [3, 4, 5, 1.2, 1] }),
    ...grid({ clampStyle: ['strap'], standoff: [true, false], standoffT: [10, 0.5, 300], cbore: [true, false], holeMode: ['clear', 'typed'], screws: [1, 3] }), ...grid({ clampStyle: ['pclip'], gap: [0, 2, 40], earLen: [12, 3], holeMode: ['clear', 'typed'], screws: [1, 2, 4], foot: [false, true], slots: [false, true] }),
    { screw: 'M2' }, { screw: 'M8' }, { screw: 'zz' }, { foot: true }, { foot: true, footScrew: 'M8' }, { foot: true, footScrew: 'M2' }, { foot: true, width: 6 }, { clearance: -1 }, { wall: 1 }, { gap: 0 }, { width: 5 }, { width: 5, screws: 3 }, { pipe: 0 }, { play: -1 }, { pieces: 3 }, { clampStyle: 'strap', thick: 1 }, { clampStyle: 'strap', width: 4 },
    { clampStyle: 'strap', earLen: 3 }, { clampStyle: 'strap', cbore: true, cboreD: 2 }, { clampStyle: 'strap', cbore: true, cboreDepth: 5, thick: 3 }, { clampStyle: 'strap', screw: 'M2', holeMode: 'clear' }, { clampStyle: 'strap', pipe2: -1 }, { clampStyle: 'pclip', thick: 0.5 }, { clampStyle: 'pclip', earLen: 3 }, { clampStyle: 'pclip', width: 6 }, { clampStyle: 'pclip', pipe2: 20 }, { clampStyle: 'pclip', cbore: true }],
  handle: [...grid({ mount: ['face', 'recess', 'z'], op: ['add', 'cut'] }), { clearance: 0.05 }, { pin: 1 }, { bar: 2, pin: 3 }, { bar: 8, gripLen: 10 }, { wall: 3, pin: 5, bar: 6 }, { notch: -1 }, { width: 0 }],
};
Object.assign(choices, {
  plainbearing: [{ bore: 10, od: 26, width: 8 }, { clearance: 0.05 }, { ridge: 0.2 }, { ridge: 5 }, { chamfer: 3 }, { od: 12 }, { wall: 5 }, { width: 2 }],
  tray: [{ trFor: 'x' }, { trFor: 'rim', trRim: { name: 'f1', at: [0, 0, 0] } }, { trFor: 'rim' }, { trL: 13 }, { trW: 0 }, { trL: 2.5 }, { trNotch: 'two' }, { trNotch: 'q' }, { trDiv: 0 }, { trShow: true }],
  slotback: [{ columns: 1, rows: 1 }, { columns: 13 }, { rows: 0 }, { rows: 3, columns: 3 }, { neckD: 9.5 }, { headD: 7 }, { travel: 2 }, { spacing: 5 }, { rows: 2, spacing: 12 }, { op: 'add' }, { clearance: 0 }, { wall: 5 }, { columns: 2.5 }],
  wallpeg: [{ count: 2 }, { count: 13 }, { count: 3, spacing: 15 }, { strip: true, count: 2, spacing: 11 }, { strip: 1 }, { screw: 'M9' }, { screw: 'M5' }, { screw: 'M2' }, { baseD: 5 }, { neckD: 9.5 }, { pocket: 1 }, { headD: 6 }, { op: 'cut' }, { wall: 3 }],
  slotpeg: [...grid({ front: ['peg', 'hook', 'none', 'x'], legs: [1, 2, 3], op: ['new', 'add'], flatSide: [true, false] }), { clearance: 0 }, { slotH: 4 }, { slotW: 2 }, { boardT: 40 }, { boardT: 0.5 }, { legT: 0.5 }, { catchH: 0.2 }, { catchH: 5 }, { legL: 2 }, { legT: 4 }, { allow: 0 }, { allow: 0.1 }, { allow: -1 }, { margin: 0.3 }, { flangeT: 0.3 }, { pegD: 1 }, { lipD: 4 }, { pegTilt: 40 }, { pegTilt: 20, flangeT: 1 }, { front: 'hook', arm: 1 }, { front: 'hook', width: 1 }, { front: 'hook', reach: 0 }, { allow: 1, legL: 6 }, { allow: 0.3, legL: 30, legT: 1 }],
  drawerbox: [...grid({ rails: ['under', 'sides', 'x'], frontStyle: ['flat', 'bevel', 'frame', 'x'], pull: ['none', 'knob', 'bar', 'bow', 'cup', 'notch', 'x'], overlap: [0, 2] }), { dbShow: 'x' }, { railW: 1 }, { railW: 11 }, { clearance: 0.01 }, { overlap: 21 }, { overlap: 0.1 }, { radius: 40 }, { radius: 1.9 }, { drStop: false }, { drFloor: 1 }, { drWall: 1, rails: 'sides' }, { railW: 10, rails: 'sides', height: 30 }, { railW: 10, width: 30 }, { frontT: 1, frontStyle: 'bevel', bevelW: 2 }, { frontStyle: 'frame', frameD: 5 }, { frontStyle: 'frame', frameW: 60 }, { pull: 'notch', notchW: 80 }, { pull: 'notch', notchD: 90 }, { pull: 'knob', knobD: 5 }, { pull: 'bar', pullClear: 3 }, { pull: 'bar', pullLen: 100 }, { pull: 'bow', pullClear: 40 }, { pull: 'cup', frontT: 3, cupDepth: 5 }, { pull: 'cup', cupW: 8 }, { pull: 'knob', pullZ: 20 }, { pull: 'knob', knobD: 40 }, { pull: 'bar', pullZ: -30 }, { width: 20 }, { length: 20 }, { pullZ: NaN }],
  adapter: [...grid({ adA: ['circle', 'rect', 'rounded', 'polygon'], adB: ['circle', 'rect', 'rounded', 'polygon'], adSizes: ['inside', 'outside'] }), { adASides: 2 }, { adA: 'polygon', adASides: 65 }, { adA: 'polygon', adB: 'polygon', adBSides: 6 }, { adA: 'polygon', adB: 'polygon', adBSides: 5, adTurn: 15 }, { adA: 'rect', adB: 'rect' }, { adA: 'rect', adB: 'rect', adTurn: 30 }, { adA: 'rounded', adARad: 30 }, { adB: 'rounded', adBRad: 3 }, { height: 0 }, { height: 0, adA: 'rect', adB: 'rect', adBLen: 40, adBWid: 40, adALen: 40, adAWid: 40 }, { height: 0, adACol: 0, adBCol: 0 }, { height: 5 }, { height: 200, adBDia: 5 }, { wall: 30 }, { wall: 25 }, { wall: 0.2 }, { adOffX: 30 }, { adOffX: 10, adOffY: -10, adTurn: 45 }, { adBCol: 0 }, { adACol: 0, adBCol: 0 }, { adA: 'circle', adB: 'circle', adBDia: 80 }, { adA: 'circle', adB: 'circle', adBDia: 80, adACol: 0, adBCol: 0, adSizes: 'outside' }, { adA: 'circle', adB: 'circle', adBDia: 20, adBCol: 0 }, { adB: 'rect', adBLen: 200, adBWid: 10, height: 10 }, { adTurn: 90 }, { adASides: 3.5 }],
});
const nums = (kind) => Object.keys(D(kind)).filter((k) => typeof D(kind)[k] === 'number');
const hostile = (v) => [...new Set([0, -1, 1e6])];
const base = (kind, patch = {}) => ({ ...D(kind), ...patch, ...(patch.kind ? {} : {}) });
function problemOf(f) { return tryit(() => H.hardwareProblem(f)); }
const factsFor = {
  standoff: [['standoffFacts', H.standoffFacts], ['holeDiameter', H.holeDiameter]],
  clip: [['clipFacts', H.clipFacts], ['clipGeometry', (f) => { const g = H.clipGeometry(f); return { xp: g.xp, x0: g.x0, peak: g.peak, s: g.s, zTop: [0, 0.3, 1].map((q) => g.zTop(q * f.length)) }; }]],
  hinge: [['hingeFacts', H.hingeFacts], ['livingFacts', H.livingFacts], ['clickonFacts', H.clickonFacts], ['hingeCheck', (f) => H.hingeCheck(f)], ['hingeCheck2', (f) => H.hingeCheck(f, { least: 0.5 })]],
  knob: [['knobFacts', H.knobFacts]],
  bracket: [['bracketHole', H.bracketHole], ['bracketGeometry', H.bracketGeometry], ['bracketFacts', H.bracketFacts], ['bracketRows', H.bracketRows], ['bracketGussetZ', H.bracketGussetZ]],
  hook: [['hookHole', H.hookHole], ['hookSegments', (f) => { const g = H.hookSegments(f); return { ...g, thick: [0, 0.3, 0.5, 1, -1, 2].map((q) => g.thickAt(q * g.S)) }; }],
    ['hookOutline16', (f) => { const o = H.hookOutline(f); return { pts: o.pts, lip: o.lip }; }], ['hookOutline5', (f) => { const o = H.hookOutline(f, 5); return { pts: o.pts, lip: o.lip }; }], ['hookHolePlaces', H.hookHolePlaces], ['hookFacts', H.hookFacts]],
  bearing: [['bearingGeometry', H.bearingGeometry], ['bearingFacts', H.bearingFacts]],
  spline: [['splineGeometry', H.splineGeometry], ['splineFacts', H.splineFacts]],
  cableclip: [['cableclipGeometry', H.cableclipGeometry], ['cableclipFacts', H.cableclipFacts]],
  magnetpocket: [['magnetGeometry', H.magnetGeometry], ['magnetFacts', H.magnetFacts]],
  honeypanel: [['honeyFacts7', (f) => H.honeyFacts(f, 7)], ['honeyFacts0', (f) => H.honeyFacts(f, 0)]],
  openbox: [['openboxGeometry', H.openboxGeometry], ['openboxFacts', H.openboxFacts]],
  clamp: [['clampFacts', H.clampFacts], ['clampGeometry', H.clampGeometry], ['clampSecond', H.clampSecond], ['strapGeometry', H.strapGeometry], ['pclipGeometry', H.pclipGeometry], ['slotPlaces', (f) => H.slotPlaces(f, (f.pipe + f.play) / 2, (f.pipe + f.play) / 2 + f.wall)]],
  handle: [['handleGeometry', H.handleGeometry], ['handleFacts', H.handleFacts]],
  slotback: [['slotGeometry', WM.slotGeometry]],
  wallpeg: [['wallPegGeometry', (f) => WM.wallPegGeometry(f, H.SCREWS)]],
  slotpeg: [['slotPegGeometry', SP.slotPegGeometry]],
  drawerbox: [['drawerGeometry', DB.drawerGeometry], ['pullPlace', (f) => DB.pullPlace(f)], ['knobShape', DB.knobShape]],
  adapter: [['adapterBuild16', (f) => { const b = AD.adapterBuild(f, 16); return { problem: b.problem ?? null, facts: b.facts ?? null, n: b.positions?.length ?? 0, ni: b.indices?.length ?? 0, sum: b.positions ? b.positions.reduce((a, x) => a + x, 0) : 0, sumAbs: b.positions ? b.positions.reduce((a, x, i) => a + Math.abs(x) * (1 + (i % 7)), 0) : 0, isum: b.indices ? b.indices.reduce((a, x, i) => a + x * (1 + (i % 5)), 0) : 0 }; }], ['adapterBuild64', (f) => { const b = AD.adapterBuild(f, 64); return { problem: b.problem ?? null, facts: b.facts ?? null, n: b.positions?.length ?? 0 }; }]],
};
const addK = (fn, kind, patch, del, out, extra = {}) => cases.push({ fn, kind, patch: encP(patch), del, out: enc(out === undefined ? null : out), ...extra });
const mk = (kind, patch, del) => { const f = { ...D(kind), ...patch }; for (const k of del || []) delete f[k]; return f; };
for (const kind of KINDS) {
  const seen = new Set();
  let nFacts = 0;
  const one = (patch, del, withFacts) => {
    const f = mk(kind, patch, del);
    const key = JSON.stringify(f);
    if (seen.has(key)) return; seen.add(key);
    const unported = kind === 'openbox' && (f.boxShape === 'round' || f.labelOn === true || f.gripOn === true);
    addK('problem', kind, patch, del, unported ? null : problemOf(f), { unported });
    if (withFacts && !unported) for (const [name, fn] of factsFor[kind] || []) addK(name, kind, patch, del, tryit(() => fn(f)));
  };
  one({}, [], true);
  (choices[kind] || []).forEach((patch, i) => one(patch, [], i < 10 || i % 17 === 0));
  for (const k of nums(kind)) for (const v of hostile(D(kind)[k])) one({ [k]: v }, [], false);
  for (const k of nums(kind).filter((_, i) => i % 3 === 0)) one({}, [k], false);
}
// the version of a missing/odd field: non-numbers
for (const kind of ['standoff', 'bracket', 'hook']) for (const v of [null, 'x', true]) addK('problem', kind, { wall: v }, [], problemOf(mk(kind, { wall: v })), { unported: false });
add('problemKind', { kind: 'bogus' }, problemOf({ kind: 'bogus', wall: 1, gap: 0 }));
add('problemKind', { kind: 'standoff', wall: 0, gap: 0 }, problemOf({ kind: 'standoff', wall: 0, gap: 0 }));
add('problemKind', { kind: 'standoff', wall: 1, gap: -1 }, problemOf({ kind: 'standoff', wall: 1, gap: -1 }));

// ---- small functions
for (const q of [0, -1, 0.01, 0.5, 0.9, 0.949, 0.95, 0.951, 0.999, 1, 1.5, 3, NaN]) add('taperFactor', q, H.taperFactor(q));
for (const [n, r, R, w] of [[8, 5, 6.5, 1.5], [4, 2, 5, 3], [40, 10, 12, 0.5], [6, 3, 3, 1], [8, 5, 4, 1.5], [8, 5, 6.5, 12], [12, 8, 9, 2]]) add('splineArea', [n, r, R, w], H.splineArea(n, r, R, w));
for (const [a, b] of [[0, 1], [1e-4, 1], [1.1e-4, 1], [0.99e-4, 1], [5, 5], [5, 5.0002], [5, 4.9998], [-1, 1]]) add('wallState', [a, b], H.wallState(a, b));
for (const kind of KINDS) {
  const f = D(kind);
  const ks = Object.keys(f).concat(['slotW', 'slotPitch', 'slotDepth', 'standoffT', 'cboreD', 'cboreDepth', 'earLen']);
  const shows = { knob: H.knobShows, bracket: H.bracketShows, hook: H.hookShows, spline: H.splineShows, cableclip: H.cableclipShows, clamp: H.clampShows, hinge: H.hingeShows, drawerbox: DB.drawerShows, slotpeg: SP.slotPegShows, adapter: H.adapterShows, tray: undefined }[kind];
  if (!shows) continue;
  const out = [];
  for (const patch of [{}, ...(choices[kind] || []).slice(0, 40)]) { const ff = { ...f, ...patch }; out.push([encP(patch), ks.map((k) => shows(ff, k))]); }
  add('shows_' + kind, kind, out, { keys: ks });
}
for (const [kind, ks] of [['clamp', ['slotW', 'standoffT', 'wall', 'gap', 'clearance', 'hole', 'cboreD', 'thick', 'earLen']]]) {
  const f = { ...D(kind), clampStyle: 'strap', standoff: true, cbore: true, holeMode: 'typed', slots: true };
  add('clampShowsKeys', [f, ks], ks.map((k) => H.clampShows(f, k)));
}

// ---- readHardware
const ids = new Set(['f1', 'f2']), types = new Map([['f1', 'plane'], ['f2', 'sketch']]);
const dc = { ids, types, goodName: P.goodName, nameFeatures: P.nameFeatures, readPlane: P.readPlane, readDir: P.readDir };
const readOf = (f) => tryit(() => { const g = { id: 'f9', type: 'hardware', name: 'Hw' }; H.readHardware(f, g, dc); return g; });
const reads = [];   // [kind, patch (over the defaults + id/type/name), delete keys] or a raw feature
const wireP = (patch = {}) => ({ id: 'f9', type: 'hardware', name: 'Hw', ...patch });
const R = (kind, patch = {}, del = []) => reads.push({ kind, patch, del });
for (const kind of KINDS) {
  R(kind);
  reads.push({ raw: { kind, plane: { kind: 'base', name: 'front' }, at: [1, 2], op: kind === 'magnetpocket' ? 'cut' : 'add' } });
  reads.push({ raw: { kind, plane: { kind: 'base', name: 'front' }, at: [1, 2], op: kind === 'magnetpocket' ? 'cut' : 'add', angle: null, reverse: 1 } });
  for (const k of nums(kind).slice(0, 6)) for (const v of [-1, 1e7, null]) R(kind, { [k]: v });
  for (const patch of (choices[kind] || []).slice(0, 10)) R(kind, patch);
}
const planes = [undefined, null, 5, { kind: 'ref', feature: 'f1' }, { kind: 'ref', feature: 'f2' }, { kind: 'ref', feature: 'nope' }, { kind: 'face', feature: 'f1', face: 'start' }, { kind: 'base', name: 'x' }, { kind: 'fixed', o: [0, 0, 0], n: [0, 0, 1] }];
for (const pl of planes) R('standoff', { plane: pl });
for (const at of [undefined, [1], [1, 'a'], [1e10, 0], 'xy', [0, 0, 0]]) R('standoff', { at });
for (const patch of [{ kind: 'nope' }, { kind: undefined }, { op: 'zap' }, { op: undefined }, { angle: 5000 }, { ribs: 5 }, { ribs: 2 }, { ribDraft: 40 }, { lead: 90 }, { allow: 101 }, { knuckles: 16 }, { holes: 13 }, { shape: 'rect' }, { holeMode: 'x' }, { mode: 'x' }, { relief: 'x' }, { screw: 'M9' }, { screw: 5 },
  { flutes: 61 }, { lobes: 9 }, { grip: 'q' }, { edge: 'q' }, { shaft: 'q' }, { setScrew: 'q' }, { corner: 10 }, { gussetSize: 2 }, { holesA: 7 }, { rows: 3 }, { holeShape: 'q' }, { gusset: 'q' }, { hookShape: 'q' }, { hookShape: 'u', plateH: 60, tipH: 30, radius: 0 }, { catch: 1 }, { balls: 201 }, { teeth: 3 }, { race: 'q' }, { piece: 'q' }, { count: 7 }, { mouth: 1 },
  { baseStyle: 'q' }, { pieces: 3 }, { mount: 'q' }, { foot: 1 }, { footScrew: 'M9' }, { cellTurn: 15 }, { fitting: 'x' }, { lid: 1 }, { frame: 99 }, { grille: 'x' }, { squares: 'x' }, { guard: 7 }, { tagSize: 'x' }, { tagShape: 'x' }, { spForm: 'x' }, { spBends: 61 }, { spArms: 1 }, { coverLayers: 0 },
  { corners: 1 }, { corners: true }, { pipe2: -1 }, { pipe2: 20 }, { screws: 4 }, { screws: 2 }, { clampStyle: 'q' }, { clampStyle: 'strap', cbore: 1 }, { clampStyle: 'strap', earLen: -1 }, { clampStyle: 'strap', standoff: true }, { clampStyle: 'strap', standoff: true, standoffT: 5 }, { clampStyle: 'strap', standoff: 'x' }, { clampStyle: 'strap', standoff: 5 },
  { clampStyle: 'pclip' }, { clampStyle: 'pclip', pipe2: 5 }, { clampStyle: 'pclip', slots: true }, { clampStyle: 'pclip', earLen: -1 }, { clampStyle: 'ring', slots: true }, { clampStyle: 'ring', slots: 1 }, { clampStyle: 'ring', slots: true, slotW: -1 }, { clampStyle: 'ring', slots: true, slotW: 2, slotPitch: 5, slotDepth: 1 },
  { followClearance: 1 }, { drive: 1 }, { driveFit: 'x' }, { beltForm: 'x' }, { beltTeeth: 1.5 }, { mateTeeth: 'x' }, { splines: 3 }, { toothForm: 'x' }, { groove: 'x' }, { centre: 'x' }, { collar: 'x' }, { boardHoles: 'x' }, { boardHoles: 'slot' }, { side: 'x' }, { zipStyle: 'x' }, { bevel: 10 }, { facing: 'x' }, { facePlane: 'x' }, { faceAxis: 'x' }, { wallAt: [1, 2], wallDir: null }, { wallAt: null }, { wallAt: [1, 2, 3] },
  { draft: 31 }, { sink: -1 }, { snap: -1 }, { fold: 400 }, { overhang: 90 }, { followClearance: true }, { proud: 5 }, { bumper: 'x' },
  { boxShape: 'round' }, { boxShape: 'x' }, { labelOn: true }, { labelOn: true, labelWall: 'x' }, { gripOn: true }, { gripOn: true, gripWall: 'x' }, { gripOn: 1 }, { boxD: -1 }, { labelW: 1e7 }, { cornerU: 3 }]) {
  R('standoff', patch);
  if (patch.clampStyle || patch.boxShape || patch.labelOn || patch.gripOn || patch.corners || patch.pipe2 || patch.screws) R(patch.clampStyle || patch.pipe2 || patch.screws ? 'clamp' : patch.corners ? 'magnetpocket' : 'openbox', patch);
}
R('magnetpocket', { corners: true, cornerU: 4, cornerV: 5 }); R('magnetpocket', { corners: true, cornerU: 0, cornerV: 5 }); R('openbox', { boxShape: 'round', labelOn: true, gripOn: true, labelW: 40, gripD: 3 });
// the kinds another module owns: the fields are checked, then the Rust says Unported (the JS answer is kept to compare the refusals)
const otherKinds = ['pulley', 'seatpad', 'cablechannel', 'cablechain', 'keyhole', 'cleat', 'boardpegs', 'boardjoiner', 'boardpanel', 'fanmount', 'nfcpocket', 'spring'];
const otherReads = [];
for (const k of otherKinds) {
  otherReads.push({ kind: k, plane: { kind: 'base', name: 'top' }, at: [0, 0], op: 'add' });
  otherReads.push({ kind: k, plane: { kind: 'base', name: 'top' }, at: [0, 0], op: 'add', width: -3 });
  otherReads.push({ kind: k, plane: { kind: 'base', name: 'top' }, at: [0, 0], op: 'add', screw: 'M9' });
  otherReads.push({ kind: k, plane: { kind: 'q' }, at: [0, 0], op: 'add' });
}
otherReads.push({ kind: 'boardpegs', plane: { kind: 'base', name: 'top' }, at: [0, 0], op: 'add', pegStyle: 'q' }, { kind: 'boardpegs', plane: { kind: 'base', name: 'top' }, at: [0, 0], op: 'add', pegStyle: 'slots', slotW: -1 },
  { kind: 'boardpanel', plane: { kind: 'base', name: 'top' }, at: [0, 0], op: 'add', boardHoles: 'slot', slotW: -1 }, { kind: 'boardjoiner', plane: { kind: 'base', name: 'top' }, at: [0, 0], op: 'add', joinFor: 'x' },
  { kind: 'seatpad', plane: { kind: 'base', name: 'top' }, at: [0, 0], op: 'add', bumper: 'x' }, { kind: 'seatpad', plane: { kind: 'base', name: 'top' }, at: [0, 0], op: 'add', shape: 'rect' }, { kind: 'pulley', plane: { kind: 'base', name: 'top' }, at: [0, 0], op: 'add', shaft: 'spline' },
  { kind: 'pulley', plane: { kind: 'base', name: 'top' }, at: [0, 0], op: 'add', groove: 'teeth', toothForm: 'curved', profile: 'zz' });
for (const r of reads) { const f = r.raw ? r.raw : wireP({ ...D(r.kind), kind: r.kind, ...r.patch }); for (const k of r.del || []) delete f[k]; cases.push({ fn: 'read', kind: r.kind, raw: r.raw ? enc(r.raw) : undefined, patch: encP(r.patch ?? {}), out: enc(readOf(f)) }); }
for (const f of otherReads) add('readOther', f, readOf(f));

// ---- deps and version tests
const depsOf = (f) => H.hardwareDeps(f, P.nameFeatures);
for (const f of [{ type: 'hardware', plane: { kind: 'base', name: 'top' } }, { type: 'hardware', plane: { kind: 'face', feature: 'f3', face: 'start' } }, { type: 'hardware', plane: { kind: 'face', feature: 'f3', face: 'named', name: 'f4.side:x' } }, { type: 'hardware' }, { type: 'gear', plane: { kind: 'face', feature: 'f3' } }, { type: 'hardware', plane: { kind: 'face', feature: 'f3', face: 'named', name: 'f3.top' } }]) add('deps', f, depsOf(f));
const feats = [{ type: 'hardware', kind: 'hinge', mode: 'living' }, { type: 'hardware', kind: 'hinge', mode: 'clickon' }, { type: 'hardware', kind: 'hinge', mode: 'inplace' }, { type: 'hardware', kind: 'bearing' }, { type: 'hardware', kind: 'spline' }, { type: 'hardware', kind: 'cableclip' }, { type: 'hardware', kind: 'openbox' }, { type: 'hardware', kind: 'openbox', boxShape: 'round' },
  { type: 'hardware', kind: 'openbox', labelOn: true }, { type: 'hardware', kind: 'openbox', gripOn: true }, { type: 'hardware', kind: 'clamp' }, { type: 'hardware', kind: 'handle' }, { type: 'hardware', kind: 'clamp', pipe2: 20 }, { type: 'hardware', kind: 'clamp', screws: 2 }, { type: 'hardware', kind: 'clamp', clampStyle: 'strap' }, { type: 'hardware', kind: 'clamp', clampStyle: 'strap', standoff: true },
  { type: 'hardware', kind: 'clamp', clampStyle: 'strap', screws: 3 }, { type: 'hardware', kind: 'clamp', clampStyle: 'pclip' }, { type: 'hardware', kind: 'clamp', slots: true }, { type: 'hardware', kind: 'magnetpocket', corners: true }, { type: 'hardware', kind: 'magnetpocket' }, { type: 'hardware', kind: 'seatpad' }, { type: 'hardware', kind: 'keyhole' }, { type: 'hardware', kind: 'fanmount' }, { type: 'hardware', kind: 'cablechain' }, { type: 'hardware', kind: 'cablechannel' },
  { type: 'hardware', kind: 'boardpanel', boardHoles: 'slot' }, { type: 'hardware', kind: 'boardpegs', pegStyle: 'slots' }, { type: 'hardware', kind: 'boardjoiner', joinFor: 'slots' }, { type: 'hole', corners: true }, { type: 'hole', nutThin: true }, { type: 'hole', nutSink: 2 }, { type: 'hole', nutSlot: 'x' }, { type: 'hole' }, { type: 'gear' }];
for (const f of feats) add('uses', f, Object.fromEntries(['usesHardware', 'usesCableParts', 'usesBearingSpline', 'usesHingeModes', 'usesHardware187', 'usesWallmount', 'usesSlotsBoxExtras', 'usesSeatpad', 'usesFanPlate', 'usesHardware459', 'usesCornersNutPipes', 'usesWallStrap', 'usesBandClip', 'usesClampPlateSlots'].map((n) => [n, H[n]({ features: [f] })])));
add('uses', null, Object.fromEntries(['usesHardware', 'usesBandClip'].map((n) => [n, H[n]({ features: [] })])));
for (const f of [{ pipe2: 1 }, { pieces: 2 }, { foot: true }, { standoff: true }, { slots: true }, { cbore: true }, {}, { pipe2: 0, pieces: 1 }, { foot: 1 }]) add('pclipStrays', f, H.pclipStrays(f));
for (const [ks, f] of [[[], {}], [['ribH'], { ribH: 0, height: 12 }], [['ribH'], { ribH: 5, height: 12 }], [['ribDraft'], { ribT: 2, ribH: 6, height: 12, ribDraft: 5 }], [['ribDraft'], { ribT: 2, ribH: 6, height: 12 }]]) { add('ribHeight', f, H.ribHeight(f)); add('ribTopT', f, H.ribTopT(f)); }
// 0.17 added these kinds to hardware.js; the Rust port does not cover them yet (listed in kindsNotPorted, not asserted)
const NOT_PORTED_KINDS = [];
add('consts', null, { CLAMP_LENGTHS: H.CLAMP_LENGTHS, RIB_COUNTS: H.RIB_COUNTS, STRAP_DEFAULTS: H.STRAP_DEFAULTS, SLOT_BORE_DEFAULTS: H.SLOT_BORE_DEFAULTS, kinds: H.HARDWARE_KINDS.filter((k) => !NOT_PORTED_KINDS.includes(k)), kindsNotPorted: H.HARDWARE_KINDS.filter((k) => NOT_PORTED_KINDS.includes(k)) });
writeFileSync(new URL(outArg, 'file://' + process.cwd() + '/').pathname, JSON.stringify({ n: cases.length, cases }));
console.log('cases', cases.length);

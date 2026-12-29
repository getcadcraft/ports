// Node oracle for elec-circuits.js (BimCraft 0.17.0): the circuit operations run through the real `op` on a small building with a panel,
// lights and sockets (built here in JavaScript on data/fp19f4_ops_base.ifc and saved as data/fp19b1_c_base.ifc), the state read after every step.
//   node tests/fp19b1_c_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { session, clean, attempt } from './fp19f4_lib.mjs';
const REL = process.argv[3], OUT = process.argv[2];
const s = await session(REL, fs.readFileSync(path.join(OUT, 'fp19f4_ops_base.ifc'), 'utf8'));
const E = await s.imp('elec-circuits.js'), RE = await s.imp('res-elec.js'), MW = await s.imp('model-walls.js'), ML = await s.imp('model-levels.js');
const dec = (b) => new TextDecoder().decode(b);
// ---- the building (not under test): one wall, a panel on it, lights and sockets
let lv, wall;
s.writer().run((w) => { lv = ML.readLevels(w)[0]; addWallIn(w); return null; });
function addWallIn(w) { MW.addWall(w, { storey: w.byGuid(lv.guid), a: [0, 0], b: [12000, 0] }); wall = MW.readWalls(w)[0].guid; }
const dev = (kind, x, o = {}) => ({ kind, level: lv.guid, wall: wall, at: [x, 0], side: 1, units: 'mm', ...o });
const setup = [dev('board', 1000, { tag: 'P1' }), dev('board.sub', 11000, { tag: 'P2' }), dev('luminaire', 3000, { at: [3000, 1500], tag: 'L1', load: 100 }), dev('luminaire', 4000, { at: [4000, 2500], tag: 'L2', load: 120 }),
  dev('luminaire', 6000, { at: [6000, 1500], tag: 'L3', load: 90 }), dev('luminaire', 8000, { at: [8000, 3500], tag: 'L4', load: 60, circuit: 'X' }), dev('socket.3ph', 9000, { tag: 'R1', load: 7000 }),
  dev('socket', 2000, { tag: 'R2', load: 1500, circuit: 'Y' }), dev('socket', 5000, { tag: 'R3', load: 2300, circuit: 'Y' }), dev('cooker', 7000, { tag: 'R4', load: 9000 })];
let r0 = attempt(() => RE.placeDevices(setup)(s.ctx)); if (r0.throws) throw new Error('setup: ' + r0.throws);
const D = () => s.writer().run((w) => RE.readDevices(w)) && null;
let devs; s.writer().run((w) => { devs = RE.readDevices(w); return null; });
const g = (tag) => devs.find((d) => d.tag === tag).guid;
fs.writeFileSync(path.join(OUT, 'fp19b1_c_base.ifc'), dec(s.ed.save()));
const t = (k, p) => 'T:' + k + (p ? ':' + JSON.stringify(p) : '');
const state = () => {
  const o = {};
  s.writer().run((w) => {
    const devices = RE.readDevices(w);
    o.circuits = clean(E.readCircuits(w, devices)); o.settings = clean(E.readElecSettings(w)); o.makeups = clean(E.readMakeups(w));
    o.labels = devices.map((d) => [d.tag, d.circuit]);
    const chk = E.checkCircuits(w, { t }); o.check = clean(chk);
    o.schedules = [devices.find((d) => d.tag === 'P1').guid, devices.find((d) => d.tag === 'P2').guid].map((p) => { const sc = E.panelSchedule(w, p, { t, check: chk }); return steps.length % 6 === 0 ? { sc: clean(sc), csv: E.scheduleCsv(sc) } : { sc: clean(sc) }; });
    return null;
  });
  return o;
};
const steps = [];
const step = (fn, args, make) => { const r = attempt(() => make(...args)(s.ctx)); steps.push({ fn, args: clean(args), ...r, state: state() }); return r; };
const guidNow = (n) => { let x; s.writer().run((w) => { x = E.readCircuits(w).find((c) => c.number === n)?.guid; return null; }); return x; };
step('setElecSettings', [{ ampacityText: '1.5, 14\n2.5, 20\n4, 27\n6, 34\n10, 46\n16, 61', maxDropPct: 4, ampacityName: ' Table ' }], (c) => E.setElecSettings(c));
step('setElecSettings', [{ maxDropPct: 0 }], (c) => E.setElecSettings(c));
step('setElecSettings', [{ ampacityText: 'junk' }], (c) => E.setElecSettings(c));
step('setElecSettings', [{ workDepth: 1000, workWidthMin: 800, tempC: 40, pf: 0.9, factor: 1.1, xMohmPerM: 0.1, sizes: 'awg', panelSpaces: false }], (c) => E.setElecSettings(c));
step('setElecSettings', [{ workDepth: 100 }], (c) => E.setElecSettings(c));
step('setElecSettings', [{ sizes: 'metric', panelSpaces: true, loadFactor: 0.8, ampacityName: '' }], (c) => E.setElecSettings(c));
const MK = [{ name: 'Std', phase: { count: 1, size: '2.5' }, neutral: { size: '2.5' }, earth: { size: '1.5' } }, { name: 'Three', kind: 'conduit', sets: 2, phase: { count: 3, size: '4', material: 'al' }, neutral: { size: '4', material: 'al' }, earth: { size: '2.5' } },
  { name: 'Awg', phase: { count: 2, size: '4/0 AWG' }, earth: 'none' }];
step('setMakeups', [MK, {}], (l, o) => E.setMakeups(l, o));
step('setMakeups', [[{ name: ' ' }]], (l) => E.setMakeups(l));
step('setMakeups', [[MK[0], MK[0]]], (l) => E.setMakeups(l));
step('setMakeups', [[{ name: 'X', phase: { count: 4, size: '2.5' } }]], (l) => E.setMakeups(l));
step('setMakeups', [[{ name: 'X', phase: { count: 1, size: 'abc' } }]], (l) => E.setMakeups(l));
step('setMakeups', [[{ name: 'X', sets: 21, phase: { count: 1, size: '2' } }]], (l) => E.setMakeups(l));
step('setMakeups', [[{ name: 'X', kind: 'pipe', phase: { count: 1, size: '2' } }]], (l) => E.setMakeups(l));
step('setMakeups', [[{ name: 'X', phase: { count: 1, size: '2.5', material: 'gold' } }]], (l) => E.setMakeups(l));
step('addCircuit', [{ panel: g('P1'), number: '1', name: 'Lights', devices: [g('L1'), g('L2'), g('L3')], poles: 1, breakerA: 10, size: '1.5', volts: 230, phase: 'a' }], (sp) => E.addCircuit(sp));
const C1 = guidNow('1');
step('addCircuit', [{ panel: g('P1'), devices: [g('R1')], poles: 3, breakerA: 32, size: '2.5' }], (sp) => E.addCircuit(sp));
const C2 = guidNow('2');
step('addCircuit', [{ panel: g('P1'), number: '1' }], (sp) => E.addCircuit(sp));
step('addCircuit', [{ panel: 'zzz' }], (sp) => E.addCircuit(sp));
step('addCircuit', [{ panel: g('L1') }], (sp) => E.addCircuit(sp));
step('addCircuit', [{ panel: g('P1'), devices: [g('P2')] }], (sp) => E.addCircuit(sp));
step('addCircuit', [{ panel: g('P1'), poles: 5 }], (sp) => E.addCircuit(sp));
step('addCircuit', [{ panel: g('P2'), number: 'A-7', name: '  Cooker  ', devices: [g('R4')], poles: 2, breakerA: 40, size: '6', material: 'al', lengthM: 35, phase: 'cbbx', standby: true, standbyKind: ' gen ' }], (sp) => E.addCircuit(sp));
const C3 = guidNow('A-7');
step('addCircuit', [{ panel: g('P2'), volts: -3 }], (sp) => E.addCircuit(sp));
step('addCircuit', [{ panel: g('P2'), size: '12x' }], (sp) => E.addCircuit(sp));
step('changeCircuit', [C1, { makeup: 'Std' }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C1, { size: '10' }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C2, { makeup: 'Three' }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C2, { makeup: 'Nope' }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C2, { makeup: 'Awg' }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C2, { poles: 1 }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C1, { poles: 3 }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C1, { makeup: '' }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C1, { neutralSize: '1.5', earthSize: '', earthMaterial: 'al', sets: 2 }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C1, { number: '9', name: ' Renamed ' }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C1, { number: '' }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C3, { number: '9' }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C3, { standby: false, standbyKind: '' }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C1, { lengthM: 40, breakerA: 100 }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C1, { lengthM: -1 }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C1, { breakerA: 99999 }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C1, { material: 'x' }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C1, { kind: 'pipe' }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C1, { phaseCount: 9 }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', [C1, { sets: 2.5 }], (gd, c) => E.changeCircuit(gd, c));
step('changeCircuit', ['nope', {}], (gd, c) => E.changeCircuit(gd, c));
step('setMakeup', [[C1, C3], 'Std'], (gs, n) => E.setMakeup(gs, n));
step('setMakeup', [[], 'Std'], (gs, n) => E.setMakeup(gs, n));
step('assignDevices', [C1, [g('R2')]], (c, d) => E.assignDevices(c, d));
step('assignDevices', [null, [g('L1')]], (c, d) => E.assignDevices(c, d));
step('assignDevices', ['nope', [g('L1')]], (c, d) => E.assignDevices(c, d));
step('assignDevices', [C1, [g('P1')]], (c, d) => E.assignDevices(c, d));
step('circuitsFromLabels', [g('P1')], (p) => E.circuitsFromLabels(p));
step('circuitsFromLabels', [g('P1')], (p) => E.circuitsFromLabels(p));
step('circuitsFromLabels', [g('L1')], (p) => E.circuitsFromLabels(p));
let prop = []; s.writer().run((w) => { prop = E.checkCircuits(w, { t }).proposals; return null; });
steps.push({ fn: 'proposals', args: [], out: clean(prop), state: null });
step('applySizes', [prop], (p) => E.applySizes(p));
step('setMakeups', [[MK[1]], { renames: {} }], (l, o) => E.setMakeups(l, o));
step('setMakeups', [[MK[1], { ...MK[0], name: 'Std2' }], { renames: { Std: 'Std2' } }], (l, o) => E.setMakeups(l, o));
step('setMakeups', [[{ name: 'X', phase: { count: 1, size: '2.5', material: 'constructor' } }]], (l) => E.setMakeups(l));
step('removeCircuits', [[C2]], (gs) => E.removeCircuits(gs));
step('removeCircuits', [['nope']], (gs) => E.removeCircuits(gs));
step('removeCircuits', [[C1, C1]], (gs) => E.removeCircuits(gs));
fs.writeFileSync(path.join(OUT, 'fp19b1_c_oracle.json'), JSON.stringify({ steps }));
console.log('steps', steps.length, 'bytes', JSON.stringify({ steps }).length);

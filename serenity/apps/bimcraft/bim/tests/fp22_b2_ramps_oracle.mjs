// Node oracle for ramp-rules.js and model-tabs.js (BimCraft 0.17.0). Writes data/fp22_b2_ramps_oracle.json:
//   node tests/fp22_b2_ramps_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
import { imp, run, save } from './fp22_b2_lib.mjs';
const R = await imp('ramp-rules.js'), T = await imp('model-tabs.js');
run('RULE_SETS', [], () => ({ sets: R.RULE_SETS, own: R.OWN_START, drive: R.DRIVE_START, kinds: R.KINDS, fields: R.RULE_FIELDS }));
for (const k of ['wheelchair', 'driveway', '', 'x', null, undefined, 5]) run('isKind', [k], R.isKind);
for (const id of ['us', 'intl', 'own', 'zzz', '', null, undefined, 'US']) run('ruleSetOf', [id], R.ruleSetOf);
const specs = [undefined, null, {}, { ruleSet: 'us' }, { ruleSet: 'intl' }, { ruleSet: 'own' }, { ruleSet: 'own', own: { slope: 10, width: 900, edge: '120', landing: null, flightRise: '', handrailRise: 'x', handrailLength: 5000 } }, { ruleSet: 'own', own: { slope: 'Infinity', width: 'NaN', landing: true } }, { ruleSet: 'own', own: { slope: [], flightRise: [5], landing: {}, edge: ' 7 ' } }, { ruleSet: 'zzz' }, { ruleSet: '' }];
for (const s of specs) run('rulesFor', [s], R.rulesFor);
for (const v of [R.rulesFor({}), R.rulesFor({ ruleSet: 'intl' }), { ...R.rulesFor({}), handrailLength: 3000 }]) for (const [rise, runL] of [[0, 0], [100, 1000], [152.4, 0], [152.5, 0], [150, 0], [150.0000000001, 0], [100, 3000], [100, 3000.0000000001], [100, 3001], [-5, 1e9]]) run('handrailsNeeded', [v, rise, runL], R.handrailsNeeded);
const piece = (kind, z0, z1, s0, s1) => ({ kind, z0, z1, s0, s1 });
const layouts = [null, undefined, { error: 'x' }, { curve: true }, { slope: 12, pieces: [] }, { slope: 11.9999999, pieces: [piece('flight', 0, 700, 0, 8400), piece('landing', 700, 700, 8400, 9900), piece('flight', 700, 1400, 9900, 18300)] },
  { slope: 11, pieces: [piece('flight', 0, 800, 0, 8800)] }, { slope: 12, pieces: [piece('landing', 0, 0, 0, 1000), piece('flight', 0, 100, 1000, 2200)] }, { slope: 12, pieces: [piece('flight', 0, 762, 0, 9144), piece('landing', 762, 762, 9144, 10668)] },
  { slope: 12, pieces: [piece('flight', 0, 762.5, 0, 9144), piece('landing', 762, 762, 9144, 10667.5)] }, { slope: 7.5, pieces: [piece('flight', 0, 500, 0, 3750)] }, { slope: 8, pieces: [] }, { slope: 7.9999999, pieces: [] }];
const cs = [{ kind: 'wheelchair', width: 1000 }, { kind: 'wheelchair', width: 999.4, ruleSet: 'intl' }, { kind: 'wheelchair', width: 914, ruleSet: 'us' }, { kind: 'wheelchair', width: 913.5 }, { kind: 'driveway', driveMax: 6 }, { kind: 'driveway' }, { kind: 'driveway', driveMax: 'x' }, { kind: 'driveway', driveMax: '10' }, {}, { kind: 'x', ruleSet: 'intl' }, { ruleSet: 'own', kind: 'wheelchair', width: 800, own: { width: 800, landing: 1000, slope: 15 } }, { kind: 'wheelchair' }];
for (const L of layouts) for (const c of cs) { run('rampChecks', [c, L, 500], R.rampChecks); run('failedChecks', [c, L, 500], R.failedChecks); run('rampVerdict', [c, L, 500], R.rampVerdict); }
// ---- model-tabs
for (const [n, taken, w] of [['House.ifc', [], undefined], ['House.ifc', ['House copy.ifc'], undefined], ['House copy.ifc', [], undefined], ['House copy 2.ifc', ['house copy.ifc', 'HOUSE COPY 2.IFC'], undefined], ['a.RVT', ['a copy.rvt'], 'copy'], ['fam.rfa', [], 'Kopie'], ['fam Kopie.rfa', ['fam Kopie.rfa'], 'Kopie'], ['noext', ['noext copy'], undefined], ['x copy 7', [], undefined], ['x copy', ['x copy', 'x copy 2', 'x copy 3'], undefined], ['.ifc', [], undefined], ['', [], undefined], ['a copy copy.ifc', [], undefined], ['a copy 2 copy 3.ifc', [], undefined], ['copy', [], undefined], [' copy', [], undefined], ['é.ifc', ['É copy.ifc'], undefined], ['a copy 0.ifc', [], undefined], ['a.ifc.ifc', [], undefined]]) run('copyName', [n, taken, w], T.copyName);
const tabsRun = (ops) => {
  const s = new T.TabSet(); const log = [];
  const view = () => ({ tabs: s.tabs.map((t) => ({ ...t, id: /^tab-/.test(t.id) ? 'NEW' : t.id })), front: s.frontId, size: s.size, full: s.full });
  for (const o of ops) {
    let r;
    if (o.op === 'add') { const t = s.add(o.arg); r = t ? { ...t, id: /^tab-/.test(t.id) ? 'NEW' : t.id } : null; }
    else if (o.op === 'rename') r = s.rename(o.id, o.name);
    else if (o.op === 'move') r = s.move(o.id, o.to);
    else if (o.op === 'remove') { const t = s.remove(o.id); r = t ? t.id : null; }
    else if (o.op === 'front') { s.frontId = o.id; r = s.front ? s.front.id : null; }
    else if (o.op === 'get') { const t = s.get(o.id); r = t ? t.id : null; }
    log.push({ r, state: view() });
  }
  return log;
};
const add = (id, name, from) => ({ op: 'add', arg: { id, name, from } });
run('TabSet', [[add('a', 'A'), add('b', 'B', 'a'), add('c', 'C'), { op: 'rename', id: 'b', name: '  New name  ' }, { op: 'rename', id: 'b', name: '   ' }, { op: 'rename', id: 'zz', name: 'x' }, { op: 'rename', id: 'a', name: 'n'.repeat(200) }, { op: 'move', id: 'c', to: 0 }, { op: 'move', id: 'c', to: 99 }, { op: 'move', id: 'a', to: -4 }, { op: 'move', id: 'a', to: 1 }, { op: 'move', id: 'zz', to: 1 },
  { op: 'front', id: 'b' }, { op: 'remove', id: 'a' }, { op: 'remove', id: 'b' }, { op: 'remove', id: 'zz' }, { op: 'get', id: 'c' }, { op: 'remove', id: 'c' }]], tabsRun);
run('TabSet', [[add('1', ''), add('2', ''), add('3', ''), add('4', ''), add('5', ''), add('6', ''), add('7', ''), { op: 'front', id: '6' }, { op: 'remove', id: '6' }, { op: 'front', id: '1' }, { op: 'remove', id: '1' }, add('', 'x'), add(null, 'y'), { op: 'add', arg: {} }, { op: 'add', arg: undefined }, { op: 'add' }]], tabsRun);
const rec = (id, order, tab = true, extra = {}) => ({ name: id, meta: tab ? { tab: { id, ...(order !== undefined ? { order } : {}) } } : {}, ...extra });
for (const [recs, saved] of [[[rec('a', 2), rec('b', 1), rec('c', 3)], {}], [[rec('a', 2), rec('b', 1), rec('c', 3)], { a: { order: 0 }, c: { order: 1.5 } }], [[rec('a', undefined), rec('b', 5, false), rec('c', 1), rec('d', undefined)], {}], [[rec('a', 1), rec('b', 1), rec('c', 1)], {}], [[], {}], [[rec('a', 3), { name: 'x' }, { meta: null, name: 'y' }, rec('b', 2)], { b: null }], [[rec('a', 3), rec('b', 2)], { a: { order: null }, b: { order: 9 } }], [[rec('a', -1), rec('b', 0), rec('c', Infinity), rec('d', 100)], {}], [[rec('a', 4), rec('b', 4)], { a: { order: 7 }, b: { order: 7 } }]]) run('recoveryOrder', [recs, saved], T.recoveryOrder);
const F = (name, size, lastModified) => ({ name, size, lastModified });
for (const [a, b] of [[F('a', 1, 5), F('a', 1, 5)], [F('a', 1, 5), F('b', 1, 5)], [F('a', 1, 5), F('a', 2, 5)], [F('a', 1, 5), F('a', 1, 6)], [F('a', 1, 0), F('a', 1, 0)], [F('a', 1, undefined), F('a', 1, undefined)], [null, F('a', 1, 5)], [F('a', 1, 5), null], [{}, {}], [F('a', 1, 5), { ...F('a', 1, 5) }], [F('a', '1', 5), F('a', 1, 5)]]) run('sameFile', [a, b], T.sameFile);
const lv = (guid, name, elevation) => ({ guid, name, elevation });
const vw = (id, name, body) => ({ id, name, body });
const sets = [[{ levels: [lv('g1', 'L1', 0), lv('g2', 'L2', 3000), lv('g3', 'L3', 6000)], views: [vw('v1', 'Plan', 'x'), vw('v2', 'Sec', 'y'), vw('v3', 'Old', 'z'), vw('v4', 'Gone', '')] },
  { levels: [lv('g1', 'L1', 0.4), lv('g2', 'Level 2', 3000), lv('g4', 'L4', 9000), lv('g3', 'L3', 6000.6)], views: [vw('v1', 'Plan', 'x2'), vw('v2', 'Section', 'y'), vw('v5', 'New', 'z'), vw('v6', 'Other', ''), vw('v7', 'Added', 'q')] }],
  [{ levels: [], views: [] }, { levels: [], views: [] }], [{ levels: [lv('g1', 'A', 1)], views: [vw('v1', 'A', 'b')] }, { levels: [], views: [] }], [{ levels: [], views: [] }, { levels: [lv('g1', 'A', 1)], views: [vw('v1', 'A', 'b')] }],
  [{ levels: [lv('g1', 'A', 1), lv('g1', 'B', 2)], views: [vw('v1', 'A', 'b'), vw('v1', 'A2', 'b2')] }, { levels: [lv('g1', 'B', 2)], views: [vw('v1', 'A2', 'b2')] }], [{ levels: [lv('g1', 'A', 0)], views: [vw('a', 'A', 'same'), vw('b', 'B', 'same')] }, { levels: [lv('g1', 'A', 0.5)], views: [vw('c', 'C', 'same'), vw('d', 'D', 'same')] }]];
for (const [a, b] of sets) run('compareTables', [a, b], T.compareTables);
save('fp22_b2_ramps_oracle.json');

// The Node oracle for the helpers of cam-paths.js (PartCraft 0.17.0) the operations stand on: safeLink, insideAlong, lifted,
// endZ, offsetTree, rasterPasses, hasDetail, detailOf, clampFloor, pinHoleList, drillList, drilledHoles. The module is copied
// to the OS temp directory with imports made absolute and the private names exported; the JS is unchanged. Model queries are
// plain mocks (arithmetic, so both sides compute the same); everything the Rust side needs is in each case's input.
// Writes tests/data/cam_ops_oracle.json, read by tests/cam_ops_oracle.rs.
//   node tests/cam_ops_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_ops_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_ops_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
const dir = mkdtempSync(join(tmpdir(), 'co-'));
const srcText = readFileSync(new URL('cam-paths.js', appDir), 'utf8').replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`) + '\nexport { safeLink, insideAlong, lifted, endZ, rasterPasses, hasDetail, detailOf, pinHoleList, drillList, drilledHoles };\n';
const file = join(dir, 'cam-paths-copy.mjs');
writeFileSync(file, srcText);
const C = await import('file://' + file);
const O = await import(new URL('cam-offset.js', appDir).href);
const CF = await import(new URL('cam-fixtures.js', appDir).href);
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.message }; } cases.push({ fn, input: enc(input), out: enc(out) }); };

const rect = (x0, y0, x1, y1, ccw = true) => { const p = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]; if (!ccw) p.reverse(); return p.map((a, i) => O.line(a, p[(i + 1) % 4])); };
const regions = {
  plate: [rect(0, 0, 60, 40)],
  holed: [rect(0, 0, 60, 40), rect(20, 12, 40, 28, false)],
  twin: [rect(0, 0, 25, 30), rect(35, 0, 60, 30)],
  disc: [[O.circle([30, 20], 18)]],
  ring: [[O.circle([30, 20], 18)], [O.circle([30, 20], 8, false)]],
  island: [rect(0, 0, 80, 60), rect(10, 10, 30, 30, false), rect(45, 15, 70, 45, false), rect(52, 22, 62, 38)],
};
run('regions', {}, () => regions);
// safeLink / insideAlong
for (const [rn, a, b, dmin, grow] of [['plate', [5, 5], [55, 5], 2, false], ['plate', [5, 5], [55, 5], 6, false], ['plate', [5, 20], [55, 20], 2, false], ['holed', [5, 20], [55, 20], 2, false], ['holed', [5, 5], [55, 35], 1, false], ['holed', [10, 5], [10, 35], 1, true], ['disc', [15, 20], [45, 20], 3, false], ['plate', [-5, 5], [5, 5], 1, false], ['plate', [3, 3], [3, 3], 2, false], ['plate', [3, 3], [3, 3], 4, false], ['plate', [-10, -10], [-3, -3], 1, true]]) {
  run('safeLink', { rn, a, b, dmin, grow }, () => (grow ? C.safeLink(a, b, regions[rn], dmin, true) : C.safeLink(a, b, regions[rn], dmin)));
  run('insideAlong', { rn, a, b }, () => C.insideAlong(a, b, regions[rn]));
}
// lifted / endZ
for (const clampZ of [undefined, 12, 3]) { run('lifted', { clampZ, z: 8 }, () => C.lifted({ clampZ }, 8)); run('endZ', { clampZ, top: 10, clearance: 2 }, () => C.endZ({ clampZ, model: { stock: { max: [0, 0, 10] } } }, { clearance: 2 })); }
// offsetTree
for (const [rn, d0, s] of [['plate', 3, 3], ['plate', 3, 8], ['holed', 2, 2], ['holed', 5, 1.5], ['twin', 2, 2], ['disc', 1, 2.5], ['ring', 1, 1], ['island', 2, 3], ['island', 1, 5], ['plate', 25, 2], ['disc', 0.5, 20]]) run('offsetTree', { rn, d0, s }, () => C.offsetTree(regions[rn], d0, s));
// rasterPasses
for (const [rn, d0, step, angle] of [['plate', 2, 4, 0], ['plate', 2, 4, 90], ['holed', 2, 3, 30], ['twin', 3, 5, 0], ['disc', 2, 4, 45], ['island', 2, 6, 0], ['island', 2, 6, 120]]) run('rasterPasses', { rn, d0, step, angle }, () => { const ctx = { op: { params: { angle } }, info: {} }; const r = C.rasterPasses(regions[rn], d0, step, ctx); return { core: r.core, runs: r.runs, passes: ctx.info.passes }; });
// detail operations
const mainParams = { clearance: 5, retract: 2, feedHeight: 1, stepdown: 3, rampAngle: 3, stepover: 0.4, entry: 'helix', helixR: 0.5, finish: false, leave: 0.2, leaveAxial: 0.1, reliefs: 'corners' };
const dStudy = (over = {}) => ({ ops: [{ id: 'm', type: 'pocket', name: 'Main', tool: 't1', params: { ...mainParams, ...(over.main || {}) }, geo: { faces: [{ name: 'f1' }], edges: [] } }, { id: 'd', type: over.type || 'pocket', restOf: over.restOf || 'm', suppressed: false, params: { clearance: 6, retract: 3, feedHeight: 2, stepdown: 1.5, rampAngle: 2, stepover: 0.2, entry: 'ramp', helixR: 0.3 } }, { id: 'x', type: 'pocket', restOf: 'm', suppressed: true, params: {} }], tools: [{ id: 't1', d: 10 }] });
for (const [name, st, toolD] of [['ok', dStudy(), 3], ['finish', dStudy({ main: { finish: true } }), 3], ['same', dStudy(), 10], ['bigger', dStudy(), 12], ['nomain', dStudy({ restOf: 'zz' }), 3], ['othertype', dStudy({ type: 'contour' }), 3], ['notool', { ...dStudy(), tools: [] }, 3], ['frac', dStudy(), 9.9995]]) {
  run('detailOf', { name, st, toolD }, () => { const op = st.ops[1]; const r = C.detailOf(op, { study: st, tool: { d: toolD } }); return r; });
}
for (const [name, st] of [['d', dStudy()], ['noneSupp', { ops: [{ id: 'm', type: 'pocket' }, { id: 'd', type: 'pocket', restOf: 'm', suppressed: true }] }], ['othertype', { ops: [{ id: 'm', type: 'pocket' }, { id: 'd', type: 'contour', restOf: 'm' }] }]]) run('hasDetail', { name, st }, () => C.hasDetail(st.ops[0], { study: st }));
// clampFloor
const vise = CF.newFixture('vise', 'v1', { x: 10, z: -2, jawH: 30, base: 12 });
for (const [name, setup, ops, model] of [['on', { clampClear: true, fixtures: [vise] }, [{ type: 'pocket' }], { origin: [0, 0, 0] }], ['margin', { clampClear: true, fixtures: [vise], clampMargin: 2 }, [{ type: 'pocket' }], { origin: [0, 1, 3] }], ['marginNull', { clampClear: true, fixtures: [vise], clampMargin: null }, [], { origin: [0, 0, 0] }], ['off', { clampClear: false, fixtures: [vise] }, [], { origin: [0, 0, 0] }], ['none', { clampClear: true, fixtures: [] }, [], { origin: [0, 0, 0] }], ['nolist', { clampClear: true }, [], { origin: [0, 0, 0] }], ['sheet', { clampClear: true, fixtures: [vise] }, [], { origin: [0, 0, 0], sheet: true }], ['turn', { clampClear: true, fixtures: [vise] }, [{ type: 'turnrough' }], { origin: [0, 0, 0] }], ['sides', { clampClear: true, fixtures: [vise], sides: {} }, [{ type: 'pocket' }], { origin: [0, 0, 0] }], ['rot', { clampClear: true, fixtures: [vise], machine: { kin: 'ab' } }, [{ type: 'pocket' }], { origin: [0, 0, 0] }]]) run('clampFloor', { name, setup, ops, model }, () => { const st = { setup: { machine: {}, ...setup }, ops }; return C.clampFloor(st, model); });
// pinHoleList
const hAt = (x, y) => ((x - 12) ** 2 + (y - 12) ** 2 < 36 ? 5 : -Infinity);
const mainModel = { stock0: { min: [0, 0, -10], max: [60, 40, 0] } };
const pinStudy = { ops: [{ id: 'a', type: 'pocket', tool: 't1', suppressed: false }, { id: 'b', type: 'drill', tool: 't2', suppressed: false }, { id: 'c', type: 'contour', tool: 't3', suppressed: true }], tools: [{ id: 't1', d: 6 }, { id: 't2', d: 5 }, { id: 't3', d: 20 }] };
for (const [name, sides, tool] of [['ok', { pins: [[30, 5], [30, 35]], pinDia: 6 }, { d: 5 }], ['tooldia', { pins: [[30, 5]] }, { d: 5 }], ['depth', { pins: [[50, 20]], pinDia: 4, pinDepth: 9 }, { d: 5 }], ['depth0', { pins: [[50, 20]], pinDia: 4, pinDepth: 0 }, { d: 5 }], ['outside', { pins: [[30, 5], [-3, 5]], pinDia: 6 }, { d: 5 }], ['onpart', { pins: [[12, 12]], pinDia: 6 }, { d: 5 }], ['nearpart', { pins: [[22, 12]], pinDia: 6 }, { d: 5 }], ['none', { pins: [] }, { d: 5 }], ['nopins', {}, { d: 5 }]]) run('pinHoleList', { name, sides, tool }, () => C.pinHoleList({ setup: { sides }, mainModel: { ...mainModel, heightAt: hAt }, tool, study: pinStudy }));
run('pinStudy', {}, () => ({ pinStudy, mainModel }));
// drillList
const infos = [{ c: [10, 10], r: 3, top: 10, bottom: 0, hole: true, full: true, through: true }, { c: [30, 10], r: 2, top: 10, bottom: 4, hole: true, full: true, through: false }, { c: [50, 10], r: 4, top: 10, bottom: 0, hole: false, full: true }, { c: [50, 30], r: 1.5, top: 10, bottom: 0, hole: true, full: false }, null];
const holes = [{ c: [10, 10], r: 3, d: 6, top: 10, bottom: 0, through: true }, { c: [30, 10], r: 2, d: 4, top: 10, bottom: 4, through: false }, { c: [20, 30], r: 2.0004, d: 4.0008, top: 10, bottom: 0, through: true }, { c: [40, 30], r: 5, d: 10, top: 10, bottom: 0, through: true }];
run('drillIn', {}, () => ({ infos, holes }));
const dm = { faceIndex: (ref) => (ref.name === 'gone' ? -1 : Number(ref.name)), cylinderInfo: (i) => infos[i], holes: () => holes };
const dctx = (extra = {}) => ({ model: dm, study: pinStudy, setup: { sides: { pins: [[30, 5]], pinDia: 6 } }, mainModel: { ...mainModel, heightAt: hAt }, tool: { d: 5 }, ...extra });
const dop = (names, params = {}, extra = {}) => ({ id: 'd1', type: 'drill', geo: { faces: names.map((name) => ({ name })) }, params: { diaMin: 0, diaMax: 0, diameter: 0, ...params }, ...extra });
for (const [name, op] of [['picked', dop(['0', '1'])], ['gone', dop(['0', 'gone'])], ['boss', dop(['2'])], ['partial', dop(['3'])], ['null', dop(['4'])], ['range', dop([], { diaMin: 3.5, diaMax: 7 })], ['rangeLo', dop([], { diaMin: 9 })], ['rangeHi', dop([], { diaMax: 5 })], ['rangeOrder', dop([], { diaMin: 8, diaMax: 4 })], ['rangeNone', dop([], { diaMin: 50 })], ['dia', dop([], { diameter: 4 })], ['diaNone', dop([], { diameter: 99 })], ['nothing', dop([])], ['pins', dop([], {}, { pinHoles: true })], ['pinsPlus', dop(['0'], {}, { pinHoles: true })], ['pickedRange', dop(['0'], { diaMin: 3 })]]) run('drillList', { name, op, ctxSides: true }, () => C.drillList(op, dctx()));
// drilledHoles
const dtools = [{ id: 'tA', kind: 'drill', d: 6, angle: 118 }, { id: 'tB', kind: 'drill', d: 3, angle: 140 }, { id: 'tC', kind: 'chamfer', d: 8, angle: 90 }, { id: 'tD', kind: 'flat', d: 12 }, { id: 'tE', kind: 'drill', d: 9, angle: 90 }];
const hStudy = (over = {}) => ({ ops: [
  { id: 'a', type: 'drill', tool: 'tA', suppressed: false, geo: { faces: [{ name: '0' }, { name: '1' }] }, params: { breakthrough: 1.5, fullDiameter: true, chamferDia: 0, diaMin: 0, diaMax: 0, diameter: 0 } },
  { id: 'b', type: 'drill', tool: 'tB', suppressed: false, geo: { faces: [{ name: '0' }] }, params: { breakthrough: 1, fullDiameter: false, chamferDia: 0, diaMin: 0, diaMax: 0, diameter: 0 } },
  { id: 'c', type: 'drill', tool: 'tC', suppressed: false, geo: { faces: [{ name: '0' }] }, params: { breakthrough: 1, fullDiameter: false, chamferDia: 0, diaMin: 0, diaMax: 0, diameter: 0 } },
  { id: 'd', type: 'drill', tool: 'tE', suppressed: false, geo: { faces: [{ name: '1' }] }, params: { breakthrough: 0.5, fullDiameter: false, chamferDia: 2, diaMin: 0, diaMax: 0, diameter: 0 } },
  { id: 'e', type: 'drill', tool: 'tA', suppressed: false, side: 'b', geo: { faces: [{ name: '1' }] }, params: { breakthrough: 1, fullDiameter: false, chamferDia: 0, diaMin: 0, diaMax: 0, diameter: 0 } },
  { id: 'f', type: 'drill', tool: 'tA', suppressed: true, geo: { faces: [{ name: '1' }] }, params: { breakthrough: 1, fullDiameter: false, chamferDia: 0, diaMin: 0, diaMax: 0, diameter: 0 } },
  { id: 'g', type: 'drill', tool: 'tA', suppressed: false, orient: { Q: [[1, 0, 0], [0, 0, -1], [0, 1, 0]] }, geo: { faces: [{ name: '1' }] }, params: { breakthrough: 1, fullDiameter: false, chamferDia: 0, diaMin: 0, diaMax: 0, diameter: 0 } },
  { id: 'h', type: 'drill', tool: 'tB', suppressed: false, geo: { faces: [{ name: 'gone' }] }, params: { breakthrough: 1, fullDiameter: false, chamferDia: 0, diaMin: 0, diaMax: 0, diameter: 0 } },
  { id: 'i', type: 'pocket', tool: 'tD', suppressed: false, geo: { faces: [] }, params: {} },
  { id: 'j', type: 'drill', tool: 'tD', suppressed: false, geo: { faces: [{ name: '0' }] }, params: { breakthrough: 1, fullDiameter: false, chamferDia: 0, diaMin: 0, diaMax: 0, diameter: 0 } },
  { id: 'op', type: 'pocket', tool: 'tD', suppressed: false, geo: { faces: [] }, params: {}, ...(over.op || {}) },
  { id: 'later', type: 'drill', tool: 'tA', suppressed: false, geo: { faces: [{ name: '0' }] }, params: { breakthrough: 1, fullDiameter: false, chamferDia: 0, diaMin: 0, diaMax: 0, diameter: 0 } },
], tools: dtools });
run('drilledIn', {}, () => ({ dtools, hStudy: hStudy() }));
for (const [name, over, toolD, opId] of [['plain', {}, 5, 'op'], ['small', {}, 2, 'op'], ['mid', {}, 5.85, 'op'], ['exact', {}, 5.8, 'op'], ['sideB', { op: { side: 'b' } }, 5, 'op'], ['first', {}, 5, 'a'], ['missing', {}, 5, 'zz'], ['big', {}, 12, 'op']]) run('drilledHoles', { name, over, toolD, opId }, () => { const st = hStudy(over); const op = st.ops.find((x) => x.id === opId) || { id: opId, type: 'pocket' }; return C.drilledHoles(op, { ...dctx(), study: st, tool: { d: toolD }, op }); });
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');

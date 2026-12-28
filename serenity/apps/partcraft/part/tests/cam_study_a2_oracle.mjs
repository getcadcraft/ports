// Oracle for the 0.17.0 tables and readers of cam.js (OP_TYPES keys, OP_GROUPS, OP_PARAMS, defaultParams, readParams, readSetup) that
// the 0.14-era cam.rs lacked; run unchanged under node.
//   node tests/cam_study_a2_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_study_a2_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, imp, rnd, finish } = await start(import.meta, process.argv);
const C = await imp('cam.js');
run('types', {}, () => Object.keys(C.OP_TYPES));
run('groups', {}, () => C.OP_GROUPS);
run('params', {}, () => C.OP_PARAMS);
for (const ty of Object.keys(C.OP_PARAMS)) {
  run('defaultParams', { ty }, () => C.defaultParams(ty));
  run('canTilt', { ty }, () => C.canTilt(ty));
  run('readParams', { ty, p: null }, () => C.readParams(ty, null));
  const d = C.defaultParams(ty);
  run('readParams', { ty, p: d }, () => C.readParams(ty, d));
  // every key at its limits and out of them
  for (const [k, spec] of Object.entries(C.OP_PARAMS[ty])) {
    const tries = typeof spec === 'boolean' ? [true, false, 0, 'x'] : spec.length === 1 ? [null, 5, -5, 1e9, NaN, '3'] : typeof spec[0] === 'string' ? [...spec, 'nope', 3] : [spec[0], spec[1], spec[0] - 1, spec[1] + 1, 1.5, NaN, null, '2'];
    for (const v of tries) run('readParams', { ty, p: { [k]: v } }, () => C.readParams(ty, { [k]: v }));
  }
  const extra = { tabAt: [[0, 0.5]], startAt: [[0, 0.5]], finish: 0.2, finishFeed: 50, leadIn: 'arc', leadOut: 'line', leadInLen: 2, tabShape: 'triangle', entry: 'drilled', clearing: 'even', evenWidth: 0.1, deepStep: 3, fineStep: 1, oneWay: true, order: 'x', chamferDia: 3, dwell: 2, peckReduce: 5, diaMin: 2, diaMax: 9, peckMin: 0.5, pitch: 1.5, tapDepth: 4, boreOut: 'stop', passes: 2 };
  run('readParams', { ty, p: extra }, () => C.readParams(ty, extra));
  for (const [k, v] of Object.entries({ tabShape: 'round', entry: 'x', clearing: 'zz', boreOut: 'x', order: 'x', leadIn: 'x', evenWidth: 99, diaMin: -1, diaMax: 3000, pitch: 99, tapDepth: -2, passes: 2.5, tabs: 2.5, startAt: [[0, 1], [0, 2]], tabAt: 'x' })) run('readParams', { ty, p: { [k]: v } }, () => C.readParams(ty, { [k]: v }));
}
// readSetup
const S = C.newSetup();
run('newSetup', {}, () => S);
const rs = (name, mod) => { const j = JSON.parse(JSON.stringify(S)); mod(j); run('readSetup', { name, j }, () => C.readSetup(j)); };
rs('plain', () => {});
rs('accel', (j) => { j.machine.accel = 500; j.machine.cornerTol = 0.05; });
rs('accelNull', (j) => { j.machine.accel = null; j.machine.cornerTol = null; });
rs('accelLow', (j) => { j.machine.accel = 0.5; }); rs('accelHigh', (j) => { j.machine.accel = 1e6; }); rs('cornerLow', (j) => { j.machine.cornerTol = 0; }); rs('cornerHigh', (j) => { j.machine.cornerTol = 11; });
rs('accelStr', (j) => { j.machine.accel = '5'; });
rs('clamp', (j) => { j.clampClear = true; });
rs('clampMargin', (j) => { j.clampClear = true; j.clampMargin = 12.5; });
rs('clampNull', (j) => { j.clampClear = true; j.clampMargin = null; });
rs('clampBad', (j) => { j.clampClear = true; j.clampMargin = 501; });
rs('clampStr', (j) => { j.clampClear = 'yes'; j.clampMargin = 5; });
rs('clampOff', (j) => { j.clampClear = false; j.clampMargin = 5; });
finish();

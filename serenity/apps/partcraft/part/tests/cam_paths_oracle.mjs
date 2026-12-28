// The Node oracle for cam-paths.js (PartCraft 0.17.0, refreshed in FP19.126): the functions of it that stand alone (Path recorder, levels,
// heights, segments, segPoints, segLength, frameKey, kinProblem, entries, leads, tabs, small helpers). Most of cam-paths.js
// is private to the module, so a copy of its source is made under the OS temp directory with the imports made absolute and
// the private functions exported; the JS under test is unchanged. Writes tests/data/cam_paths_oracle.json, which
// tests/cam_paths_oracle.rs reads and compares at 1e-9 (relative).
//   node tests/cam_paths_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_paths_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_paths_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
const json05 = JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8'));
const json014 = JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8'));
I18N.init({ locale: 'en', strings: { ...json014, ...json05 } });
let src = readFileSync(new URL('cam-paths.js', appDir), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`);
src += '\nexport { Path, levels, heights, reliefOpts, sampleSide, nearestPrimOf, firstPoint, countLoops, loopStart, safeAirLine, sweptTop, enterAlong, cutRuns, leadArcs, leadOpen, leadKeeper, tryLeads, leadsFit, leadEnds, rampTabs, cutWithTabs, warnOnce };\n';
const dir = mkdtempSync(join(tmpdir(), 'cp-'));
const file = join(dir, 'cam-paths-copy.mjs');
writeFileSync(file, src);
const C = await import('file://' + file);
const O = await import(new URL('cam-offset.js', appDir).href);

const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.constructor.name }; } cases.push({ fn, input: enc(input), out: enc(out) }); };

// ---- levels
for (const top of [10, 0, 5.5, -2, NaN]) for (const bottom of [0, -3, 9.999999999, 10, 4]) for (const step of [1, 3, 0.7, 25, 0, -1, NaN, 1e-3])
  if (!(step <= 0 || step < 1e-3 || Number.isNaN(step)) || true) run('levels', { top, bottom, step }, () => C.levels(top, bottom, step));
// ---- heights
const ctxS = (st) => ({ model: { stock: { max: [0, 0, st] } } });
const baseP = { top: null, bottom: null, bottomOff: 0, clearance: 5, retract: 2, feedHeight: 1 };
for (const patch of [{}, { top: 8 }, { bottom: -4 }, { bottom: -4, bottomOff: 1 }, { bottomOff: 2 }, { bottom: 0 }, { retract: 20 }, { clearance: 0, retract: 0 }, { top: null, bottom: undefined }, { clearance: undefined }, { bottom: 3, bottomOff: 9 }])
  for (const [gt, gb] of [[null, null], [12, 2], [null, -1], [7, null]]) for (const st of [10, 0, -3])
    run('heights', { patch, gt, gb, st }, () => { const p = { ...baseP, ...patch }; return C.heights({ params: p }, ctxS(st), gt, gb); });

// ---- Path
const L = (s, e) => O.line(s, e);
const loopSq = [L([0, 0], [10, 0]), L([10, 0], [10, 10]), L([10, 10], [0, 10]), L([0, 10], [0, 0])];
const circ = [O.circle([5, 5], 4, true, 0)], circCw = [O.circle([5, 5], 4, false, 0.5)];
const arc1 = O.arc([0, 0], 5, 0.3, 2.0), arc2 = O.arc([0, 0], 5, 0.3, -5.0), arc3 = O.arc([1, 2], 3, 1, 3.14159265358979);
const mix = [L([0, 0], [4, 0]), O.arc([4, 2], 2, -Math.PI / 2, Math.PI, [4, 0], [4, 4]), L([4, 4], [0, 4]), L([0, 4], [0, 0])];
const loops = { sq: loopSq, circ, circCw, mix, a1: [arc1], a2: [arc2], a3: [arc3] };
const progs = [
  [['rapid', 0, 0, 5], ['rapidZ', 8], ['feed', 1, 1, -1, 300], ['feedZ', -2, 100], ['feed', 1, 1, -2, 300]],
  [['rapidZ', 5], ['rapid', 1, 2, 3], ['rapid', 1, 2, 3], ['rapid', 1 + 1e-10, 2, 3], ['loop', 'sq', -1, 400], ['prim', 'a1', 0, -1, 200], ['prim', 'a2', 0, -3, 200], ['prim', 'a3', -1, -1, 200]],
  [['rapid', 0, 0, 5], ['loop', 'circ', -2, 300], ['loop', 'circCw', -3, 300], ['ramp', 'mix', 0, -2, 150], ['ramp', 'circ', 0, -2, 150], ['ramp', 'sq', 3, -4, 150]],
  [['feedZ', -1, 100]],
  [['rapid', 0, 0, 5], ['prim', 'a2', 1, -9, 50], ['ramp', 'a2', 1, -9, 50], ['loop', 'mix', -1, 70]],
  [['rapid', 0, 0, 5], ['feed', NaN, 0, 0, 1], ['rapidZ', 3]],
];
for (const pr of progs) run('path', pr, () => {
  const P = new C.Path();
  for (const [op, ...a] of pr) {
    if (op === 'loop') P.loop(loops[a[0]], a[1], a[2]);
    else if (op === 'prim') P.prim(loops[a[0]][0], a[1], a[2], a[3]);
    else if (op === 'ramp') P.ramp(loops[a[0]], a[1], a[2], a[3]);
    else P[op](...a);
  }
  return { moves: P.moves, pos: P.pos };
});
cases.unshift({ fn: 'loops', input: enc(loops), out: null });
const KP = (await import(new URL('cam-paths.js', appDir).href)).kinProblem;
const K = await import(new URL('cam-kin.js', appDir).href);
const byName = (n) => loops[n];
const mkInfo = () => ({ info: {} });

// ---- enterAlong / cutRuns
const spd = { plunge: 120, ramp: 150, feed: 400 };
for (const [pn, z, zf, pp] of [['sq', -2, 0, { rampAngle: 5 }], ['sq', -2, 0, { rampAngle: 5, entry: 'plunge' }], ['circ', -6, 1, { rampAngle: 3 }], ['mix', -1, 0, { rampAngle: 45 }], ['a1', -1, 0, { rampAngle: 10 }], ['sq', -1, 0, { rampAngle: 0 }], ['sq', -1, 0, { rampAngle: 90 }], ['sq', 2, 0, { rampAngle: 10 }], ['sq', -50, 0, { rampAngle: 0.01 }], ['sq', -1, 0, {}]])
  run('enterAlong', { pn, z, zf, pp }, () => { const P = new C.Path(); P.rapid(0, 0, 5); const ctx = mkInfo(); C.enterAlong(P, byName(pn), z, zf, pp, spd, ctx); return { moves: P.moves, pos: P.pos, entries: ctx.info.entries }; });
for (const [zs, hp, withPos] of [[[-1, -2, -3], { top: 0, clearance: 10, retract: 4, feedHeight: 1, rampAngle: 5 }, false], [[-1], { top: 0, clearance: 10, retract: 4, feedHeight: 1, rampAngle: 20, entry: 'plunge' }, true], [[], { top: 0, clearance: 10, retract: 4, feedHeight: 1, rampAngle: 5 }, true]])
  run('cutRuns', { zs, hp, withPos }, () => {
    const P = new C.Path(); if (withPos) P.rapid(1, 1, 7);
    const ctx = mkInfo();
    const at = (z) => (z < -1.5 ? [{ prims: byName('sq') }, { prims: byName('mix'), z: -1.2 }] : [{ prims: byName('circ') }]);
    C.cutRuns(P, at, zs, { top: hp.top, clearance: hp.clearance, retract: hp.retract }, hp, spd, ctx);
    return { moves: P.moves, pos: P.pos, entries: ctx.info.entries };
  });

// ---- leads
const airOf = (a) => (q) => q[a.axis] < a.thr;
for (const pn of ['sq', 'circ', 'mix', 'a1']) for (const rho of [0, 0.005, 1, 3, 8]) for (const air of [{ axis: 0, thr: 100 }, { axis: 0, thr: 0.5 }, { axis: 1, thr: 2.5 }, { axis: 1, thr: -100 }, { axis: 0, thr: 1.5 }])
  run('leadArcs', { pn, rho, air }, () => C.leadArcs(byName(pn), rho, airOf(air)));
for (const pn of ['sq', 'mix', 'a1', 'a2']) for (const rho of [0, 0.01, 0.011, 2, 5]) for (const away of [1, -1])
  run('leadOpen', { pn, rho, away }, () => { const ctx = mkInfo(); const r = C.leadOpen(byName(pn), rho, away, ctx); return { r, leads: ctx.info.leads }; });
const heightKinds = { none: () => -Infinity, flat: () => 0, wall: (x) => (x > 12 ? 6 : -Infinity), post: (x, y) => (Math.hypot(x - 5, y + 3) < 2 ? 4 : -Infinity), tall: (x, y) => (y < -1 ? 9 : -Infinity) };
const keepOf = (k) => (prim) => O.lengthOf(prim) <= k.maxLen;
for (const [pn, tool, insideIs, bottom, d, from, hk, open] of [
  ['sq', 6, true, -3, 1, [0, 0], 'none', false], ['sq', 6, false, -3, 1, [0, 0], 'none', false], ['sq', 6, null, -3, 1, [0, 0], 'none', true], ['sq', 6, true, -3, 0.2, [-1, 5], 'wall', false],
  ['sq', 4, false, 2, 0.5, [5, -2], 'post', false], ['sq', 10, false, -1, 0.5, [5, 5], 'tall', false], ['sq', 3, false, 5, 1, [5, 5], 'flat', false], ['sq', 3, true, 0, 3, [5, 5], 'flat', false],
]) for (const [px, py] of [[5, -1], [5, 5], [-3, 5], [11, 11], [0, 0], [2, -0.9], [9, 9]]) {
  const prim = O.line([px, py], [px + 1.5, py + 0.5]), prim2 = O.arc([px, py], 1, 0, 1.2);
  run('leadKeeper', { pn, tool, insideIs, bottom, d, from, hk, open, prims: [prim, prim2] }, () => {
    const set = open ? { open: true, chain: byName(pn) } : { loops: [byName(pn)] };
    const ctx = { model: { heightAt: heightKinds[hk] }, tool: { d: tool } };
    const keep = C.leadKeeper(ctx, set, from, d, insideIs, bottom);
    return [keep(prim), keep(prim2)];
  });
}
const leadPs = [
  { lead: 1, leadIn: 'arc', leadOut: 'arc' }, { lead: 0.5 }, { lead: 2, leadIn: 'tangent', leadOut: 'perpendicular' }, { lead: 1, leadIn: 'none', leadOut: 'arc' }, { lead: 1, leadIn: 'tangent', leadInLen: 3, leadOut: 'tangent', leadOutLen: 0 },
  { lead: 1, leadIn: 'line', leadInLen: 4, leadOutLen: null }, { lead: 0, leadIn: 'arc', leadOut: 'tangent' }, { lead: 1, leadIn: 'arc', leadOut: 'arc', leadOutLen: 9 },
];
for (const pn of ['sq', 'mix', 'circ']) for (const p of leadPs) for (const sides of [[1], [-1], [1, -1], [-1, 1]]) for (const k of [{ maxLen: 1e9 }, { maxLen: 0.5 }, { maxLen: 2.5 }, { maxLen: 4 }, { maxLen: -1 }]) {
  const inp = { pn, p, sides, k };
  run('tryLeads', inp, () => C.tryLeads(byName(pn), { tool: { d: 4 } }, p, keepOf(k), sides, keepOf({ maxLen: k.maxLen * 2 })));
  run('leadsFit', inp, () => C.leadsFit(byName(pn), { tool: { d: 4 } }, p, keepOf(k), sides));
  for (const pi of [null, 0, 3]) run('leadEnds', { ...inp, pi }, () => { const ctx = { tool: { d: 4 }, info: {}, warn: (m) => (warned.push(m)) }; const warned = []; const r = C.leadEnds(byName(pn), ctx, p, keepOf(k), sides, pi, keepOf({ maxLen: k.maxLen * 2 })); return { r, view: ctx.info.leadView, warned }; });
}

// ---- tabs
const tabP = (o) => ({ tabs: 3, tabWidth: 2, tabHeight: 1.5, ...o });
const tabCases = [
  [tabP({}), { tabs: undefined, side: 'outside' }, -2.5, null], [tabP({ tabs: 0 }), { side: 'outside' }, -2.5, null], [tabP({}), { side: 'inside' }, -2.5, null], [tabP({}), { tabs: true, side: 'inside' }, -2.5, null],
  [tabP({}), { tabs: false, side: 'outside' }, -2.5, null], [tabP({}), { side: 'outside' }, 1, null], [tabP({ tabs: 1 }), { side: 'outside' }, -3, null], [tabP({ tabs: 20 }), { side: 'outside' }, -2.5, null],
  [tabP({ tabs: 2.5 }), { side: 'outside' }, -2.5, null], [tabP({ tabs: 4, tabWidth: 0 }), { side: 'outside' }, -2.5, null], [tabP({}), { side: 'outside' }, -2.5, { pts: [[5, 0], [10, 5]], w: 3 }], [tabP({}), { side: 'outside' }, -2.5, { pts: [], w: 3 }],
  [tabP({}), { side: 'inside' }, -2.5, { pts: [[0, 5]], w: 4 }], [tabP({}), { side: 'outside' }, -2.5, { pts: [[0, 0], [0, 0.0000001], [3, 10]], w: 2 }],
];
for (const pn of ['sq', 'circ', 'mix']) for (const [p, set, z, spec] of tabCases) for (const rec of [true, false]) {
  const spec2 = spec && (pn === 'circ' ? { pts: spec.pts.map(([x, y]) => [x * 0.5 + 3, y * 0.5 + 1]), w: spec.w } : spec);
  run('cutWithTabs', { pn, p, set, z, spec: spec2, rec }, () => {
    const P = new C.Path(); P.rapid(0, 0, 5);
    const ctx = rec ? { shared: {}, op: { id: 'o' } } : null;
    C.cutWithTabs(P, byName(pn), z, { tabs: set.tabs, side: set.side }, { bottom: -3 }, p, { d: 3 }, spd, null, ctx, spec2);
    return { moves: P.moves, pos: P.pos, tabs: ctx ? ctx.shared.tabs?.get('o') ?? null : null };
  });
}
for (const pn of ['sq', 'circ', 'mix']) for (const [zf, z, need, tt, pts] of [[0, -2, 25, -1, [[5, 0], [10, 5]]], [0, -2, 90, -0.5, [[5, 0]]], [0, -3, 10, -1, [[0, 5]]], [0, -1, 5, -5, [[5, 0]]], [-0.5, -3, 70, -1, []], [0, -2, 40, -1.9, [[10, 10], [0, 0]]]]) {
  const sp = pn === 'circ' ? pts.map(([x, y]) => [x * 0.5 + 3, y * 0.5 + 1]) : pts;
  run('rampTabs', { pn, zf, z, need, tt, pts: sp }, () => { const P = new C.Path(); P.rapid(0, 0, 5); C.rampTabs(P, byName(pn), { pts: sp, w: 2.5 }, zf, z, need, tt, spd); return { moves: P.moves, pos: P.pos }; });
}

// ---- small helpers
for (const pn of ['sq', 'circ', 'mix', 'a1']) for (const [off, side] of [[1, 1], [0.5, -1], [0, 1]]) run('sampleSide', { pn, off, side }, () => C.sampleSide(byName(pn), off, side));
for (const q of [[5, 5], [-3, 2], [20, 20], [5, -0.1], [0, 0]]) run('nearestPrimOf', { q }, () => C.nearestPrimOf([loopSq, circ, [arc1]], q));
run('nearestPrimOf', { q: [1, 1], empty: true }, () => C.nearestPrimOf([], [1, 1]));
const tree = [{ loops: [loopSq], children: [{ loops: [circ, mix], children: [{ loops: [[arc1]], children: [] }] }, { loops: [circCw], children: [] }] }, { loops: [mix], children: [] }];
run('firstPoint', 'deep', () => C.firstPoint(tree));
run('firstPoint', 'flat', () => C.firstPoint([{ loops: [circ], children: [] }]));
run('firstPoint', 'empty', () => C.firstPoint([]));
run('firstPoint', 'noloops', () => C.firstPoint([{ loops: [], children: [] }]));
cases.push({ fn: 'tree', input: enc(tree), out: null });
run('countLoops', 'tree', () => C.countLoops(tree));
run('countLoops', 'empty', () => C.countLoops([]));
for (const pn of ['sq', 'circ']) run('loopStart', pn, () => C.loopStart(byName(pn)));
run('loopStart', 'empty', () => C.loopStart([]));
for (const [a, b] of [[[0, 0], [5, 0]], [[0, 0], [0, 0]], [[0, 0], [0.1, 0.1]], [[0, 0], [10, 7]]]) for (const air of [{ axis: 0, thr: 100 }, { axis: 0, thr: 4.9 }, { axis: 1, thr: 3 }, { axis: 0, thr: -1 }])
  run('safeAirLine', { a, b, air }, () => C.safeAirLine(a, b, airOf(air)));
const hts = { f1: (x, y) => (x > 3 ? 4 + y * 0.1 : -Infinity), f2: () => 1, f3: (x, y) => Math.sin(x) + Math.cos(y) };
const stk = { s1: (x, y, r) => 2 + r, s2: () => -Infinity, s3: (x, y, r) => (y > 1 ? 8 : 0) + r };
for (const [a, b] of [[[0, 0], [5, 0]], [[0, 0], [0, 0]], [[1, 1], [8, 6.5]], [[-3, 2], [0.4, 0.4]]]) for (const r of [0, 1, 3.5]) for (const h of Object.keys(hts)) for (const s of Object.keys(stk))
  run('sweptTop', { a, b, r, h, s }, () => C.sweptTop(a, b, r, { model: { heightAt: hts[h] }, stockAt: stk[s] }));
for (const p of [{ reliefs: 'dogbone' }, { reliefs: 'tbone', tside: 'short' }, { reliefs: 'tbone' }, { reliefs: 'none' }, {}, { reliefs: 'dogbone', tside: '' }]) run('reliefOpts', p, () => C.reliefOpts(p, { d: 6 }, 0.3, [1, 2]));

// ---- segments
const mk = (ops, extra = {}) => ({ op: { id: 'op1' }, moves: ops, warnings: [], ...extra });
const m1 = [{ k: 'rapid', p: [0, 0, 5] }, { k: 'rapid', p: [0, 0, 1] }, { k: 'feed', p: [5, 0, -1], f: 300 }, { k: 'arc', p: [10, 5, -1], c: [5, 5], sw: 1.5, f: 200 }, { k: 'feed', p: [10, 5, 2], f: 100 }];
const cyc = { k: 'cycle', kind: 'peck', init: 8, f: 90, holes: [{ at: [1, 1], top: 0, z: -9, r: 2, q: 3, ret: 'r' }, { at: [5, 1], top: 0, z: -4, r: 2, q: 0, ret: 'init' }] };
const cyc2 = { k: 'cycle', kind: 'drill', init: 8, f: 90, dwell: 1.5, holes: [{ at: [1, 1], top: 0, z: -9, r: 2, q: 0, ret: 'r' }] };
const cyc3 = { k: 'cycle', kind: 'peck', init: 8, f: 90, reduce: 0.5, qmin: 1, holes: [{ at: [2, 2], top: 0, z: -12, r: 2, q: 4, ret: 'r' }] };
const m2 = [{ k: 'probeset', p: [0, 0, 0] }, { k: 'rapid', p: [3, 3, 9] }, { k: 'probe', p: [3, 3, 2], f: 20 }, { k: 'thread', p: [3, 3, -4], f: 20 }, { k: 'dwell', s: 1 }, { k: 'feed', p: [4, 4, -4], f: 10, a: [0, 0.5, 0.866] }];
const frame = { orient: { tilt: 30, turn: 0 }, Q: [[1, 0, 0], [0, 1, 0], [0, 0, 1]], key: 'k30' };
const segSets = {
  one: [mk(m1)], cyc: [mk([{ k: 'rapid', p: [0, 0, 8] }, cyc, cyc2, cyc3])], flags: [mk(m2, { copy: true, frame })],
  twoSame: [mk(m1), mk(m1, { op: { id: 'op2' } })], twoFrames: [mk(m1), mk(m1, { op: { id: 'op2' }, frame }), mk(m1, { op: { id: 'op3' }, frame }), mk(m1, { op: { id: 'op4' }, kind: 'lathe' })],
  turn: [mk(m1), mk(m1, { op: { id: 'op2' }, turnStart: true })], empty: [mk([]), { op: { id: 'x' } }, mk(m1)], noop: [{ moves: m1 }], suppressed: [{ op: { id: 'q' }, suppressed: true, moves: [], warnings: [] }],
  nof: [mk([{ k: 'rapid', p: [0, 0, 0] }, { k: 'feed', p: [1, 0, 0] }, { k: 'arc', p: [1, 1, 0], c: [0, 1], sw: -1.57 }])],
};
for (const [name, paths] of Object.entries(segSets)) for (const start of [null, [9, 9, 9]]) run('segments', { name, paths, start }, () => C.segments(paths, start));
const allSegs = [].concat(...Object.entries(segSets).filter(([n]) => n !== 'noop').map(([, p]) => C.segments(p)));
cases.push({ fn: 'segList', input: enc(allSegs), out: null });
const segUniq = allSegs.filter((s, i) => i % 3 === 0 || s.k === 'arc');
for (const s of segUniq) { for (const tol of [0.01, 0.5, 100, 1e-4]) run('segPoints', { s, tol }, () => C.segPoints(s, tol)); run('segPoints', { s, tol: null }, () => C.segPoints(s)); run('segLength', s, () => C.segLength(s)); }
for (const ph of [{}, { kind: 'lathe' }, { frame: { key: 'abc' } }, { frame: { key: '' } }, { frame: {} }, { kind: 'lathe', frame: { key: 'z' } }, { frame: null }, { kind: 'multi' }]) run('frameKey', ph, () => C.frameKey(ph));

// ---- kinProblem
const orient = (tilt, turn) => K.orientMatrix({ tilt, turn });
const machines = [{ kin: 'none' }, { kin: 'a', rotaryIn: 'table' }, { kin: 'b', rotaryIn: 'head', tcp: true }, { kin: 'ac', rotaryIn: 'table', tiltMax: 60 }, { kin: 'bc', rotaryIn: 'head', tcp: false, tiltMax: 100 }, { kin: 'bc', rotaryIn: 'head', tcp: true, pivot: [0, 0, 50] }, { kin: 'ac', rotaryIn: 'head', tcp: false, pivot: [0, 0, 50] }, {}];
const vecs = [[0, 0, 1], [0, 0.5, 0.866], [0.5, 0, 0.866], [0.7071, 0, 0.7071], [0, 0, -1], [0.866, 0.5, 0], [0.5, 0.5, 0.7071]];
const kpaths = [
  { kind: 'multi', moves: [{ k: 'feed', p: [0, 0, 0], a: vecs[1] }, { k: 'feed', p: [1, 0, 0], a: vecs[3] }] }, { kind: 'multi', moves: [{ k: 'feed', p: [0, 0, 0], a: vecs[4] }] }, { kind: 'multi', moves: [{ k: 'feed', p: [0, 0, 0], a: vecs[5] }] },
  { kind: 'multi', moves: [] }, { kind: 'multi', moves: [{ k: 'rapid', p: [0, 0, 0] }] }, { kind: 'multi', moves: [{ k: 'feed', p: [0, 0, 0], a: vecs[6] }, { k: 'feed', p: [0, 0, 0], a: vecs[2] }] },
  { frame: { Q: orient(30, 0) } }, { frame: { Q: orient(30, 45) } }, { frame: { Q: orient(70, 90) } }, { frame: { Q: orient(0, 0) } }, { frame: { key: 'x' } }, {}, { frame: { Q: orient(100, 10) } },
];
for (const m of machines) for (const path of kpaths) run('kinProblem', { m, path }, () => KP(path, m));

writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');

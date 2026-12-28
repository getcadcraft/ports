// The Node oracle for cam-tabs.js (the triangular tabs: triHeight, followTri, tangentAtArc, triFloor), cam-helix.js
// (feedAtCentre, helix, onCircle), cam-order.js (toolChanges, orderByTool) and cam-hold.js (holdKey, postProblems,
// holdNote), PartCraft 0.17.0. cam-paths.js is copied to the OS temp directory with its imports made absolute and Path
// exported (the JS under test is unchanged). Writes tests/data/cam_misc_oracle.json, read by tests/cam_misc_oracle.rs.
//   node tests/cam_misc_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_misc_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_misc_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
let src = readFileSync(new URL('cam-paths.js', appDir), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`) + '\nexport { Path };\n';
const dir = mkdtempSync(join(tmpdir(), 'cm-'));
const file = join(dir, 'cam-paths-copy.mjs');
writeFileSync(file, src);
const { Path } = await import('file://' + file);
const O = await import(new URL('cam-offset.js', appDir).href);
const T = await import(new URL('cam-tabs.js', appDir).href);
const HX = await import(new URL('cam-helix.js', appDir).href);
const OR = await import(new URL('cam-order.js', appDir).href);
const HD = await import(new URL('cam-hold.js', appDir).href);
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.constructor.name }; } cases.push({ fn, input: enc(input), out: enc(out) }); };

// ---- triangular tabs
const rect = [O.line([0, 0], [40, 0]), O.line([40, 0], [40, 30]), O.line([40, 30], [0, 30]), O.line([0, 30], [0, 0])];
const round = [O.line([4, 0], [16, 0]), O.arc([16, 4], 4, -Math.PI / 2, Math.PI / 2), O.line([20, 4], [20, 16]), O.arc([16, 16], 4, 0, Math.PI / 2), O.line([16, 20], [4, 20]), O.arc([4, 16], 4, Math.PI / 2, Math.PI / 2), O.line([0, 16], [0, 4]), O.arc([4, 4], 4, Math.PI, Math.PI / 2)];
const disc = [O.circle([0, 0], 15, true, 0)];
const loops = { rect, round, disc };
run('loops', {}, () => loops);
const tris = (L) => [
  { centres: [L * 0.25, L * 0.75], L, tw: 4, flat: 6, base: -5, peak: -2 },
  { centres: [L / 2], L, tw: 3, flat: 2, base: -3, peak: -1.5 },
  { centres: [5, 10, L - 3], L, tw: 6, flat: 4, base: 0, peak: 1.5 },
  { centres: [L * 0.1, L * 0.35, L * 0.6, L * 0.85], L, tw: 2, flat: 8, base: -4, peak: -1 },
  { centres: [0], L, tw: 5, flat: 3, base: -2, peak: 2 },
];
for (const [name, lp] of Object.entries(loops)) {
  const L = O.loopLength(lp);
  tris(L).forEach((tri, ti) => {
    for (const u of [0, 1, L * 0.3, L / 2, L - 0.5, L, L + 3, -2, 1e-9]) run('triHeight', { name, ti, u, tri }, () => T.triHeight(tri, u));
    for (const [z0, z1] of [[-3, -3], [-5, -5], [-4, -2], [0, -6], [1, 1]]) {
      run('followTri', { name, ti, z0, z1, tri, part: 'all' }, () => T.followTri(lp, z0, z1, tri));
      run('followTri', { name, ti, z0, z1, tri, part: 'half' }, () => T.followTri(O.splitAtLengths(lp, [L / 2])[0], z0, z1, tri));
    }
    for (const u of [0, 1.5, L / 4, L / 2, L - 1e-3, L * 1.7, -L / 3]) run('tangentAtArc', { name, u }, () => T.tangentAtArc(lp, u));
  });
}
run('followTri', { name: 'empty' }, () => T.followTri([], -3, -3, tris(10)[0]));
run('tangentAtArc', { name: 'one' }, () => T.tangentAtArc([O.line([0, 0], [3, 4])], 2));
const ttabs = [{ c: [10, 0], t: [1, 0], tw: 4, base: -3, peak: -1, reach: 8 }, { c: [10, 10], t: [0, 1], tw: 6, base: -2, peak: 0, reach: 9 }, { c: [30, 0], t: [0.6, 0.8], tw: 2, base: -4, peak: -2, reach: 5 }];
for (const q of [[10, 0], [11, 0], [10, 3], [14, 0], [0, 0], [10, 8], [12, 11], [31, 1], [50, 50], [10, 10]]) for (const R of [0, 1, 2.5, 6]) { run('triFloor', { q, R }, () => T.triFloor(ttabs, q, R)); run('triFloor', { q, R, none: true }, () => T.triFloor([], q, R)); }

// ---- helix
for (const [e, rho, R, inside] of [[100, 5, 2, true], [100, 5, 2, false], [100, 2, 2, false], [100, 1, 3, false], [100, 0, 3, true], [100, 1e-10, 0, true], [250, 10, 4]]) run('feedAtCentre', { e, rho, R, inside }, () => (inside === undefined ? HX.feedAtCentre(e, rho, R) : HX.feedAtCentre(e, rho, R, inside)));
for (const [c, r, a] of [[[1, 2], 3, 0], [[0, 0], 5, Math.PI / 3], [[-4, 4], 0.5, -2], [[0, 0], 0, 1]]) run('onCircle', { c, r, a }, () => HX.onCircle(c, r, a));
const hxs = [{ c: [0, 0], r: 5, z0: 0, z1: -3, f: 80 }, { c: [1, 2], r: 4, z0: 2, z1: -6, turns: 3.5, ccw: false, f: 120, a0: 1 }, { c: [0, 0], r: 3, z0: 0, z1: -1, turns: 0.5, f: 60, a0: -2 }, { c: [0, 0], r: 3, z0: 0, z1: -1, turns: 1e-12, f: 60 }, { c: [0, 0], r: 0, z0: 0, z1: -1, turns: 2, f: 60 }, { c: [3, 3], r: 2, z0: 1, z1: 1, turns: 2, ccw: true, f: 40, a0: 6 }, { c: [0, 0], r: 6, z0: 0, z1: -12, turns: 4, f: 90 }];
for (const h of hxs) for (const start of [false, true]) run('helix', { h, start }, () => {
  const P = new Path(); if (start) P.rapid(h.c[0] + h.r, h.c[1], 5);
  const a = HX.helix(P, h); return { a, moves: P.moves, pos: P.pos };
});

// ---- order
const op = (id, type, tool, more = {}) => ({ id, type, tool, side: 'a', params: {}, geo: { faces: [] }, ...more });
const sets = {
  simple: [op('a', 'pocket', 't1'), op('b', 'contour', 't2'), op('c', 'pocket', 't1'), op('d', 'contour', 't2')],
  already: [op('a', 'pocket', 't1'), op('b', 'pocket', 't1'), op('c', 'contour', 't2')],
  sup: [op('a', 'pocket', 't1'), op('b', 'contour', 't2', { suppressed: true }), op('c', 'pocket', 't1'), op('d', 'contour', 't2'), op('e', 'face', 't1')],
  notool: [op('a', 'pocket', 't1'), op('b', 'contour', null), op('c', 'pocket', 't2'), op('d', 'contour', 't1')],
  barrier: [op('a', 'pocket', 't1'), op('b', 'contour', 't2'), op('p', 'probe', 't9'), op('c', 'pocket', 't1'), op('d', 'contour', 't2'), op('m', 'manual', null), op('e', 'pocket', 't1'), op('f', 'contour', 't2'), op('x', 'turnpart', 't3'), op('g', 'face', 't2'), op('h', 'face', 't1')],
  rest: [op('a', 'pocket', 't1'), op('b', 'contour', 't2'), op('c', 'pocket', 't1', { restOf: 'b' }), op('d', 'contour', 't2')],
  restFar: [op('a', 'pocket', 't1'), op('b', 'contour', 't2'), op('c', 'pocket', 't3', { restOf: 'a' }), op('d', 'contour', 't1'), op('e', 'face', 't3', { restOf: 'zz' })],
  restLoop: [op('a', 'pocket', 't1', { restOf: 'b' }), op('b', 'pocket', 't2', { restOf: 'a' }), op('c', 'pocket', 't1')],
  adaptive: [op('a', 'adaptive', 't1', { params: { entry: 'drilled' } }), op('b', 'drill', 't2', { params: { cycle: 'drill' } }), op('c', 'contour', 't1'), op('d', 'drill', 't2', { params: { cycle: 'drill' } })],
  adaptiveB: [op('a', 'adaptive', 't1', { params: { entry: 'drilled' }, side: 'b' }), op('b', 'drill', 't2', { params: { cycle: 'drill' } }), op('c', 'drill', 't2', { params: { cycle: 'drill' }, side: 'b' })],
  holes: [op('a', 'drill', 'd1', { params: { cycle: 'drill' } }), op('b', 'pocket', 't1'), op('c', 'drill', 'tap', { params: { cycle: 'tap' } }), op('d', 'drill', 'd1', { params: { cycle: 'drill' } }), op('e', 'bore', 'bb'), op('f', 'threadmill', 'tm'), op('g', 'pocket', 't1')],
  holesFaces: [op('a', 'drill', 'd1', { params: { cycle: 'drill' }, geo: { faces: [{ name: 'f1', at: [1, 2, 3] }] } }), op('b', 'pocket', 't1'), op('c', 'drill', 'tap', { params: { cycle: 'tap' }, geo: { faces: [{ name: 'f2', at: [1, 2, 3] }] } }), op('d', 'drill', 'd1', { params: { cycle: 'drill' }, geo: { faces: [{ name: 'f2', at: [1.0004, 2, 3] }] } }), op('e', 'bore', 'bb', { geo: { faces: [{ name: 'f9' }] } }), op('f', 'threadmill', 'tm', { geo: { faces: [{ name: 'f1', at: [1, 2, 3] }] } })],
  sides: [op('a', 'pocket', 't1'), op('b', 'pocket', 't2', { side: 'b' }), op('c', 'pocket', 't1', { side: 'b' }), op('d', 'pocket', 't2'), op('e', 'pocket', 't1')],
  empty: [], one: [op('a', 'pocket', 't1')],
};
run('sets', {}, () => sets);
const skips = { none: null, b: (o) => o.id === 'b', d: (o) => o.id === 'd' || o.id === 'a' };
for (const [name, ops] of Object.entries(sets)) for (const [sk, f] of Object.entries(skips)) for (const sides of [false, true]) {
  run('orderByTool', { name, sk, sides }, () => OR.orderByTool(ops, { skip: f, sides }));
  run('toolChanges', { name, sk, sides }, () => OR.toolChanges(ops, { skip: f, sides }));
}
run('orderByTool', { name: 'simple', sk: 'defaults' }, () => OR.orderByTool(sets.simple));

// ---- hold
const study = { ops: [op('a', 'pocket', 't1'), op('b', 'contour', 't2', { suppressed: true, name: 'Outline' })], tools: [{ id: 't1', d: 6 }], setup: { holdPost: true, note: 'hi', origin: [0, 0], machine: { post: 'fanuc', maxRpm: 8000, axes: 3 }, extra: 1 } };
const study2 = JSON.parse(JSON.stringify(study)); study2.setup.note = 'other'; study2.setup.machine.post = 'haas';
const study3 = JSON.parse(JSON.stringify(study)); study3.tools[0].d = 8;
for (const [n, s] of Object.entries({ study, study2, study3, nul: null, empty: {}, nosetup: { ops: [1] }, nomachine: { setup: { a: 1 } } })) run('holdKey', { n, s }, () => HD.holdKey(s));
const res = (extra = {}) => ({ paths: [], ...extra });
const resA = res({ paths: [{ op: { id: 'a' }, sim: { gouges: 2, deepest: 0.4, rapidCuts: 1 }, holder: { status: 'hit', against: 'wall' } }, { op: 'b', sim: { gouges: 5 } }, { op: { id: 'c' }, sim: { gouges: 0 }, fixture: { status: 'hit', list: [{ name: 'clamp1' }, { name: 'clamp2' }] } }, { op: { id: 'c' }, sim: { gouges: 3, deepest: 1 }, holder: { status: 'shank' }, fixture: { status: 'hit', list: [{ name: 'clamp2' }, { name: 'vise' }] } }, { op: { id: 'e' }, error: 'x', sim: { gouges: 9 } }, { op: { id: 'f' }, suppressed: true }, { op: { id: 'g' } }, { op: { id: 'a' }, sim: { gouges: 1, deepest: 0.9 }, holder: { status: 'hit', against: 'collet' } }, { op: { id: 'a' }, holder: { status: 'hit' } }], report: { gouges: 4, deepest: 2 } });
const resB = res({ paths: [{ op: { id: 'a' }, sim: { gouges: 0 } }], report: { gouges: 4, deepest: 2 } });
const resC = res({ paths: [{ op: { id: 'a' } }], sheet: true, report: { gouges: 4 } });
const resD = res({ paths: [{ op: { id: 'a' }, holder: { status: 'ok' } }] });
const travel = [{ kind: 'travel', op: 'a', msg: 1 }, { kind: 'rotary', op: 'zz' }, { kind: 'other', op: 'a' }, { kind: 'travel', op: 'b' }, { kind: 'travel', op: 'a', msg: 2 }];
const study4 = { ...study, ops: [...study.ops, op('c', 'face', 't1', { name: 'Face' }), op('a2', 'x', 't1')] };
const RES = { resA, resB, resC, resD, none: null }, STU = { study, study4, study2, study3 };
run('holdFx', {}, () => ({ RES, STU, travel }));
for (const [rn, r] of Object.entries(RES))
  for (const [sn, s, mf] of [['study', study, undefined], ['study4', study4, undefined], ['study2', study2, study], ['study3', study3, study], ['study4made', study, study4]])
    for (const [tn, tr] of [['travel', travel], ['notravel', []]]) for (const pc of [false, true])
      run('postProblems', { rn, sn, tn, pc, mf: mf && (sn === 'study4made' ? 'study4' : 'study') }, () => HD.postProblems(r, s, { ...(mf ? { madeFrom: mf } : {}), travel: tr, partChanged: pc, nameOf: (id) => (id === 'a' ? 'From callback' : id === 'c' ? '' : null) }));
run('postProblems', { rn: 'resA', sn: 'study4', tn: 'none', pc: false, plain: true }, () => HD.postProblems(resA, study4));
for (const [list, stale] of [[[], false], [[1], false], [[1, 2, 3], false], [[], true], [[1, 2], true], [[1], true]]) run('holdNote', { n: list.length, stale }, () => HD.holdNote({ list, stale }));
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');

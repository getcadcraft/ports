// The Node oracle for the fixture check of cam-fixtures.js (PartCraft 0.17.0): fixtureRefusal, checkFixtureMoves,
// fixtureWarnings and checkProgramFixtures, against vise, clamp and block fixtures and moves written with cam-paths.js's own
// Path recorder and segments(). Fixtures are given as {kind, id, more}; the Rust test builds the same ones with its
// own (separately tested) new_fixture and obstacles. The modules are copied to the OS temp directory with imports made absolute.
// Writes tests/data/cam_fixcheck_oracle.json, read by tests/cam_fixcheck_oracle.rs.
//   node tests/cam_fixcheck_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_fixcheck_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_fixcheck_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
const dir = mkdtempSync(join(tmpdir(), 'cf-'));
const load = (name, extra) => {
  const src = readFileSync(new URL(name, appDir), 'utf8').replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`) + extra;
  const file = join(dir, name.replace('.js', '.mjs'));
  writeFileSync(file, src);
  return import('file://' + file);
};
const CP = await load('cam-paths.js', '\nexport { Path };\n');
const CF = await import(new URL('cam-fixtures.js', appDir).href);
const { OP_GROUPS } = await import(new URL('cam.js', appDir).href);
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : (x instanceof Float64Array || x instanceof Uint32Array ? Array.from(x) : x))) ?? 'null');
const sm = (a) => { const f = Array.from(a); return { n: f.length, sum: f.reduce((q, v) => q + v, 0), wsum: f.reduce((q, v, i) => q + v * (i % 13), 0), head: f.slice(0, 6), tail: f.slice(-6) }; };
const slim = (r) => ({ ...r, red: sm(r.red) });
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.message }; } cases.push({ fn, input: enc(input), out: enc(out) }); };

// ---- fixtureRefusal
const op = (type, extra = {}) => ({ id: type + Math.random().toString(36).slice(2, 5), type, suppressed: false, ...extra });
const studies = [
  { setup: { machine: {} }, ops: [op('pocket')] }, { setup: { machine: { kin: 'none' } }, ops: [op('contour'), op('drill')] }, { setup: { machine: {} }, ops: [op('pocket'), op('turnrough')] },
  { setup: { machine: {}, sides: { pins: [] } }, ops: [op('pocket')] }, { setup: { machine: { kin: 'ab' } }, ops: [op('pocket')] }, { setup: { machine: {} }, ops: [op('five')] }, { setup: { machine: {} }, ops: [op('turnface', { suppressed: true }), op('pocket')] },
  { setup: { machine: { kin: 'none' }, sides: null }, ops: [] }, { setup: { machine: { kin: '' } }, ops: [op('rotary', { suppressed: true })] }, { setup: { machine: { kin: 'trunnion' }, sides: {} }, ops: [op('probe')] },
];
studies.forEach((study, k) => run('fixtureRefusal', { study }, () => CF.fixtureRefusal(study, OP_GROUPS)));

// ---- fixtures, tools, moves
const fixSpecs = {
  vise: [{ kind: 'vise', id: 'v1', more: { x: 20, y: 15, z: -5, jawW: 60, jawH: 25, jawT: 8, opening: 30, base: 10 } }],
  clamp: [{ kind: 'clamp', id: 'c1', more: { x: 5, y: -20, z: 0, turn: 30 } }],
  block: [{ kind: 'block', id: 'b1', more: { x: 0, y: 0, z: 0, l: 20, w: 10, h: 6 } }],
  two: [{ kind: 'block', id: 'b1', more: { x: -30, y: 0, l: 10, w: 10, h: 12 } }, { kind: 'clamp', id: 'c2', more: { x: 30, y: 10, turn: -20, h: 15 } }],
  thin: [{ kind: 'block', id: 't1', more: { x: 10, y: 0, l: 0.5, w: 40, h: 10 } }],
};
const mkFix = (name, origin = [0, 0, 0]) => CF.obstacles(fixSpecs[name].map((s) => CF.newFixture(s.kind, s.id, s.more)), origin);
const tools = {
  plain: { id: 't1', d: 6, fluteLen: 15, kind: 'flat' },
  held: { id: 't2', d: 6, fluteLen: 15, kind: 'flat', holder: { name: '', stickout: 25, shankD: null, segments: [{ d0: 40, d1: 40, h: 40 }] } },
  big: { id: 't3', d: 20, fluteLen: 30, kind: 'flat', holder: { name: '', stickout: 40, shankD: 18, segments: [{ d0: 30, d1: 50, h: 30 }, { d0: 50, d1: 50, h: 20 }] } },
};
const pathsOf = {
  across: (P) => { P.rapid(-60, 5, 30); P.rapid(-60, 5, 3); P.feed(60, 5, 3, 300); P.feed(60, 25, 3, 300); P.feed(-60, 25, 3, 300); P.rapidZ(30); },
  over: (P) => { P.rapid(-60, 0, 30); P.rapid(60, 0, 30); P.rapid(60, 10, 30); },
  low: (P) => { P.rapid(-60, 0, 1); P.rapid(60, 0, 1); },
  arc: (P) => { P.rapid(30, 0, 20); P.feedZ(2, 100); P.prim({ k: 'A', s: [30, 0], e: [-30, 0], c: [0, 0], r: 30, a0: 0, sw: Math.PI }, 2, 2, 300); P.feed(0, 40, 2, 300); },
  near: (P) => { P.rapid(0, 40, 10); P.feed(5, 12, 3, 200); P.feed(30, 12, 3, 200); P.feed(30, 40, 3, 200); },
  long: (P) => { P.rapid(-200, 0, 3); for (let i = 0; i < 40; i++) { P.feed(200, i * 0.7 - 10, 3, 400); P.feed(-200, i * 0.7 - 9.65, 3, 400); } },
};
const mkPath = (pn, id = 'o1', type = 'pocket', toolName = 'plain', extra = {}) => { const P = new CP.Path(); pathsOf[pn](P); return { op: { id, type, name: id }, tool: tools[toolName], moves: P.moves, warnings: [], ...extra }; };
const segsOf = (p, at) => CP.segments([p], at);
run('inputs', {}, () => ({ fixSpecs, tools, moves: Object.fromEntries(Object.keys(pathsOf).map((k) => [k, mkPath(k).moves])) }));
for (const fn of ['vise', 'clamp', 'block', 'two', 'thin']) for (const pn of Object.keys(pathsOf)) for (const tn of ['plain', 'held', 'big']) {
  if (fn === 'thin' && pn === 'long') continue;
  run('checkFixtureMoves', { fn, pn, tn }, () => { const p = mkPath(pn, 'o1', 'pocket', tn); const r = CF.checkFixtureMoves(tools[tn], mkFix(fn), segsOf(p)); return { r: slim(r), warns: CF.fixtureWarnings(r) }; });
}
// origin shifted, cap small (sampling coarser than the thinnest fixture), and no fixtures
run('checkFixtureMoves', { fn: 'block', pn: 'across', tn: 'plain', cap: 30, origin: [5, 5, 0] }, () => { const p = mkPath('across'); const r = CF.checkFixtureMoves(tools.plain, mkFix('block', [5, 5, 0]), segsOf(p), 30); return { r: slim(r), warns: CF.fixtureWarnings(r) }; });
run('checkFixtureMoves', { fn: 'thin', pn: 'across', tn: 'plain', cap: 60 }, () => { const p = mkPath('across'); const r = CF.checkFixtureMoves(tools.plain, mkFix('thin'), segsOf(p), 60); return { r: slim(r), warns: CF.fixtureWarnings(r) }; });
run('checkFixtureMoves', { fn: 'none', pn: 'across', tn: 'plain' }, () => { const p = mkPath('across'); const r = CF.checkFixtureMoves(tools.plain, [], segsOf(p)); return { r: slim(r), warns: CF.fixtureWarnings(r) }; });
run('fixtureWarnings', { r: 'plain' }, () => CF.fixtureWarnings({ list: [], reason: 'tilted', capped: 0.75 }));
run('fixtureWarnings', { r: 'two' }, () => CF.fixtureWarnings({ list: [{ id: 'a', name: 'Vise', at: [1.005, 2.5, -3.14159], depth: 0.126, part: 'shank', fast: true }, { id: 'b', name: 'Clamp', at: [0, 0, 0], depth: 1, part: 'holder', fast: false }, { id: 'c', name: 'Block', at: [0, 0, 0], depth: 1, part: 'cutter' }], capped: 2.345 }));
// ---- checkProgramFixtures
// each program: [pathName, op id, op type, tool name, extra]
const progSpec = {
  basic: [['across', 'o1', 'pocket', 'plain'], ['over', 'o2', 'contour', 'held'], ['near', 'o1', 'pocket', 'plain']],
  withError: [['across', 'o1', 'pocket', 'plain'], ['across', 'o2', 'pocket', 'plain', { error: 'x' }], ['near', 'o3', 'contour', 'big']],
  tilted: [['across', 'o1', 'pocket', 'plain', { frame: { Q: [[1, 0, 0], [0, 1, 0], [0, 0, 1]] } }], ['near', 'o2', 'pocket', 'plain']],
  turn: [['across', 'o1', 'turnrough', 'plain'], ['near', 'o2', 'probe', 'plain']],
  empty: [],
};
const progs = Object.fromEntries(Object.entries(progSpec).map(([k, l]) => [k, l.map(([pn, id, ty, tn, ex]) => mkPath(pn, id, ty, tn, ex || {}))]));
run('progSpec', {}, () => progSpec);
for (const [pn, list] of Object.entries(progs)) for (const [fn, refused] of [['vise', null], ['two', null], ['block', 'sides'], ['thin', null]]) for (const origin of [[0, 0, 0]]) run('checkProgramFixtures', { pn, fn, refused }, () => {
  const paths = list.map((p) => ({ ...p, warnings: [] }));
  const out = CF.checkProgramFixtures(paths, { fixtures: CF.readFixtures ? fixSpecs[fn].map((s) => CF.newFixture(s.kind, s.id, s.more)) : [], origin, groups: OP_GROUPS, segmentsOf: (ps, at) => CP.segments(ps, at), refused });
  return out.map((p) => ({ id: p.op.id, fixture: p.fixture && slim(p.fixture), warnings: p.warnings }));
});
run('checkProgramFixtures', { pn: 'basic', fn: 'none' }, () => { const paths = progs.basic.map((p) => ({ ...p, warnings: [] })); const out = CF.checkProgramFixtures(paths, { fixtures: [], origin: [0, 0, 0], groups: OP_GROUPS, segmentsOf: (ps, at) => CP.segments(ps, at) }); return out.map((p) => ({ id: p.op.id, fixture: p.fixture && slim(p.fixture), warnings: p.warnings })); });
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');

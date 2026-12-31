// The Node oracle for clash-record.js (BimCraft 0.17.0). Writes <out-dir>/clash_record_oracle.json.
//   node tests/oracle_js/clash_record.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { imp, write } from './pure.mjs';
const R = await imp(process.argv[3], 'clash-record.js');
const t = (k, p) => k + (p ? '{' + Object.keys(p).sort().map((x) => x + '=' + p[x]).join(',') + '}' : '');
const out = { rules: [], build: [], diff: [], clean: [], describe: [], runLine: [] };
for (const [set, opts] of [[null, undefined], [null, { tol: 0.02, joined: false, touch: true }], [null, { tol: 'x' }], [{}, undefined], [{ tolerance: 0.05, clearance: 0.1, ignore: { joined: false, sameSystem: true, sameHost: true, touching: 0.01 }, touching: 'warn' }, undefined],
  [{ tolerance: '3', clearance: '2', ignore: { touching: '4' } }, undefined], [{ clearance: -1, ignore: null }, undefined], [{ tolerance: null, ignore: { joined: 0 } }, undefined]]) out.rules.push({ set, opts: opts ?? null, out: R.rulesOf(set, opts) });
const lv = ['L1', 'L2', '', 'L10', 'L2 b'], levels = {}, guids = {};
const mk = (n) => { for (let k = 1; k <= n; k++) { levels[k] = lv[k % 5]; guids[k] = k % 7 === 0 ? null : 'G' + k; } };
mk(1200);
const keysRange = (a, b) => Array.from({ length: b - a + 1 }, (_, i) => a + i);
const def = (v, extra = {}) => ({ value: v, ...extra });
const inputs = [
  { at: '2026-01-02T03:04:05Z', who: 'Ann', ms: 1234.5, files: [{ name: 'a.ifc', size: 1000, mod: '2026-01-01T00:00:00Z', linked: false }], ruleSet: 'Std', rules: R.rulesOf(null),
    checks: [{ a: { def: def('all'), keys: keysRange(1, 30) }, b: { def: def('cls:IfcWall'), keys: keysRange(20, 60) } }], universe: keysRange(1, 80), noShape: [{ key: 3, guid: 'NG3', name: 'No shape three' }, { key: 70, guid: '', name: '' }],
    drawn: keysRange(1, 60).filter((k) => k % 9 !== 0), joined: [[1, 25], [26, 2], [5, 6]], dropped: [{ a: 3, b: 4, why: 'system' }, { a: 9, b: 8, why: 'host' }, { a: 11, b: 12, why: 'touching' }, { a: 1, b: 2, why: 'other' }], tested: 100, found: 7, approved: 2 },
  { at: '2026-02-02T00:00:00Z', ms: -5, checks: [], universe: [], tested: 0, found: 0, approved: 0 },
  { at: 5, who: 'x', ms: 1, checks: [], universe: [1, 2] },
  { who: 'no at', ms: 2, checks: [] },
  { at: '2026-03-03T10:00:00Z', ms: 'abc', ruleSet: 'big', checks: [{ a: { def: def('set:Pipes', { mode: 'any', rules: [{ field: 'p:Pset.A', op: 'eq', value: 5 }, { field: 'c:Cls', op: 'has', value: null }, { field: 'plain', op: 'ne', value: true }] }), keys: keysRange(1, 600) }, b: { def: def('pick', { label: 'Pick' }), keys: keysRange(500, 1200) } }], universe: keysRange(1, 1200), noShape: keysRange(1, 80).map((k) => ({ key: k, guid: k % 2 ? 'NG' + k : '', name: 'name ' + k })), drawn: keysRange(1, 1200), joined: keysRange(1, 599).map((k) => [k, k + 600]), dropped: [], tested: 1e6, found: 12345.678, approved: 0.5 },
];
for (const [i, inp] of inputs.entries()) {
  const drawnArr = inp.drawn || [];
  const arg = { ...inp, drawn: new Set(drawnArr), levelOf: (k) => levels[k], guidOf: (k) => guids[k] };
  const r = R.buildRecord(arg);
  out.build.push({ in: inp, levels, guids: i === 0 || i === 4 ? null : null, out: { record: r.record, keys: r.keys } });
}
out.levels = levels; out.guids = guids;
const recs = out.build.map((b) => b.out.record).filter(Boolean);
const mutate = (r, f) => { const c = JSON.parse(JSON.stringify(r)); f(c); return c; };
const base = recs[0];
const variants = [base, mutate(base, (c) => { c.a = 10; }), mutate(base, (c) => { c.b = 1000; c.rules[0].tol = 0.5; c.rules.push({ kind: 'host' }); c.rules.splice(1, 1); }), mutate(base, (c) => { c.checks[0].a.value = 'cls:IfcDuct'; c.files[0].size = 5; c.files.push({ name: 'b.ifc', size: 1, mod: '', linked: true }); }), mutate(base, (c) => { c.files = []; c.rules = []; })];
for (const [i, p] of variants.entries()) for (const [j, n] of variants.entries()) out.diff.push({ i, j, prev: p, next: n, out: R.diffRecords(p, n) });
out.diff.push({ prev: null, next: base, out: R.diffRecords(null, base) }, { prev: base, next: undefined, out: R.diffRecords(base, undefined) });
const raws = [null, 5, 'x', [], {}, { at: 'x' }, { at: 'x'.repeat(100), who: 5, ms: '12', ruleSet: 'y'.repeat(300), rules: [{ kind: 'hard' }, { kind: 'hard', tol: '2' }, { kind: 'bogus' }, null, 5, { kind: 'touch', tol: null }, { kind: 'host' }, { kind: 'joined' }, { kind: 'system' }, { kind: 'x' }], files: [{ name: 5, size: '9', mod: 'm', linked: 1 }, null, { linked: true }], a: 'q', b: '3', checks: [{ a: { value: 5, n: '2', label: 'L', rules: [{ field: 'f', op: 'eq', value: 3 }, null], mode: 'any' } }, null, { b: { rules: [] , mode: 'zzz' } }], levels: [{ name: 'l', n: 1 }, null], out: { neither: { n: 3, ids: ['a', 5, 'b'.repeat(80)] }, nogeom: { n: 1, ids: [], names: ['n', 5] }, joined: { n: '4', ids: ['j'], pairs: 2 }, host: 7, system: [], zzz: { n: 1 }, touching: { n: 1, ids: 'abc' } }, tested: 1, found: 2, approved: 3,
    diff: [{ code: 'set', side: 'b', from: 1, to: 2 }, { code: 'def', side: 'x' }, { code: 5 }, null, { code: 'rule.tol', kind: 'host', from: 0, to: 1 }, { code: 'file.added', name: 'f.ifc' }, { code: 'rule.added', kind: 'k', to: 'str' }] }];
for (const r of raws) out.clean.push({ raw: r, out: R.cleanRecord(r) });
for (const r of [...recs, ...variants.slice(1), out.clean[6].out].filter(Boolean)) out.describe.push({ rec: r, left: R.leftOut(r), d: R.describeRecord(r, t), csv: R.recordCsv(r, t) });
out.runLine.push(...[null, undefined, {}, { at: '2026-01-02T03:04:05Z' }, { at: '2026-01-02T03:04:05Z', ruleSet: 'Std' }, { at: '' }].map((r) => ({ rec: r ?? null, out: R.runLine(r) })));
write(process.argv[2], 'clash_record_oracle.json', out);

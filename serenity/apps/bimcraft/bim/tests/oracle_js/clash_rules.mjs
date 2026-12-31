// The Node oracle for clash-rules.js (BimCraft 0.17.0). Writes <out-dir>/clash_rules_oracle.json.
//   node tests/oracle_js/clash_rules.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { imp, write } from './pure.mjs';
const R = await imp(process.argv[3], 'clash-rules.js');
const K = await imp(process.argv[3], 'clash.js');
const out = { clean: [], lists: [], io: [], soft: [], tri: [], run: [] };
// ---- cleaning, list operations, import / export
const raws = [null, 5, 'x', [], {}, { name: '' }, { name: '  \t ' }, { name: 'A' }, { name: ' Spaced\u0001name\n', note: 'n'.repeat(500), pairs: [{ a: 'cls:IfcWall', b: 'all' }, { a: 'all', b: 'cls:IfcWall' }, { a: '', b: 'x' }, null, { a: 'set:S', b: 'cls:IfcBeam' }, 5], tolerance: '0,5', clearance: '2.5', ignore: { sameSystem: true, sameHost: 1, joined: false, touching: '0,02' }, touching: 'warn' },
  { name: 'Big', tolerance: 5000, clearance: -3, ignore: 'no', touching: 'x' }, { name: 'Nulls', tolerance: null, clearance: '', ignore: { touching: null, joined: null } }, { name: 'Arr', pairs: Array.from({ length: 80 }, (_, i) => ({ a: 'a' + i, b: 'b' + i })) }, { name: 'N'.repeat(120), tolerance: [3], clearance: true }, { name: 'Obj', tolerance: {}, clearance: 'abc', ignore: [] }];
for (const r of raws) out.clean.push({ raw: r, out: R.cleanRuleSet(r) });
const L = R.cleanRuleSets([...raws, { name: 'A', note: 'dupe' }, { name: 'Z' }]);
out.lists.push({ what: 'cleanRuleSets', in: [...raws, { name: 'A', note: 'dupe' }, { name: 'Z' }], out: L });
out.lists.push({ what: 'many', out: R.cleanRuleSets(Array.from({ length: 250 }, (_, i) => ({ name: 'S' + i }))).length });
const tryit = (f) => { try { return { ok: f() }; } catch (e) { return { err: e.key || e.message }; } };
const sets = [{ name: 'Set1' }, { name: 'Set2', clearance: 1 }, { name: 'Set1 copy' }];
const ups = [[sets, { name: 'Set3' }, undefined], [sets, { name: 'Set1', note: 'changed' }, undefined], [sets, { name: 'Set2' }, 'Set1'], [sets, { name: 'Renamed' }, 'Set1'], [sets, { name: '' }, undefined], [sets, { name: 'New' }, 'Missing'], [sets, { name: 'Set1' }, 'Set1'], [[], { name: 'Only' }, null]];
for (const [l, s, was] of ups) out.lists.push({ what: 'upsert', in: { list: R.cleanRuleSets(l), set: s, was: was ?? null }, out: tryit(() => R.upsertRuleSet(R.cleanRuleSets(l), s, was === undefined ? undefined : { was })) });
const cl = R.cleanRuleSets(sets);
for (const n of ['Set1', 'Set2', 'Nope', 'Set1 copy']) out.lists.push({ what: 'copy', name: n, list: cl, out: R.copyRuleSet(cl, n) });
out.lists.push({ what: 'copy twice', out: R.copyRuleSet(R.copyRuleSet(cl, 'Set1'), 'Set1') });
for (const n of ['Set1', 'Nope']) out.lists.push({ what: 'remove', name: n, list: cl, out: R.removeRuleSet(cl, n) });
const full = R.cleanRuleSets(raws);
out.io.push({ what: 'export all', list: full, text: R.exportRuleSets(full) }, { what: 'export names', list: full, names: ['A', 'Big'], text: R.exportRuleSets(full, ['A', 'Big']) }, { what: 'export none', list: [], text: R.exportRuleSets([]) });
const text = R.exportRuleSets(full);
const mixed = JSON.stringify({ format: 'cadcraft-clash-rules', version: 1, sets: [{ name: 'A', note: 'imported' }, { name: 'Fresh' }, null, { name: '' }, { name: 'Big', tolerance: 1 }, { name: 'A', note: 'again' }] });
const srcs = [text, mixed, 'not json', '{"format":"x","sets":[]}', '{"format":"cadcraft-clash-rules","sets":5}', 'null', '[]', '', 'x'.repeat(2000001), null, 5];
for (const src of srcs) for (const onClash of ['rename', 'replace', 'skip', undefined, 'other']) out.io.push({ what: 'import', src: typeof src === 'string' && src.length > 100000 ? { repeat: src.length } : src, onClash: onClash ?? null, list: cl, out: R.importRuleSets(src, cl, onClash === undefined ? undefined : { onClash }) });
// ---- soft clashes on real boxes
const cube = (key, x0, y0, z0, x1, y1, z1) => {
  const p = (x, y, z) => [x, y, z], q = (a, b, c, d) => [...a, ...b, ...c, ...a, ...c, ...d];
  const t = [q(p(x0, y0, z0), p(x0, y1, z0), p(x1, y1, z0), p(x1, y0, z0)), q(p(x0, y0, z1), p(x1, y0, z1), p(x1, y1, z1), p(x0, y1, z1)), q(p(x0, y0, z0), p(x1, y0, z0), p(x1, y0, z1), p(x0, y0, z1)), q(p(x1, y0, z0), p(x1, y1, z0), p(x1, y1, z1), p(x1, y0, z1)), q(p(x1, y1, z0), p(x0, y1, z0), p(x0, y1, z1), p(x1, y1, z1)), q(p(x0, y1, z0), p(x0, y0, z0), p(x0, y0, z1), p(x0, y1, z1))].flat();
  return { key, box: [x0, y0, z0, x1, y1, z1], tris: new Float32Array(t) };
};
const els = (list) => list.map((e) => ({ key: e.key, box: e.box, tris: [...e.tris] }));
const A = [cube(1, 0, 0, 0, 1, 1, 1), cube(2, 5, 0, 0, 6, 1, 1), cube(3, 0, 5, 0, 1, 6, 1), cube(4, 10, 10, 0, 11, 11, 1)];
const B = [cube(11, 1.3, 0, 0, 2.3, 1, 1), cube(12, 6.05, 0, 0, 7, 1, 1), cube(13, 0.5, 0.5, 0.5, 1.5, 1.5, 1.5), cube(14, 1, 5, 0, 2, 6, 1), cube(15, 3, 3, 0, 4, 4, 1), cube(16, 0, 6.4, 0.3, 1, 7, 1.3), cube(17, 11.5, 10.2, 0.4, 12.5, 11.2, 1.4), cube(1, 20, 20, 20, 21, 21, 21)];
const rowOf = (c) => ({ ...c });
for (const clearance of [0, -1, 0.1, 0.5, 1, 2, 10]) for (const useSkip of [false, true]) for (const stopAt of [0, 2]) {
  const skipPairs = useSkip ? [[1, 11], [3, 16]] : null;
  const hard = K.clashes(A, B, { tolerance: 0 });
  let n = 0;
  const shouldStop = stopAt ? () => ++n > stopAt : null;
  const skipFn = skipPairs ? (x, y) => skipPairs.some(([p, q]) => (p === x && q === y) || (p === y && q === x)) : null;
  out.soft.push({ clearance, skip: skipPairs, stopAt, A: els(A), B: els(B), hard: hard.map(rowOf), out: R.softClashes(A, B, { clearance, skip: skipFn, hard, shouldStop }) });
}
// the same with a hostile element: NaN corner, no triangles, a partial triangle
const odd = [cube(31, 0, 0, 0, 1, 1, 1), { key: 32, box: [1.2, 0, 0, 2.2, 1, 1], tris: new Float32Array([1.2, 0, 0, 2.2, 0, 0, 2.2, 1, 0, 1.2, 0, 0, NaN, 1, 0]) }, { key: 33, box: [1.2, 2, 0, 1.4, 2.4, 0.2], tris: new Float32Array([]) }, { key: 34, box: [NaN, 0, 0, 1, 1, 1], tris: new Float32Array(cube(34, 1.1, 0.1, 0, 1.6, 0.6, 0.5).tris) }];
out.soft.push({ clearance: 1, skip: null, stopAt: 0, A: els(odd.slice(0, 1)), B: els(odd.slice(1)), hard: [], out: R.softClashes(odd.slice(0, 1), odd.slice(1), { clearance: 1, hard: [] }) });
// pointTri is private: exercised through softClashes above. gapBox / surfaceGap likewise.
// ---- runRuleSet with a deterministic engine
const grid = []; for (let k = 1; k <= 24; k++) grid.push(cube(k, (k % 6) * 2.4, Math.floor(k / 6) * 2.4, 0, (k % 6) * 2.4 + 1, Math.floor(k / 6) * 2.4 + 1, 1));
out.run.push({ grid: els(grid) });
const cats = { all: grid.map((e) => e.key), 'cls:IfcWall': grid.filter((e) => e.key % 2 === 0).map((e) => e.key), 'cls:IfcBeam': grid.filter((e) => e.key % 3 === 0).map((e) => e.key), 'set:S': [1, 5, 9, 13], empty: [] };
out.run[0].cats = cats;
const engine = (A, B, o) => { const rows = []; for (const a of A) for (const b of B) { if (a.key === b.key) continue; if ((a.key * 7 + b.key * 3) % 5 !== 0) continue; if (o.skip && o.skip(a.key, b.key)) continue; const s = a.key + b.key; rows.push({ a: a.key, b: b.key, point: [a.key, b.key, 0], depth: (s % 7) / 100 + 0.001, ...(o.touch && s % 4 === 0 ? { touch: true } : {}) }); } return rows; };
const sys = (k) => (k % 3 === 0 ? 'S1' : k % 3 === 1 ? 'S2' : null), host = (k) => (k % 5 === 0 ? k + 1 : k % 7 === 0 ? k - 1 : null);
const rsets = [
  { name: 'r1', pairs: [{ a: 'all', b: 'cls:IfcWall' }, { a: 'cls:IfcBeam', b: 'set:S' }], tolerance: 0.01 },
  { name: 'r2', pairs: [{ a: 'all', b: 'all' }], clearance: 0.9, ignore: { sameSystem: true, sameHost: true, joined: true, touching: 0.03 }, touching: 'warn' },
  { name: 'r3', pairs: [{ a: 'all', b: 'empty' }, { a: 'cls:IfcWall', b: 'cls:IfcBeam' }, { a: 'x', b: 'y' }], clearance: 2, ignore: { joined: false }, touching: 'warn' },
  { name: 'r4', pairs: [{ a: 'cls:IfcWall', b: 'cls:IfcWall' }], ignore: { touching: 0.05, sameHost: true } }, { name: 'r5', pairs: [] },
];
for (const rs of rsets) for (const stopAfter of [0, 1]) {
  const checked = [], dropped = [], prepared = []; let n = 0;
  const env = { keysOf: (c) => cats[c] || [], prepare: (ka, kb, joined) => { prepared.push({ ka, kb, joined }); const f = (ks) => grid.filter((e) => ks.includes(e.key)); return { A: f(ka), B: f(kb), skip: joined ? (x, y) => (x + y) % 9 === 0 : null }; }, clashes: engine,
    systemOf: sys, hostOf: host, stop: stopAfter ? () => n++ >= stopAfter : undefined, checked: (c) => checked.push({ a: c.a, b: c.b, ka: c.ka, kb: c.kb }), dropped: (c, why) => dropped.push({ a: c.a, b: c.b, depth: c.depth, kind: c.kind ?? null, why }) };
  const res = await R.runRuleSet(rs, env);
  out.run.push({ rs, stopAfter, out: res, checked, dropped, prepared });
}
write(process.argv[2], 'clash_rules_oracle.json', out);

// Node oracle for res-roofshape.js (readShape, shapeText, enclosingRect, clipBand, polyArea) and the text rules of classify-propose.js (BimCraft
// 0.17.0): writes data/fp19b1_g_oracle.json.  node tests/fp19b1_g_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
// classify-propose.js's own helpers are not exported, so they are run from its source text (the same lines, evaluated here).
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const R = await import(pathToFileURL(path.join(APP, 'res-roofshape.js')).href);
const src = fs.readFileSync(path.join(APP, 'classify-propose.js'), 'utf8');
const line = (re) => src.split('\n').find((l) => re.test(l)).replace(/\/\/ .*$/, '').replace(/^export /, '');
const mk = new Function(`${line(/^const plain =/)}\n${line(/^const address =/)}\n${line(/^export const proposalKey/)}\n${line(/^export const splitKey/)}\nreturn { plain, address, proposalKey, splitKey };`);
const C = mk();
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const run = (fn, args, f) => { let out; try { out = { ok: clean(f(...args)) }; } catch (e) { out = { throws: String(e.message) }; } cases.push({ fn, args: clean(args), out }); };
const raws = [null, {}, { kind: 'x' }, { kind: 'barrel' }, { kind: 'barrel', rise: '2000', springs: 'short', barsAlong: 3, barW: '', barD: null }, { kind: 'mansard', lower: 'abc', upper: 15.5, brk: 0 },
  { kind: 'profile', profile: 'p1', flip: 'T', section: [[0, 0], [1000, 500], [2000, 900]], width: 4000, gone: 1 },
  { kind: 'profile', profile: 7, flip: '.t.', section: '{"p":[[0,0],[10,20]],"w":99}' }, { kind: 'profile', flip: true, section: { p: [[0, 1], [5, 'x']] } },
  { kind: 'profile', flip: 'yes', section: '[[0,0]]', width: '12' }, { kind: 'profile', section: 'not json', width: null }, { kind: 'profile', section: [[0, 0], [1, 2]], width: '' },
  { kind: 'barrel', rise: Infinity }, { kind: 'barrel', rise: true }, { kind: 'mansard', brk: ' 12 ' }];
for (const r of raws) { run('readShape', [r], R.readShape); run('shapeText', [R.readShape(r)], R.shapeText); }
const SQ = [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], TRI = [[0, 0], [5000, 0], [1000, 4000]], ROT = [[0, 0], [3000, 3000], [0, 6000], [-3000, 3000]];
const L = [[0, 0], [6000, 0], [6000, 2000], [2000, 2000], [2000, 5000], [0, 5000]], DEG = [[0, 0], [0, 0], [0, 0]], LINE = [[0, 0], [1000, 0], [2000, 0]];
for (const P of [SQ, TRI, ROT, L, DEG, LINE, [], [[1, 1]], [[0, 0], [10, 0], [10, 0.05], [0, 0.05]]]) { run('enclosingRect', [P], R.enclosingRect); run('polyArea', [P], R.polyArea); }
for (const [P, ax, lo, hi] of [[SQ, 0, 1000, 3000], [SQ, 1, -5, 1500], [TRI, 0, 500, 2500], [L, 0, 1000, 4000], [ROT, 1, 1000, 5000], [SQ, 0, 5000, 6000], [SQ, 0, 0, 4000], [SQ, 1, 3000, 3000]]) {
  const f = ax === 0 ? (p) => p[0] : (p) => p[1];
  cases.push({ fn: 'clipBand', args: [P, ax, lo, hi], out: { ok: clean(R.clipBand(P, f, lo, hi)) } });
}
const texts = ['', ' ', 'a', '  a \t\n b  ', 'x\u0000y\u007fz', 'a\u00a0\u2003b\ufeffc', 'a\u0085b', 'long '.repeat(80), 'é€'.repeat(30), '\u2028a\u2029', null, undefined, 42];
for (const t of texts) for (const n of [5, 60, 200]) run('plain', [t === undefined ? null : t, n], (s, k) => C.plain(s === null && t === undefined ? undefined : s, k));
const urls = ['https://example.org/x', 'http://example.org', ' https://a.b/c ', 'https://', 'https://a b', 'https://a<b', 'https://a"b', "https://a'b", 'https://a\\b', 'https://' + 'a'.repeat(500), 'https://' + 'a'.repeat(501), 'https://' + 'a'.repeat(300), 'https://é.example/ü', 'HTTPS://x.y', null, 5, 'https://a\u00a0b'];
for (const u of urls) run('address', [u], C.address);
for (const [s, g] of [['uniclass', 'abc'], ['', ''], ['a|b', 'c']]) { run('proposalKey', [{ system: s, guid: g }], C.proposalKey); }
for (const k of ['uniclass|abc', 'nobar', '|x', 'a|b|c', '', 'a|', null, 12]) run('splitKey', [k], C.splitKey);
fs.writeFileSync(path.join(OUT, 'fp19b1_g_oracle.json'), JSON.stringify({ cases }));
console.log('cases', cases.length, cases.filter((c) => c.out.throws).length, 'throw');

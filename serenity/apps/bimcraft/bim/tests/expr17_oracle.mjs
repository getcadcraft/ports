// Node oracle for expr.js 0.17.0 (parse with and without lookup, evaluate, literal, formatNumber, renameIn, renameInLookups, lookupsIn).
//   node tests/expr17_oracle.mjs <out-json> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3] || '.'), APP = path.join(REL, 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
(await imp('i18n.js')).init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const X = await imp('expr.js');
const num = (v) => (typeof v === 'number' && !Number.isFinite(v) ? { nonfinite: String(v) } : v);
const shape = (n) => { if (!n) return n; const o = { k: n.k }; for (const [k, v] of Object.entries(n)) { if (k === 'k') continue; o[k] = Array.isArray(v) ? v.map(shape) : v && typeof v === 'object' ? shape(v) : num(v); } return o; };
const srcs = [
  '1+2*3', '2in', '1 1/2in', '1/2in', "3' 6\"", "3'6\"", '1ft 6 1/2in', "3' 6 1/2\"", 'w + 1/2in', '1/2', '2/0in', '1/0in', '3 3/2in', '4^1/2in', '4/1/2in', '1/2in^2', "5'", '5\'', "5' x", '10mm', '90deg', '90°', '1rad', '0.5rad',
  '1 > 2 or 3 > 2', '1 and 0', 'not 0', 'not(1)', 'not and', 'and', 'or + 1', 'not - 1', 'not not 1', 'a and b or c', 'if(a > 1 and b, 10, 20)', 'not a and b',
  'p1.x + p2.y', 'p12.z*2', 'p123.x', 'p2.w', 'p2.xy', 'p0.x', 'P2.x', 'sin(30) + cos(60)', 'lookup("T","C",1)', 'LOOKUP("T","C",1)', 'lookup (a)', '"abc"', 'a "b"', 'x$y', '1 +', '(1', '1)', 'foo(1)', 'max()', 'round(1,2,3)', 'pow(2)', '', '   ', '1 / 0', '2 ^ 10000', '-2^2', '2^-2', '1e3', '1e', '.5', '5.', '1.5.2', 'ln(0)', 'sqrt(-1)', 'tan(90)', 'a b', 'min(1,2,3) + max(4,5)',
  '((((((((((((((((((((((((((((((((((((((((((((((((((((1))))))))))))))))))))))))))))))))))))))))))))))))))))', '(' .repeat(120) + '1' + ')'.repeat(120), 'a'.repeat(1001), '1'.repeat(1000), '1  2', '2 3', "1 'x", '12 in', '12 "', '12 \'', '1 ft', '7 deg', '7 °', 'x°', '3 1/2', 'a/2in', '2 * 1/2in', '1/2in/2', '1 - 1/2in', '(1/2)in',
];
const lsrcs = [
  'lookup("Pipe","OD",DN)', 'lookup("Pipe", "OD", DN, "exact")', 'lookup("Pipe","OD","x")', 'lookup("Pipe","OD",DN+1)', 'lookup("Pipe","OD",word)', 'lookup("Pipe","OD",word,DN)', 'lookup(Pipe,"OD",1)', 'lookup("Pipe",OD,1)', 'lookup("Pipe","OD")', 'lookup("Pipe")', 'lookup()', 'lookup("Pipe","OD",1', 'lookup("a""b","OD",1)', 'lookup("a""b","O""D",1) + lookup("T","C",2)',
  'lookup("T","C",1,)', 'lookup("T","C",,1)', '"x"', '1 + "x"', 'lookup("abc"', 'lookup("abc""', 'lookup("a","b","c""', 'lookup("T","C",1) * lookup("t","c",2+lookup("U","D",3))', 'if(lookup("T","C",1) > 2, 1, 2)', 'Lookup("T","C",1)', 'lookup("T","C",1) and 1', 'lookup("T","C",D1 > 2)', 'lookup("T","C",word and 1)',
  'p2.x + lookup("T","C",p1.y)', '2in + lookup("T","C",1/2in)', '"unterminated',
];
const vals = { a: 2, b: 0, c: 5, w: 10, DN: 50, D1: 3, 'p1.x': 1, 'p2.x': 2, 'p2.y': 3, 'p1.y': 7, 'p12.z': 4, x: 1, word: 9 };
const words = ['word'];
const cases = [];
const run = (src, opts, names) => {
  const o = { src, lookup: !!opts, names: names || null, words: opts ? words : [] };
  const p = X.parse(src, names, opts ? { lookup: true, words } : {});
  if (!p.ok) { o.err = p.error; o.pos = p.pos; cases.push(o); return; }
  o.uses = p.uses; o.ast = shape(p.ast);
  try { o.value = num(X.evaluate(p.ast, vals, opts ? { lookup: (n, ev) => 100 + n.keys.reduce((s, k) => s + (k.k === 'str' ? k.v.length : k.k === 'var' ? 1000 : ev(k)), 0) } : {})); } catch (e) { if (!(e instanceof X.ExprError)) throw e; o.eerr = e.message; o.epos = e.pos; }
  if (opts) o.lookups = X.lookupsIn(p.ast).map((n) => [n.table.v, n.column.v, n.keys.length]);
  cases.push(o);
};
for (const s of srcs) { run(s, false, null); run(s, true, null); run(s, false, ['a', 'b', 'c', 'w', 'p1.x', 'p2.x', 'p2.y', 'p12.z']); }
for (const s of lsrcs) { run(s, true, null); run(s, false, null); run(s, true, ['DN', 'D1', 'word', 'p1.y', 'p2.x']); }
const lit = [], fmt = [], ren = [], renl = [], nameChecks = [];
for (const s of ['300', '-2', '2in', '1 1/2in', '3+4', 'w', '--2', '-pi', 'pi', '+5', '', 'a b', "3' 6\""]) lit.push([s, X.literal(s)]);
for (const v of [0, -0, 1, 1.5, 1 / 3, 123456789.123456789, 1e21, 1e-7, NaN, Infinity, -Infinity, 0.1 + 0.2, 38.1, 1e-300]) fmt.push([num(v) && (Number.isFinite(v) ? v : String(v)), X.formatNumber(v)]);
for (const [s, f, t] of [['w*2 + 25mm + width', 'w', 'x'], ['and * 2 + and', 'and', 'AND'], ['a and b', 'and', 'AND'], ['not not a', 'not', 'NOT'], ['lookup("T","w",w) + w', 'w', 'x'], ['lookup("w","w",w2) + w', 'w', 'x'], ['2in + w', 'in', 'x'], ["3' 6\" + ft", 'ft', 'foot'], ['1.5w + w', 'w', 'v'], ['lookup("T","C"', 'T', 'U'], ['LOOKUP ("T","C",C)', 'C', 'D'], ['x   +"a b" + lookup("a b","c",x)', 'x', 'y'], ['p2.x + p2.xy', 'p2.x', 'p3.x'], ['é + w', 'w', 'z'], ['😀 w', 'w', 'z']]) ren.push([s, f, t, X.renameIn(s, f, t)]);
for (const [s, t, c, to] of [['lookup("Pipe","OD",DN)', 'pipe', null, 'Tube'], ['lookup("Pipe","OD",DN) + lookup("Other","OD",1)', 'Pipe', null, 'A"B'], ['lookup("Pipe","OD",DN)', 'Pipe', 'od', 'Outside'], ['lookup("Pipe","OD",DN) + lookup("Pipe","ID",DN)', 'Pipe', 'ID', 'Inner'], ['DN + 1', 'Pipe', null, 'x'], ['lookup("Pipe","OD"', 'Pipe', null, 'x'], ['lookup("é😀","OD",1) + lookup("é😀","OD",2)', 'é😀', null, 'Z'], ['lookup("Pipe","OD","Pipe")', 'Pipe', null, 'Q']]) renl.push([s, t, c, to, X.renameInLookups(s, c === null ? { table: t, to } : { table: t, column: c, to })]);
fs.writeFileSync(process.argv[2], JSON.stringify({ vals, words, cases, lit, fmt, ren, renl }));
console.log(cases.length, 'cases');

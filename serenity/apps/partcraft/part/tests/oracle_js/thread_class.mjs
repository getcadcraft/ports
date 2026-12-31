// Node oracle for thread-class.js (0.17.0).
//   node tests/oracle_js/thread_class.mjs <partcraft-0.17.0>/app > tests/data/thread_class_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const T = await import(pathToFileURL(path.join(appDir, 'thread-class.js')).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const texts = ['6g', '6h', '4h', '6e', '8g', '6f', '3h', '9g', '2g', '10g', '6H', '5H', '7H', '6G', '4H', '8H', '9H', '3H', '4g6g', '6g4g', '6g8g', '5H6H', '4H6G', '4g6h', '6g5g', '6x', 'g6', '', ' 6g ', '6', '6gg', '66g', '4g6', '6G6G', null, 42, '6g\n', '٤g', '6ǵ'];
const out = { classList: T.classList(), lists: [T.SHAFT_CLASSES, T.BORE_CLASSES], parse: [], for: [], limits: [], corners: [] };
for (const t of texts) out.parse.push({ t, r: jn(T.parseClass(t)) });
for (const t of texts) for (const ext of [true, false]) out.for.push({ t, ext, r: jn(T.classFor(t, ext)) });
const ds = [1, 2.5, 6, 10, 16, 24, 100, 0, -3, NaN];
const ps = [0.25, 0.5, 0.8, 1, 1.5, 2, 3, 6, 0, -1, NaN];
const cs = ['6g', '6h', '4h', '6e', '8g', '6f', '4g6g', '6H', '5H', '7H', '6G', '4H6G', 'x'];
let n = 0;
for (const d of ds) for (const p of ps) for (const c of cs) for (const ext of [true, false]) {
  if (!(d > 0 && p > 0) && (n++ % 7)) continue;
  const lim = T.classLimits(d, p, c, ext);
  const row = { d, p, c, ext, lim: jn(lim) };
  if (lim && (n++ % 2 === 0)) for (const shift of [0, 0.05]) row['corners' + shift] = jn(T.classCorners(d, p, lim, shift));
  out.limits.push(jn(row));
}
console.log(JSON.stringify(out));

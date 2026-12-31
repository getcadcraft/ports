// Node oracle for weld-order.js (0.17.0): orderJoints, moveJoint and orderCsv.
//   node tests/oracle_js/weld_order.mjs <partcraft-0.17.0>/app > tests/data/weld_order_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.message) }; } };
const W = await imp('weld-order.js');
const J = (spec) => spec.split(' ').map((s) => ({ key: s.replace('!', ''), on: !s.endsWith('!') }));
const sets = ['a b c d', 'a b! c d', 'a! b! c!', 'a', '', 'a b c d e f'];
const orders = [undefined, null, [], ['c'], ['c', 'a'], ['d', 'zz', 'b'], ['b', 'b', 'a'], ['a!'], ['zz'], ['d', 'c', 'b', 'a'], 'x'];
const out = { order: [], move: [], csv: [] };
for (const s of sets) for (const o of orders) { const joints = J(s); out.order.push({ joints, order: o ?? null, undef: o === undefined, r: jn(W.orderJoints(joints, o)) }); }
// a joint list with a repeated key and one without a key
const odd = [{ key: 'a', on: true, n: 1 }, { key: 'a', on: true, n: 2 }, { on: true, n: 3 }, { key: 1, on: true }, { key: '1', on: true }];
for (const o of [undefined, ['a'], [1], ['1', 1]]) out.order.push({ joints: odd, order: o ?? null, undef: o === undefined, r: jn(W.orderJoints(odd, o)) });
for (const s of sets) for (const o of orders.slice(0, 8)) for (const key of ['a', 'c', 'zz']) for (const by of [-1, 1, 0, -3]) for (const most of [undefined, 3]) {
  const joints = J(s);
  out.move.push({ joints, order: o ?? null, undef: o === undefined, key, by, most: most ?? null, r: tryit(() => W.moveJoint(o, joints, key, by, most)) });
}
const words = { n: 'No.', kind: 'Kind', a: 'A', b: 'B', length: 'Length, mm', size: 'Size', process: 'Process' };
const rowsets = [[], [{ n: 1, kind: 'fillet', a: 'x', b: 'y', length: 10.5, size: 3 }], [{ n: 1, kind: '=SUM(A1)', a: '+1', b: '-2', length: '@x', size: '\tt' }, { n: 2, kind: 'a,b', a: 'say "hi"', b: 'l1\nl2', length: null, size: undefined, process: 'MIG' }], [{ n: 1, kind: '\r', a: 0, b: false, length: NaN, size: [1, 2], process: '' }], [{ n: 3 }, { n: 4, process: 'TIG' }]];
for (const rows of rowsets) for (const w of [words, { n: 'a,b' }, {}]) out.csv.push({ rows: jn(rows), words: w, r: W.orderCsv(rows, w) });
console.log(JSON.stringify(out));

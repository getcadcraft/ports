// Node oracle for path-runs.js (0.17.0): 2D sketches (JSON) and 3D sketches (built from an op list, replayed by the Rust test).
//   node tests/oracle_js/path_runs_oracle.mjs <partcraft-0.17.0>/app > tests/data/path_runs_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const I18N = await import(pathToFileURL(path.join(appDir, 'i18n.js')).href);
I18N.init({ locale: 'en', strings: {} });
const R = await import(pathToFileURL(path.join(appDir, 'path-runs.js')).href);
const S3 = await import(pathToFileURL(path.join(appDir, 'sketch3d.js')).href);
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const clone = (x) => JSON.parse(JSON.stringify(x));
const run = (fn) => { try { return { ok: J(fn()) }; } catch (e) { return { err: String(e && e.message) }; } };
const P = (id, x, y) => ({ id, type: 'point', x, y });
const L = (id, a, b, c) => ({ id, type: 'line', p1: a, p2: b, ...(c ? { construction: true } : {}) });
const sk2 = {
  square: [P('P1', 0, 0), P('P2', 10, 0), P('P3', 10, 10), P('P4', 0, 10), L('L1', 'P1', 'P2'), L('L2', 'P2', 'P3'), L('L3', 'P3', 'P4'), L('L4', 'P4', 'P1')],
  openL: [P('P1', 0, 0), P('P2', 10, 0), P('P3', 10, 10), L('L1', 'P1', 'P2'), L('L2', 'P2', 'P3')],
  tee: [P('P1', 0, 0), P('P2', 10, 0), P('P3', 20, 0), P('P4', 10, 10), L('L1', 'P1', 'P2'), L('L2', 'P2', 'P3'), L('L3', 'P2', 'P4')],
  twoChains: [P('P1', 0, 0), P('P2', 5, 0), P('P3', 7, 0), P('P4', 12, 3), P('P5', 30, 30), P('P6', 31, 30), L('L1', 'P1', 'P2'), L('L2', 'P3', 'P4'), L('L3', 'P5', 'P6')],
  withArc: [P('P1', 0, 0), P('P2', 10, 0), P('P3', 10, 10), P('P4', 15, 5), P('P5', 20, 5), P('C1', 10, 5),
    L('L1', 'P1', 'P2'), { id: 'A1', type: 'arc', c: 'C1', s: 'P2', e: 'P3' }, { id: 'A2', type: 'arc', c: 'C1', s: 'P3', e: 'P2' }, L('L2', 'P3', 'P4'), L('L3', 'P4', 'P5')],
  tangentArc: [P('P1', 0, 0), P('P2', 10, 0), P('P3', 15, 5), P('P4', 15, 15), P('C', 10, 5), L('L1', 'P1', 'P2'), { id: 'A1', type: 'arc', c: 'C', s: 'P2', e: 'P3' }, L('L2', 'P3', 'P4')],
  circle: [P('C', 0, 0), { id: 'O1', type: 'circle', c: 'C', r: 4 }, P('P1', 9, 0), P('P2', 9, 3), L('L1', 'P1', 'P2')],
  construction: [P('P1', 0, 0), P('P2', 10, 0), P('P3', 10, 10), L('L1', 'P1', 'P2'), L('L2', 'P2', 'P3', true), L('L3', 'P1', 'P3', true), L('L4', 'P3', 'P1')],
  spline: [P('P1', 0, 0), P('P2', 5, 4), P('P3', 10, 0), P('P4', 15, -3), P('P5', 20, 0), { id: 'S1', type: 'spline', pts: ['P1', 'P2', 'P3', 'P4'], degree: 3 }, L('L1', 'P4', 'P5'),
    { id: 'S2', type: 'spline', pts: ['P1', 'P2', 'P3', 'P4', 'P5'], degree: 3, closed: true }],
  hostile: [P('P1', 0, 0), P('P2', 0, 0), L('L1', 'P1', 'P2'), { id: 'L2', type: 'line', p1: 'P1', p2: 'P1' }, { id: 'X', type: 'text' }, { id: 'M', type: 'line', p1: 'P1', p2: 'NOPE' }],
  noEnts: [], hairpin: [P('P1', 0, 0), P('P2', 10, 0), P('P3', 0, 1e-9), L('L1', 'P1', 'P2'), L('L2', 'P2', 'P3')],
};
const sketch2 = (n) => ({ entities: clone(sk2[n]), constraints: [] });
const cases = [];
const K = (op, args, fn) => cases.push({ op, args: J(args), out: run(fn) });
for (const n of Object.keys(sk2)) {
  const sk = sketch2(n), ids = sk.entities.filter((e) => e.type !== 'point').map((e) => e.id);
  K('is3d', [n], () => R.is3d(sk));
  K('describe', [n], () => R.describe(sk));
  K('usableIds', [n], () => R.usableIds(sk));
  for (const id of [...ids, 'ZZ']) { K('tangentRun', [n, id], () => R.tangentRun(sk, id)); K('wholeChain', [n, id], () => R.wholeChain(sk, id)); }
  K('orderIds', [n, ids], () => R.orderIds(sk, ids));
  K('orderIds', [n, [...ids].reverse()], () => R.orderIds(sk, [...ids].reverse()));
  K('orderIds', [n, ids.filter((_, i) => i % 2 === 0)], () => R.orderIds(sk, ids.filter((_, i) => i % 2 === 0)));
  K('checkPath', [n], () => R.checkPath(R.describe(sk)));
  K('picked', [n, [], 's'], () => R.picked([], 's', sk));
  K('picked', [n, [{ sketch: 's' }], 's'], () => R.picked([{ sketch: 's' }], 's', sk));
  K('picked', [n, [{ sketch: 's', entities: [...ids, 'GONE', ids[0]] }, null, { sketch: 'o' }], 's'], () => R.picked([{ sketch: 's', entities: [...ids, 'GONE', ids[0]] }, null, { sketch: 'o' }], 's', sk));
  const items = [{ sketch: 'a' }, { sketch: 's', entities: ids.slice(0, 1) }, { sketch: 'b', entities: ['X'] }];
  for (const [add, rem] of [[ids, []], [[], ids.slice(0, 1)], [ids.slice(1, 3), []], [[], ids], [ids.slice(0, 2), ids.slice(1, 2)], [['GONE'], []]])
    K('withCurves', [n, items, 's', add, rem], () => R.withCurves(clone(items), 's', sk, add, rem));
  K('withCurves', [n, [], 's', ids, []], () => R.withCurves(undefined, 's', sk, ids, []));
}
for (const curves of [[], [{ id: 'a', ends: [[0, 0], [1, 0]] }], [{ id: 'a', ends: [[0, 0], [1, 0]] }, { id: 'b', ends: [[1, 0], [2, 0]] }, { id: 'c', ends: [[1, 0], [1, 1]] }],
  [{ id: 'a', ends: [[0, 0], [1, 0]] }, { id: 'b', ends: [[5, 0], [6, 0]] }, { id: 'c', ends: [[1.5, 0], [4, 0]] }], [{ id: 'a', ends: [] }, { id: 'b', ends: [[0, 0, 0], [1, 0, 0]] }],
  [{ id: 'a', ends: [[0, 0], [1, 0]] }, { id: 'b', ends: [[1, 0], [0, 0]] }], [{ id: 'a', ends: [[1e9, 0], [1e9, 1]] }, { id: 'b', ends: [[1e9 + 100, 0], [1e9, 1]] }]])
  K('checkPath', ['raw', curves], () => R.checkPath(curves));
// 3D sketches: ops replayed by the Rust test
const ops3 = {
  tri: [['p', 0, 0, 0], ['p', 10, 0, 0], ['p', 10, 10, 0], ['l', 'P1', 'P2'], ['l', 'P2', 'P3'], ['l', 'P3', 'P1']],
  mixed: [['p', 0, 0, 0], ['p', 10, 0, 0], ['p', 10, 10, 5], ['p', 20, 10, 5], ['p', 0, 0, 20], ['p', 5, 5, 20], ['p', 5, 10, 2], ['p', 30, 30, 30], ['p', 31, 30, 30],
    ['l', 'P1', 'P2'], ['s', ['P2', 'P3', 'P4', 'P7']], ['a', 'P1', 'P5', 'P6', [0, 0, 1]], ['o', 'P8', 2, [0, 0, 1]], ['l', 'P8', 'P9', true], ['l', 'P2', 'P7']],
  open: [['p', 0, 0, 0], ['p', 4, 0, 0], ['p', 8, 3, 1], ['p', 12, 3, 1], ['l', 'P1', 'P2'], ['l', 'P3', 'P4'], ['s', ['P2', 'P3', 'P4']]],
  empty: [],
};
const build3 = (ops) => {
  const sk = S3.newSketch3d();
  for (const o of ops) {
    if (o[0] === 'p') S3.addPoint(sk, [o[1], o[2], o[3]]);
    else if (o[0] === 'l') S3.addLine(sk, o[1], o[2], !!o[3]);
    else if (o[0] === 's') S3.addSpline(sk, o[1], {});
    else if (o[0] === 'a') S3.addArc(sk, o[1], o[2], o[3], o[4], {});
    else if (o[0] === 'o') S3.addCircle(sk, o[1], o[2], o[3], {});
  }
  return sk;
};
for (const [n, ops] of Object.entries(ops3)) {
  const sk = build3(ops);
  const ids = [...sk.lines, ...(sk.splines || []), ...(sk.arcs || []), ...(sk.circles || [])].map((e) => e.id);
  K('is3d', ['3d:' + n], () => R.is3d(sk));
  K('describe', ['3d:' + n], () => R.describe(sk));
  K('usableIds', ['3d:' + n], () => R.usableIds(sk));
  K('polylines3d', ['3d:' + n], () => R.polylines3d(sk));
  K('checkPath', ['3d:' + n], () => R.checkPath(R.describe(sk)));
  for (const id of [...ids, 'ZZ']) { K('tangentRun', ['3d:' + n, id], () => R.tangentRun(sk, id)); K('wholeChain', ['3d:' + n, id], () => R.wholeChain(sk, id)); }
  K('orderIds', ['3d:' + n, ids], () => R.orderIds(sk, ids));
  K('orderIds', ['3d:' + n, [...ids].reverse()], () => R.orderIds(sk, [...ids].reverse()));
  K('picked', ['3d:' + n, [{ sketch: 's' }], 's'], () => R.picked([{ sketch: 's' }], 's', sk));
  K('withCurves', ['3d:' + n, [], 's', ids, []], () => R.withCurves([], 's', sk, ids, []));
  K('withCurves', ['3d:' + n, [], 's', ids.slice(0, 2), []], () => R.withCurves([], 's', sk, ids.slice(0, 2), []));
}
process.stdout.write(JSON.stringify({ sk2, ops3, cases }) + '\n');

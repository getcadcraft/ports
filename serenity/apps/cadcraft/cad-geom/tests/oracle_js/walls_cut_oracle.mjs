// Oracle for walls_cut.rs (walls/cut.js, and cloneWall / writeParts / styleFits of walls-tools.js, CadCraft 0.17.0):
//   node tests/oracle_js/walls_cut_oracle.mjs <0.17.0 app dir> > tests/data/walls_cut_oracle.json
// cut.js is imported and called. The three helpers are private to walls-tools.js (which needs the whole command registry), so their source text is
// cut out of the file and run here with the file's own dependencies (canonical, withWallData, cornerEnds, walls/cut.js, libWall, joString, U, P)
// and a stand-in drawing that only records what is written.
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const C = await imp('walls/cut.js');
const J = await imp('walls/joinstyle.js');
const W = await imp('plan2d/walls.js');
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const tryit = (f) => { try { return fix(f()); } catch (e) { return { key: e.key ?? String(e.message) }; } };
const out = { cut: [], tools: {} };
const wall = (a, b, o = {}) => ({ guid: 'g', a, b, bulge: 0, t: 200, joinOff: { a: false, b: false }, ...o });
const straight = wall([0, 0], [4000, 0]);
const diag = wall([0, 0], [3000, 4000], { joinOff: { a: true, b: false } });
const curved = wall([0, 0], [4000, 0], { bulge: 0.4 });
const curvedN = wall([0, 0], [4000, 0], { bulge: -0.7, joinOff: { a: false, b: true } });
const walls = { straight, diag, curved, curvedN };
for (const [n, w] of Object.entries(walls)) {
  const L = C.wallLength(w);
  out.cut.push({ w: n, fn: 'wallLength', result: L });
  for (const s of [10, 60, L / 3, L / 2, L - 60, L - 10]) for (const [gap, free] of [[0, false], [0, true], [300, false], [300, true], [-5, false], [4000, false]]) out.cut.push({ w: n, fn: 'splitAt', args: [s, gap, free], result: tryit(() => C.splitAt(w, s, { gap, free })) });
  for (const [s0, s1] of [[1000, 2000], [2000, 1000], [10, 1000], [1000, L - 10], [0, L], [20, 21], [30, 30.5], [L / 2, L / 2 + 0.5], [L - 1000, L]]) out.cut.push({ w: n, fn: 'deleteSegment', args: [s0, s1], result: tryit(() => C.deleteSegment(w, s0, s1)) });
  for (const p of [[1000, 0], [1000, 300], [-500, 100], [2000, 2000], [0, 0], [4000, -50]]) out.cut.push({ w: n, fn: 'station', args: [p], result: tryit(() => C.station(w, p)) });
}
const crossers = [wall([1500, -1000], [1500, 1000]), wall([1500, 100], [1500, 1000]), wall([1500, 150], [1500, 1000], { t: 400 }), wall([0, 1], [4000, 1]), wall([5000, -1000], [5000, 1000]), wall([0, -1000], [0, 1000]), wall([2000, -1000], [2000, 1000], { bulge: 0.2 })];
for (const [i, o] of crossers.entries()) for (const [n, w] of Object.entries(walls)) out.cut.push({ w: n, fn: 'crossingAt', args: [i], other: o, result: tryit(() => C.crossingAt(w, o)) });
const rj = (a, b, o = {}) => wall(a, b, { guid: 'r' + a[0] + b[0], ...o });
const pairs = [
  [rj([0, 0], [1000, 0]), rj([1000, 0], [3000, 0])], [rj([0, 0], [1000, 0]), rj([1500, 0], [3000, 0])], [rj([0, 0], [1000, 0]), rj([8000, 0], [9000, 0])],
  [rj([0, 0], [1000, 0]), rj([1000, 1], [3000, 1])], [rj([0, 0], [1000, 0]), rj([1000, 5], [3000, 5])], [rj([0, 0], [1000, 0]), rj([1000, 0], [3000, 0], { t: 300 })],
  [rj([0, 0], [1000, 0], { typeKey: 'A' }), rj([1000, 0], [3000, 0], { typeKey: 'B' })], [rj([0, 0], [1000, 0], { typeKey: 'A' }), rj([1000, 0], [3000, 0], { typeKey: 'A' })],
  [rj([1000, 0], [0, 0]), rj([3000, 0], [2000, 0])], [rj([500, 0], [1500, 0]), rj([1000, 0], [3000, 0])], [rj([0, 0], [1000, 0]), rj([0, 0], [1000, 0], { guid: 'r0' + 0 + 1000 })],
];
for (const [i, [p, q]] of pairs.entries()) out.cut.push({ fn: 'canRejoin', args: [i], w1: p, w2: q, result: tryit(() => C.canRejoin(p, q, { tol: 1 })), result5: tryit(() => C.canRejoin(p, q, { tol: 6, maxGap: 100 })) });
// curved parts of one wall
const cw = wall([0, 0], [4000, 0], { bulge: 0.4, guid: 'c' });
const cs = C.splitAt(cw, 2500, { gap: 0, free: false }).parts;
const mk = (p, g) => wall(p.a, p.b, { bulge: p.bulge, guid: g });
out.cut.push({ fn: 'canRejoin', args: ['curved'], w1: mk(cs[0], 'c1'), w2: mk(cs[1], 'c2'), result: tryit(() => C.canRejoin(mk(cs[0], 'c1'), mk(cs[1], 'c2'), { tol: 1 })), result5: tryit(() => C.canRejoin(mk(cs[1], 'c2'), mk(cs[0], 'c1'), { tol: 1 })) });
const ops = [{ guid: 0, offset: 100, width: 900 }, { guid: 1, offset: 1500, width: 900 }, { guid: 2, offset: 2400, width: 600 }, { guid: 3, offset: 3500, width: 400 }, { guid: 4, offset: 1900, width: 500 }];
for (const cut of [[1000, 1000], [1200, 1400], [2000, 2100], [2300, 3300], [0, 5000], [1000.4, 2400.4]]) out.cut.push({ fn: 'openingsAfter', args: [cut], result: C.openingsAfter(ops, cut) });
out.cut.push({ fn: 'MIN_PART', result: C.MIN_PART });

// --- the private helpers of walls-tools.js
const src = fs.readFileSync(path.join(APP, 'walls-tools.js'), 'utf8');
const grab = (name) => {
  const i = src.indexOf('function ' + name + '(');
  let d = 0, j = src.indexOf('{', i);
  for (let k = j; k < src.length; k++) { if (src[k] === '{') d++; else if (src[k] === '}' && --d === 0) return src.slice(i, k + 1); }
  throw new Error('no ' + name);
};
const P = (p, k) => [p.x * k, p.y * k];
const U = (p, k) => ({ x: p[0] / k, y: p[1] / k });
const libWall = (w, k) => ({ guid: w.g || 'x' + w.id, a: P(w.a, k), b: P(w.b, k), t: w.t * k, bulge: 0, joinOff: { a: /a/.test(w.jo || ''), b: /b/.test(w.jo || '') } });
const joString = (off) => (off?.a && off?.b ? 'ab' : off?.a ? 'a' : off?.b ? 'b' : '');
const wl = src.match(/const openingsOf = [^\n]+/)[0];
const NEW_BLOCK = fs.readFileSync(path.join(APP, 'walls-cmd.js'), 'utf8').match(/export const NEW_BLOCK = '([^']+)'/)[1];
let log = [];
const doc = { update: (id, e) => log.push(['update', id, e]), add: (e) => log.push(['add', e]) };
const solvedChange = (d, label, fn) => fn();
const body = `${wl}\n${grab('cloneWall')}\n${grab('writeParts')}\n${grab('styleFits')}\nreturn { cloneWall, writeParts, styleFits };`;
const fns = new Function('canonical', 'NEW_BLOCK', 'C', 'U', 'P', 'libWall', 'joString', 'solvedChange', 'cornerEnds', 'Math', body)(W.canonical, NEW_BLOCK, C, U, P, libWall, joString, solvedChange, J.cornerEnds, Math);
const op = (at, w, k = 'door') => ({ k, st: k === 'door' ? 'single' : 'single', at, w, hinge: 's', sw: 1, open: 90 });
const mkE = (x, y, rot, data) => W.withWallData({ type: 'insert', layer: '0', color: 7, block: 'W1', x, y, rot, sx: 1, sy: 1 }, { v: 1, f: '', ...data });
const cases = [
  { k: 1, e: mkE(0, 0, 0, { a: [0, 0], b: [4000, 0], t: 200, ops: [op(700, 900), op(2000, 900, 'window'), op(3400, 600)], g: 'GUID1', jn: [{ id: 5 }], jo: 'a', h: [{ id: 'h1' }] }) },
  { k: 1000, e: mkE(1, 0.5, 0, { a: [0, 0], b: [4, 3], t: 0.2, ops: [op(0.5, 0.8), op(2.5, 0.9)] }) },
  { k: 1, e: mkE(2000, 3000, Math.PI / 2, { a: [0, 0], b: [5000, 0], t: 300, ops: [op(1000, 900), op(4000, 900, 'window')], jo: 'b' }) },
  { k: 25.4, e: mkE(0, 0, 0, { a: [0, 0], b: [120, 0], t: 8, ops: [op(30, 36)], lj: 'x' }) },
];
out.tools.cases = [];
for (const cs0 of cases) {
  const w = W.model(cs0.e), k = cs0.k, wlib = libWall(w, k);
  const L = C.wallLength(wlib);
  const rec = { e: cs0.e, k, splits: [], clone: null };
  for (const [s, gap, free] of [[L / 3, 0, false], [L / 2, 0, true], [L / 2, 300, false], [L * 0.8, 0, false]]) {
    const r = tryit(() => C.splitAt(wlib, s, { gap, free }));
    const item = { s, gap, free, cut: r };
    if (!r.key) {
      log = [];
      const res = C.splitAt(wlib, s, { gap, free });
      const through = C.openingsAfter(w.ops.map((o, i) => ({ guid: i, offset: (o.at - o.w / 2) * k, width: o.w * k })), res.cut).cut;
      item.through = through;
      if (!through.length) { fns.writeParts({ doc }, cs0.e, w, k, res.parts, res.cut, 'WALLSPLIT'); item.log = fix(log); }
    }
    rec.splits.push(item);
  }
  const del = tryit(() => C.deleteSegment(wlib, L * 0.4, L * 0.6));
  rec.del = { cut: del };
  if (!del.key) { log = []; const res = C.deleteSegment(wlib, L * 0.4, L * 0.6); fns.writeParts({ doc }, cs0.e, w, k, res.parts, res.cut, 'WALLDELSEG'); rec.del.log = fix(log); }
  rec.clone = fix(fns.cloneWall(cs0.e, w, { x: 7, y: 8 }, { x: 9, y: 11 }, [], 'b'));
  rec.clone0 = fix(fns.cloneWall(cs0.e, w, { x: 7, y: 8 }, { x: 9, y: 11 }, [], ''));
  rec.clone2 = fix(fns.cloneWall(cs0.e, w, { x: 7, y: 8 }, { x: 9, y: 11 }, w.ops.slice(0, 1), undefined));
  out.tools.cases.push(rec);
}
// styleFits: two walls meeting at a corner
out.tools.fits = [];
const wm = (a, b, t) => ({ a: { x: a[0], y: a[1] }, b: { x: b[0], y: b[1] }, t });
for (const [A, B, ea, eb] of [
  [wm([0, 0], [4, 0], 0.2), wm([0, 0], [0, 3], 0.2), 'a', 'a'], [wm([0, 0], [4, 0], 0.2), wm([4, 0], [4, 3], 0.3), 'b', 'a'], [wm([0, 0], [4, 0], 0.2), wm([0, 0], [-4, 0.05], 0.2), 'a', 'a'],
  [wm([0, 0], [4, 0], 0.2), wm([4, 0], [0, 0.01], 0.2), 'b', 'a'], [wm([0, 0], [4, 0], 0.2), wm([0, 0], [4, 1], 0.2), 'a', 'a'], [wm([0, 0], [4, 0], 0.4), wm([4, 0], [5, 0.2], 0.4), 'b', 'a'],
]) for (const style of ['mitre', 'butt', 'square']) for (const through of [true, false]) out.tools.fits.push({ A, B, ea, eb, style, through, k: 1000, result: fns.styleFits(1000, { w: A, end: ea, o: B, oend: eb }, style, through) });
console.log(JSON.stringify(out));

// The Node oracle for cam.js geometry helpers (circum, arcThrough, snapLoop, chainLine, chainOpen, crossDist, stockLoop,
// smallestBlock) and cam-setup-sheet.js helpers (wholeSeconds, margins, escapeHtml, timeWords) of PartCraft 0.17.0. The modules
// are copied to the OS temp directory with imports made absolute and their private names exported; the JS is unchanged.
// Writes tests/data/cam_geo_oracle.json, read by tests/cam_geo_oracle.rs.
//   node tests/cam_geo_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_geo_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_geo_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
const dir = mkdtempSync(join(tmpdir(), 'cg-'));
const load = (name, extra) => {
  const src = readFileSync(new URL(name, appDir), 'utf8').replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`) + extra;
  const file = join(dir, name.replace('.js', '.mjs'));
  writeFileSync(file, src);
  return import('file://' + file);
};
const C = await load('cam.js', '\nexport { circum, arcThrough, snapLoop, chainLine, chainOpen, crossDist, mod };\n');
const S = await load('cam-setup-sheet.js', '\nexport { margins };\n');
const O = await import(new URL('cam-offset.js', appDir).href);
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.message }; } cases.push({ fn, input: enc(input), out: enc(out) }); };

// mod / crossDist / circum
for (const [a, m] of [[5, 3], [-5, 3], [0, 6.283185307179586], [-1e-17, 6.28], [7.5, -2], [-7.5, -2]]) run('mod', { a, m }, () => C.mod(a, m));
for (const [p, a, b] of [[[1, 1], [0, 0], [2, 0]], [[1, -1], [0, 0], [2, 0]], [[3, 4], [1, 1], [1, 1]], [[0, 0], [0, 0], [1e-16, 0]], [[2, 5], [-1, -1], [3, 4]]]) run('crossDist', { p, a, b }, () => C.crossDist(p, a, b));
for (const [a, b, c] of [[[0, 0], [1, 0], [0, 1]], [[0, 0], [1, 1], [2, 2]], [[5, 5], [8, 9], [-2, 4]], [[0, 0], [1e-8, 0], [0, 1e-8]], [[1, 0], [0, 1], [-1, 0]]]) run('circum', { a, b, c }, () => C.circum(a, b, c));
// arcThrough
for (const [c, r, s, m, e] of [[[0, 0], 1, [1, 0], [0, 1], [-1, 0]], [[0, 0], 1, [1, 0], [0, -1], [-1, 0]], [[0, 0], 1, [1, 0], [0, 1], [1, 0]], [[2, 3], 5, [7, 3], [2, 8], [2, -2]], [[0, 0], 2, [2, 0], [-2, 0], [0, 2]], [[0, 0], 1, [0, 1], [1, 0], [0, -1]]]) run('arcThrough', { c, r, s, m, e }, () => C.arcThrough(c, r, s, m, e));

// snapLoop: a stadium (two lines and two half circles) as a mesh loop
const ring = (c, r, a0, a1, n) => Array.from({ length: n + 1 }, (_, i) => [c[0] + r * Math.cos(a0 + ((a1 - a0) * i) / n), c[1] + r * Math.sin(a0 + ((a1 - a0) * i) / n)]);
const stadium = (n, jitter = 0) => { const pts = [...ring([10, 0], 5, -Math.PI / 2, Math.PI / 2, n), ...ring([0, 0], 5, Math.PI / 2, (3 * Math.PI) / 2, n)]; const out = []; for (let i = 0; i < pts.length; i++) { const p = pts[i]; if (i && out.length && Math.hypot(p[0] - out[out.length - 1][0], p[1] - out[out.length - 1][1]) < 1e-9) continue; out.push([p[0] + jitter * Math.sin(i * 7.1), p[1] + jitter * Math.cos(i * 3.3)]); } return out; };
const ends = [[10, -5], [10, 5], [0, 5], [0, -5]];
const circs = [{ c: [10, 0], r: 5, a: [10, -5], b: [10, 5], at: [15, 0] }, { c: [0, 0], r: 5, a: [0, 5], b: [0, -5], at: [-5, 0] }];
for (const [n, jit, tol] of [[8, 0, 0.01], [16, 0, 0.01], [8, 0.002, 0.01], [6, 0, 1e-4]]) run('snapLoop', { n, jit, tol, ends, circs }, () => { const pts = stadium(n, jit); return { pts, loop: C.snapLoop(pts, ends, circs, tol) }; });
// a free-form edge, a polygon, no corner, and a two-point arc with no mids
run('snapLoop', { name: 'poly' }, () => { const pts = [[0, 0], [5, 0], [5, 5], [0, 5]]; return { pts, loop: C.snapLoop(pts, pts, [], 0.01) }; });
run('snapLoop', { name: 'free' }, () => { const pts = [[0, 0], [2, 0.5], [4, 0.2], [6, 0], [6, 4], [0, 4]]; return { pts, loop: C.snapLoop(pts, [[0, 0], [6, 0], [6, 4], [0, 4]], [], 0.01) }; });
run('snapLoop', { name: 'nocorner' }, () => { const pts = [[0, 0], [5, 0], [5, 5]]; return { pts, loop: C.snapLoop(pts, [[100, 100]], [], 0.01) }; });
run('snapLoop', { name: 'tworound' }, () => { const pts = [[1, 0], [-1, 0]]; const cs = [{ c: [0, 0], r: 1, a: [1, 0], b: [-1, 0], at: [0, 1] }]; return { pts, loop: C.snapLoop(pts, pts, cs, 0.01) }; });
run('snapLoop', { name: 'dup' }, () => { const pts = [[0, 0], [0.001, 0], [5, 0], [5, 5], [0, 5]]; return { pts, loop: C.snapLoop(pts, [[0, 0], [5, 0], [5, 5], [0, 5]], [], 0.01) }; });

// chainLine / chainOpen
const L = (a, b) => O.line(a, b);
const Ar = (c, r, a0, sw) => O.arc(c, r, a0, sw);
const sets = {
  open3: [L([0, 0], [5, 0]), L([5, 0], [5, 5]), L([5, 5], [9, 5])],
  open3Shuf: [L([5, 5], [9, 5]), L([0, 0], [5, 0]), L([5, 0], [5, 5])],
  open3Rev: [L([5, 0], [0, 0]), L([5, 5], [5, 0]), L([9, 5], [5, 5])],
  withArc: [L([0, 0], [5, 0]), Ar([5, 2], 2, -Math.PI / 2, Math.PI), L([5, 4], [0, 4])],
  closed4: [L([0, 0], [5, 0]), L([5, 0], [5, 5]), L([5, 5], [0, 5]), L([0, 5], [0, 0])],
  closed4Shuf: [L([5, 5], [0, 5]), L([0, 0], [5, 0]), L([0, 5], [0, 0]), L([5, 0], [5, 5])],
  closed4Rev: [L([5, 0], [0, 0]), L([5, 5], [5, 0]), L([0, 5], [5, 5]), L([0, 0], [0, 5])],
  branch: [L([0, 0], [5, 0]), L([5, 0], [5, 5]), L([5, 0], [9, 0])],
  gap: [L([0, 0], [5, 0]), L([5.5, 0], [9, 0])],
  single: [L([0, 0], [5, 0])],
  circle: [O.circle([0, 0], 3)],
  nearly: [L([0, 0], [5, 0]), L([5.0000001, 0], [5, 5]), L([5, 5.0000002], [0, 5]), L([0, 5], [0, 0.0000003])],
  two: [L([0, 0], [5, 0]), L([5, 0], [0, 0])],
};
run('sets', {}, () => sets);
for (const [name, prims] of Object.entries(sets)) for (const tol of [1e-6, 0.01, 1]) { run('chainLine', { name, tol }, () => C.chainLine(prims, tol)); 
  // JS defect: a first prim with no neighbour at either end sends chainOpen into an endless loop (reverse, retry, reverse ...)
  const near = (a, b) => O.dist(a, b) < tol;
  const hangs = prims.length > 1 && !prims.slice(1).some((p) => near(p.s, prims[0].s) || near(p.e, prims[0].s) || near(p.s, prims[0].e) || near(p.e, prims[0].e));
  if (hangs) cases.push({ fn: 'chainOpenHang', input: enc({ name, tol }), out: enc({ ok: 'hang' }) }); else run('chainOpen', { name, tol }, () => C.chainOpen(prims, tol)); }

// stockLoop (needs only model.stock)
for (const [stock, grow] of [[{ kind: 'cylinder', c: [1, 2], r: 10 }, 0], [{ kind: 'cylinder', c: [1, 2], r: 10 }, 1.5], [{ kind: 'box', min: [0, 0, 0], max: [40, 30, 10] }, 0], [{ kind: 'box', min: [-5, -5, 0], max: [40, 30, 10] }, 2]]) run('stockLoop', { stock, grow }, () => (grow ? C.stockLoop({ stock }, grow) : C.stockLoop({ stock })));

// smallestBlock
const box = { min: [0, 0, 0], max: [40, 30, 10] };
for (const [stock, text] of [[{ side: 2, top: 1, bottom: 1 }, '100 x 50 x 20'], [{ side: 2, top: 1, bottom: 1 }, '100x50x20\n60 x 40 x 15; 50 × 38 × 13, 45*35*12.5'], [{ side: 2, top: 1, bottom: 1 }, '30 x 50 x 20\n45 x 36 x 12'], [{ side: 0, top: 0, bottom: 0 }, '30 x 40 x 10'], [{ side: 0, top: 0, bottom: 0 }, '30 x 40 x 10.0001'], [{ side: 2, top: 1, bottom: 1 }, ' garbage\n1 x 2\n0.05 x 50 x 20\n6000 x 50 x 20\n 100 X 50 X 20 '], [{ side: 2, top: 1, bottom: 1 }, ''], [{ side: 2, top: 1, bottom: 1 }, null], [{ side: 2, top: 1, bottom: 1 }, '34 x 44 x 12.5\n44 x 34 x 12.5\n.5 x 4 x 5'], [{ side: 2, top: 1, bottom: 1 }, '50 x 40 x 20\n40 x 50 x 20']]) run('smallestBlock', { box, stock, text }, () => C.smallestBlock(box, stock, text));
// ---- setup sheet
for (const [list, total] of [[[1.5, 2.5, 3.5]], [[0.4, 0.4, 0.4]], [[10.9, 20.9, 30.9]], [[59.99, 0.01]], [[]], [[1.2, 3.4, 5.6], 11], [[1.2, 3.4, 5.6], 9], [[0.5, 0.5, 0.5, 0.5], 2], [[2.5, 2.5, 2.5, 2.5], 10], [[7, 8, 9]], [[0.7, 0.7, 0.6], 2]]) run('wholeSeconds', { list, total }, () => (total === undefined ? S.wholeSeconds(list) : S.wholeSeconds(list, total)));
for (const [stock, bx] of [[{ min: [-2, -2, -1], max: [42, 32, 11] }, { min: [0, 0, 0], max: [40, 30, 10] }], [null, box], [box, null], [{ min: [0, 0, 0], max: [40, 30, 10] }, { min: [5, 5, 2], max: [35, 25, 9] }]]) run('margins', { stock, bx }, () => S.margins(stock, bx));
for (const s of ['plain', '<a href="x">&\'</a>', '', null, undefined, 12.5, 'é ü < >']) run('escapeHtml', { s }, () => S.escapeHtml(s));
for (const s of [0, 0.4, 59.5, 59.4, 60, 61, 119.6, 3599.4, 3599.6, 3600, 3661, 7325.2, 36000, 123456]) run('timeWords', { s }, () => S.timeWords(s));
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');

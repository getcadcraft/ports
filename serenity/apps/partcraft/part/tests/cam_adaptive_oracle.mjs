// The Node oracle for cam-adaptive.js (PartCraft 0.17.0): dt1, edt, simplify, contours, engagedRuns (private), adaptivePasses,
// engagementCheck and regionPasses. The module is copied to the OS temp directory with its imports made absolute and the
// private functions exported; the JS under test is unchanged. Long point lists are summarised (count, coordinate sums, first
// and last point). Writes tests/data/cam_adaptive_oracle.json, read by tests/cam_adaptive_oracle.rs.
//   node tests/cam_adaptive_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_adaptive_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_adaptive_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
let src = readFileSync(new URL('cam-adaptive.js', appDir), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`) + '\nexport { dt1, edt, simplify, contours, engagedRuns };\n';
const dir = mkdtempSync(join(tmpdir(), 'ca-'));
const file = join(dir, 'cam-adaptive-copy.mjs');
writeFileSync(file, src);
const A = await import('file://' + file);
const O = await import(new URL('cam-offset.js', appDir).href);
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : (x instanceof Float64Array || x instanceof Uint8Array ? Array.from(x) : x))) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.message }; } cases.push({ fn, input: enc(input), out: enc(out) }); };
let seed = 12345;
const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const summ = (pts) => pts.map((q) => ({ n: q.length, sx: q.reduce((s, p) => s + p[0], 0), sy: q.reduce((s, p) => s + p[1], 0), first: q[0], last: q[q.length - 1] }));
const rect = (x0, y0, x1, y1) => [O.line([x0, y0], [x1, y0]), O.line([x1, y0], [x1, y1]), O.line([x1, y1], [x0, y1]), O.line([x0, y1], [x0, y0])];
const regions = {
  rect: [rect(0, 0, 30, 20)],
  hole: [rect(0, 0, 40, 30), rect(15, 10, 25, 20).reverse().map((p) => O.line(p.e, p.s))],
  lshape: [[O.line([0, 0], [30, 0]), O.line([30, 0], [30, 12]), O.line([30, 12], [12, 12]), O.line([12, 12], [12, 30]), O.line([12, 30], [0, 30]), O.line([0, 30], [0, 0])]],
  disc: [[O.circle([0, 0], 14, true, 0)]],
  slot: [rect(0, 0, 40, 7)],
  tiny: [rect(0, 0, 5, 5)],
};
// a counter-clockwise hole must be clockwise: build it explicitly
regions.hole = [rect(0, 0, 40, 30), [O.line([15, 10], [15, 20]), O.line([15, 20], [25, 20]), O.line([25, 20], [25, 10]), O.line([25, 10], [15, 10])]];
run('regions', {}, () => regions);

// ---- dt1 / edt
for (const n of [1, 2, 5, 12, 40]) for (let t = 0; t < 4; t++) {
  const f = Array.from({ length: n }, () => (rnd() < 0.3 ? 0 : 1e20));
  if (!f.some((x) => x === 0)) f[Math.floor(rnd() * n)] = 0;
  run('dt1', { f }, () => { const d = new Float64Array(n), v = new Int32Array(n), z = new Float64Array(n + 1); A.dt1(Float64Array.from(f), n, d, v, z); return d; });
}
for (const [cols, rows] of [[1, 1], [3, 5], [7, 7], [16, 9], [9, 16], [25, 20]]) for (let t = 0; t < 3; t++) {
  const src = Array.from({ length: cols * rows }, () => (rnd() < 0.08 ? 1 : 0));
  src[Math.floor(rnd() * cols * rows)] = 1;
  run('edt', { cols, rows, src }, () => A.edt(Uint8Array.from(src), cols, rows));
}
// ---- simplify
for (const n of [3, 4, 8, 30, 120]) for (let t = 0; t < 3; t++) {
  const lp = Array.from({ length: n }, (_, i) => { const a = (2 * Math.PI * i) / n, r = 10 + (t === 0 ? 0 : 2 * rnd()); return [r * Math.cos(a), r * Math.sin(a)]; });
  for (const tol of [0.01, 0.3, 2]) run('simplify', { lp, tol }, () => A.simplify(lp, tol));
}
// ---- contours
for (const [cols, rows] of [[2, 2], [3, 3], [6, 5], [12, 10], [20, 20]]) for (let t = 0; t < 5; t++) {
  const F = Array.from({ length: cols * rows }, (_, k) => { const x = k % cols, y = (k - x) / cols; const border = x === 0 || y === 0 || x === cols - 1 || y === rows - 1; return border ? 1 + rnd() : (t < 2 ? ((x - cols / 2) ** 2 + (y - rows / 2) ** 2) ** 0.5 - cols / 4 : rnd() - 0.5) + (rnd() < 0.05 ? 0 : 0); });
  run('contours', { cols, rows, F }, () => A.contours(Float64Array.from(F), cols, rows));
}
// ---- engagedRuns
const circ = (n, r) => Array.from({ length: n }, (_, i) => [r * Math.cos((2 * Math.PI * i) / n), r * Math.sin((2 * Math.PI * i) / n)]);
const preds = { all: () => true, none: () => false, right: (p) => p[0] > 2, top: (p) => p[1] > 8, thin: (p) => Math.abs(p[0] - 5) < 0.5 && p[1] > 0, two: (p) => p[0] > 9 || p[0] < -9 };
for (const n of [8, 40, 200]) for (const [pn, pf] of Object.entries(preds)) for (const ext of [0, 2, 6, 100]) run('engagedRuns', { n, pn, ext }, () => A.engagedRuns(circ(n, 10), pf, ext));

// ---- adaptivePasses
const call = (name, opts) => A.adaptivePasses; // placeholder to keep names together
const ADA = await import('file://' + file); void call; void ADA;
const AP = (await import(new URL('cam-adaptive.js', appDir).href)).adaptivePasses;
const EC = (await import(new URL('cam-adaptive.js', appDir).href)).engagementCheck;
const RP = (await import(new URL('cam-adaptive.js', appDir).href)).regionPasses;
const sumRes = (r) => ({ passes: summ(r.passes), closed: r.closed, links: r.links, firstLink: r.firstLink, entry: r.entry, cell: r.cell, stats: r.stats });
const jobs = [
  ['rect', { R: 3, w: 1 }], ['rect', { R: 3, w: 1.2, leave: 0.3 }], ['rect', { R: 2, w: 0.6, helixR: 1 }], ['hole', { R: 3, w: 1 }], ['lshape', { R: 3, w: 1.1 }],
  ['disc', { R: 3, w: 1 }], ['disc', { R: 3, w: 1, entry: { c: [0, 0], r: 3.2 } }], ['rect', { R: 3, w: 1, entry: { c: [15, 10], r: 3.5 } }], ['slot', { R: 2.5, w: 0.8 }],
  ['tiny', { R: 3, w: 1 }], ['rect', { R: 0, w: 1 }], ['rect', { R: 3, w: 3 }], ['rect', { R: 3, w: 0 }], ['rect', { R: 3, w: 1, h: 0.5 }], ['rect', { R: 3, w: 1, maxCells: 4000 }], ['lshape', { R: 3, w: 1, h: 0.4, leave: 0.5 }],
];
for (const [name, o] of jobs) {
  const loops = regions[name];
  run('adaptivePasses', { name, o }, () => sumRes(AP(loops, o)));
  if (name === 'rect' && o.R === 3 && !o.leave && !o.entry && !o.h && !o.maxCells) run('adaptivePassesFull', { name, o }, () => { const r = AP(loops, o); return { passes: r.passes.slice(0, 3), closed: r.closed.slice(0, 3), links: r.links.slice(0, 20) }; });
  run('engagementCheck', { name, o }, () => {
    const r = AP(loops, o);
    const chk = EC(loops, { R: o.R, entry: r.entry, passes: r.passes, closed: r.closed, links: r.links.length ? ['x', ...r.links] : null, leave: o.leave || 0, finish: o.leave === 0.3 ? [] : [O.offsetRegion(loops, o.R + (o.leave || 0))[0]] }, { h: o.R / 8 });
    return chk;
  });
}
run('engagementCheck', { name: 'rect', o: { R: 3, w: 1 }, variant: 'defaults' }, () => { const r = AP(regions.rect, { R: 3, w: 1 }); return EC(regions.rect, { R: 3, entry: r.entry, passes: r.passes }, { h: 0.5 }); });
run('engagementCheck', { name: 'rect', o: { R: 3, w: 1 }, variant: 'nopasses' }, () => EC(regions.rect, { R: 3, entry: { c: [10, 10], r: 0 }, passes: [] }, { h: 0.5 }));
// ---- regionPasses on rasters built from discs and rectangles
const mkRas = (spec) => {
  const { cols, rows } = spec, allowed = new Uint8Array(cols * rows), cleared = new Uint8Array(cols * rows);
  for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) {
    for (const d of spec.discs || []) if ((i - d[0]) * (i - d[0]) + (j - d[1]) * (j - d[1]) <= d[2] * d[2]) allowed[j * cols + i] = 1;
    for (const b of spec.boxes || []) if (i >= b[0] && i <= b[2] && j >= b[1] && j <= b[3]) allowed[j * cols + i] = 1;
    for (const b of spec.clear || []) if (i >= b[0] && i <= b[2] && j >= b[1] && j <= b[3]) cleared[j * cols + i] = 1;
  }
  return { cols, rows, cell: spec.cell, x0: spec.x0, y0: spec.y0, allowed, cleared };
};
const rspecs = {
  disc: { cols: 80, rows: 70, cell: 0.4, x0: -5, y0: 2, discs: [[40, 35, 22]] },
  box: { cols: 90, rows: 60, cell: 0.5, x0: 0, y0: 0, boxes: [[10, 10, 80, 50]] },
  two: { cols: 100, rows: 60, cell: 0.4, x0: 3, y0: -4, boxes: [[5, 5, 40, 50], [60, 8, 95, 52]] },
  withClear: { cols: 80, rows: 60, cell: 0.5, x0: 0, y0: 0, boxes: [[8, 8, 72, 52]], clear: [[30, 20, 45, 35]] },
  tight: { cols: 60, rows: 50, cell: 0.5, x0: 0, y0: 0, boxes: [[10, 10, 40, 11], [10, 30, 45, 42]] },
  empty: { cols: 20, rows: 20, cell: 0.5, x0: 0, y0: 0 },
  allclear: { cols: 60, rows: 60, cell: 0.5, x0: 0, y0: 0, boxes: [[10, 10, 50, 50]], clear: [[0, 0, 59, 59]] },
};
run('rspecs', {}, () => rspecs);
const sumReg = (o) => ({ regions: o.regions.map((g) => ({ passes: summ(g.passes), closed: g.closed, down: g.down, entry: g.entry, box: g.box })), tight: o.tight.map((q) => ({ box: q.box, area: q.area, maskSum: q.mask.reduce((s, v) => s + v, 0), maskLen: q.mask.length })), leftover: o.leftover });
for (const [name, spec] of Object.entries(rspecs)) for (const [R, w, helixR] of [[3, 1], [3, 1.2, 1], [2, 0.7], [4, 1.5, 0]]) run('regionPasses', { name, R, w, helixR }, () => sumReg(RP(mkRas(spec), helixR === undefined ? { R, w } : { R, w, helixR })));
run('regionPasses', { name: 'box', R: 3, w: 3 }, () => sumReg(RP(mkRas(rspecs.box), { R: 3, w: 3 })));
run('regionPasses', { name: 'box', R: -1, w: 1 }, () => sumReg(RP(mkRas(rspecs.box), { R: -1, w: 1 })));
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');

// APP=<0.17.0 app folder> node --import ./loader.mjs pg_oracle.mjs > ../data/progress_oracle.json   (APP defaults to ./app)
// progress.js progressGrid, forecast, scheduleAt and cleanProgress on surfaces built from the point sets written into the output.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const P = await imp('progress.js'), T = await imp('tin.js');
const grid = (f, n = 11, step = 10, x0 = 0, y0 = 0) => { const pts = []; for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) pts.push({ x: x0 + i * step, y: y0 + j * step, z: f(i, j) }); return pts; };
const surf = (pts) => T.buildSurface({ points: pts, breaklines: [] }).surface;
const sets = {
  existing: grid((i, j) => 100 + 0.1 * i + 0.05 * j),
  design: grid((i, j) => (i >= 6 ? 100 + 0.1 * i + 0.05 * j + 1 : i <= 2 ? 100 + 0.1 * i + 0.05 * j - 0.8 : 100 + 0.1 * i + 0.05 * j)),
  s1: grid((i, j) => (i <= 2 ? 100 + 0.1 * i + 0.05 * j - 0.3 : i >= 6 ? 100 + 0.1 * i + 0.05 * j + 0.4 : 100 + 0.1 * i + 0.05 * j + (j === 5 ? 0.2 : 0))),
  s2: grid((i, j) => (i <= 2 ? 100 + 0.1 * i + 0.05 * j - 0.9 : i >= 6 ? 100 + 0.1 * i + 0.05 * j + 1.1 : 100 + 0.1 * i + 0.05 * j - (j === 2 ? 0.3 : 0))),
  s3: grid((i, j) => (i <= 2 ? 100 + 0.1 * i + 0.05 * j - 0.8 : i >= 6 ? 100 + 0.1 * i + 0.05 * j + 1 : 100 + 0.1 * i + 0.05 * j), 7, 10, 0, 0),
  flat: grid(() => 100, 5, 20),
  far: grid(() => 100, 4, 10, 500, 500),
};
const S = Object.fromEntries(Object.entries(sets).map(([k, v]) => [k, surf(v)]));
const sv = (date, label, k) => ({ date, label, surface: S[k] });
const cases = [];
const sumC = (cells) => { const t = { x: 0, y: 0, plan: 0, now: 0, dz: 0 }; for (const c of cells) for (const k of Object.keys(t)) t[k] += c[k]; return t; };
const run = (name, args) => { const r = P.progressGrid(args.build()); cases.push({ name, args: args.json, out: { ...r, map: { n: r.map.cells.length, sum: sumC(r.map.cells), first: r.map.cells[0] ?? null, last: r.map.cells[r.map.cells.length - 1] ?? null } } }); };
const a = (json, build) => ({ json, build });
run('plain', a({ surveys: [['2026-03-01', 'Feb flight', 's1'], ['2026-04-15', '', 's2'], ['2026-02-01', 'first', 's3']], tol: 0.05 }, () => ({ existing: S.existing, design: S.design, surveys: [sv('2026-03-01', 'Feb flight', 's1'), sv('2026-04-15', '', 's2'), sv('2026-02-01', 'first', 's3')] })));
run('schedule + cell', a({ surveys: [['2026-03-01', 'a', 's1'], ['2026-04-15', 'b', 's2']], cell: 5, tol: 0.1, schedule: [['2026-01-01', 0], ['2026-06-01', 100]] }, () => ({ existing: S.existing, design: S.design, surveys: [sv('2026-03-01', 'a', 's1'), sv('2026-04-15', 'b', 's2')], cell: 5, tol: 0.1, schedule: [{ date: '2026-01-01', pct: 0 }, { date: '2026-06-01', pct: 100 }] })));
run('region', a({ surveys: [['2026-03-01', 'a', 's1']], region: [[0, 0], [60, 0], [60, 60], [0, 60]] }, () => ({ existing: S.existing, design: S.design, surveys: [sv('2026-03-01', 'a', 's1')], region: [{ x: 0, y: 0 }, { x: 60, y: 0 }, { x: 60, y: 60 }, { x: 0, y: 60 }] })));
run('regions', a({ surveys: [['2026-03-01', 'a', 's1']], regions: [[[0, 0], [30, 0], [30, 100], [0, 100]], [[70, 0], [100, 0], [100, 100], [70, 100]]] }, () => ({ existing: S.existing, design: S.design, surveys: [sv('2026-03-01', 'a', 's1')], region: [[{ x: 0, y: 0 }, { x: 30, y: 0 }, { x: 30, y: 100 }, { x: 0, y: 100 }], [{ x: 70, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 100 }, { x: 70, y: 100 }]] })));
run('max cells', a({ surveys: [['2026-03-01', 'a', 's1']], cell: 1, maxCells: 500 }, () => ({ existing: S.existing, design: S.design, surveys: [sv('2026-03-01', 'a', 's1')], cell: 1, maxCells: 500 })));
run('no surveys', a({ surveys: [] }, () => ({ existing: S.existing, design: S.design, surveys: [] })));
run('no overlap', a({ surveys: [['2026-03-01', 'a', 's1']], design2: 'far' }, () => ({ existing: S.existing, design: S.far, surveys: [sv('2026-03-01', 'a', 's1')] })));
run('partial survey', a({ surveys: [['2026-03-01', 'flat', 'flat']], design2: 'none' }, () => ({ existing: S.existing, design: S.design, surveys: [sv('2026-03-01', 'flat', 'flat')] })));
run('design = existing', a({ surveys: [['2026-03-01', 'a', 's1']], design2: 'existing' }, () => ({ existing: S.existing, design: S.existing, surveys: [sv('2026-03-01', 'a', 's1')] })));
const fc = (rows, o) => P.forecast(rows, o);
const forecasts = [
  { rows: [['2026-01-01', 10], ['2026-02-01', 30], ['2026-03-01', 50]], opts: {} },
  { rows: [['2026-01-01', 10], ['2026-02-01', 10]], opts: {} },
  { rows: [['2026-01-01', 50], ['2026-02-01', 40]], opts: {} },
  { rows: [['2026-01-01', 10]], opts: {} },
  { rows: [['2026-01-01', 0], ['2026-01-11', 50], ['2026-01-21', 99], ['2026-02-01', 100]], opts: { last: 2 } },
  { rows: [['2026-01-01', 0], ['2026-01-11', 50], ['2026-01-21', 99]], opts: { last: 3 } },
  { rows: [['2026-01-01', 10], ['2026-01-01', 30]], opts: {} },
  { rows: [['2026-01-01', 10], ['2026-01-05', NaN], ['2026-01-10', 30]], opts: {} },
].map((c) => ({ rows: c.rows, opts: c.opts, out: fc(c.rows.map(([date, pct]) => ({ date, pct })), c.opts) }));
const sch = [{ date: '2026-03-01', pct: 40 }, { date: '2026-01-01', pct: 0 }, { date: '2026-06-01', pct: 100 }];
const schedules = ['2025-12-01', '2026-01-01', '2026-02-01', '2026-03-01', '2026-04-15', '2026-06-01', '2027-01-01', 'bad'].map((d) => ({ date: d, out: P.scheduleAt(sch, d) }))
  .concat([{ date: '2026-02-01', empty: true, out: P.scheduleAt([], '2026-02-01') }, { date: '2026-02-01', none: true, out: P.scheduleAt(null, '2026-02-01') }]);
const hostile = [
  null, 5, 'x', { a: 1 },
  [null, 5, 'x', {}, { date: '2026-01-05' }, { date: '2026-1-5' }, { date: 20260105 }, { date: '2026-01-02', label: '  Flight\u0001 two  ', pct: 12.5, cutDone: 100, fillDone: 50, remainingCut: 1, remainingFill: 2, overCut: -1, overFill: 'a', stockpile: 1e16, dig: NaN, within: 1.5, covered: 3 },
    { date: '2026-01-01', label: 'L'.repeat(100), pct: 1000, within: 2 }, { date: '2026-01-02', label: null }, { date: '2026-01-03', pct: 999.9 }],
  Array.from({ length: 410 }, (_, i) => ({ date: '2026-01-' + String((i % 28) + 1).padStart(2, '0'), pct: i })),
].map((l) => ({ in: l, out: P.cleanProgress(l) }));
console.log(JSON.stringify({ sets, cases, forecasts, schedules, hostile }, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? '$' + (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v)));

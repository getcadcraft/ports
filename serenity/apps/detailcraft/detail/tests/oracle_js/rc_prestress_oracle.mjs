// Oracle for frame/rc-prestress.js (0.17.0): cleanPrestress, prestressCheck, prestressProblems, prestressTable (with a catalog stub that
// writes its key and variables, and a length formatter) and the number / value / limit / state words, on a spread of beams and on hostile input.
// usage: JSAPP=<folder holding the 0.17.0 app/> node rc_prestress_oracle.mjs > rc_prestress_oracle.json   (default folder: detailcraft-0.17.0)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || process.argv[2] || 'detailcraft-0.17.0';
const P = await import(pathToFileURL(path.resolve(app, 'app/frame/rc-prestress.js')).href);
const clean = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const t = (k, v) => (v ? k + JSON.stringify(v) : k);
const len = (mm) => mm.toFixed(1) + 'mm';
const base = { section: { kind: 'rect', b: 300, h: 600 }, strand: { Aps: 592.2, fpu: 1860, type: 'low', eMid: 200 }, losses: { atTransfer: 8, total: 20 }, concrete: { fci: 30, fc: 40 }, L: 10000, loads: { wSd: 5, wL: 8 } };
const mix = (o) => ({ ...base, ...o });
const inputs = [
  {}, base, null, undefined, 5, 'x', [], [1],
  mix({ loads: { wSd: 0, wL: 0 } }), mix({ loads: { wSd: 30, wL: 40 } }), mix({ loads: { wSd: 12, wL: 18 } }), mix({ loads: { wSd: 20, wL: 8 } }),
  mix({ L: 30000 }), mix({ L: 1000 }), mix({ L: 100000 }),
  mix({ strand: { ...base.strand, type: 'relieved' } }), mix({ strand: { ...base.strand, type: 'bar', fpu: 1030 } }), mix({ strand: { ...base.strand, type: 'nope' } }),
  mix({ strand: { ...base.strand, fpi: 1000 } }), mix({ strand: { ...base.strand, fpi: 1500, eEnd: 50 } }), mix({ strand: { ...base.strand, eEnd: -100, eMid: 250 } }),
  mix({ strand: { ...base.strand, Aps: 3000 } }), mix({ strand: { ...base.strand, Aps: 20, eMid: 150 } }), mix({ strand: { ...base.strand, Aps: 6000, eMid: -250 } }),
  mix({ strand: { ...base.strand, eMid: -290 } }), mix({ strand: { ...base.strand, eMid: 1000 } }), mix({ strand: { ...base.strand, db: 15.2 } }),
  mix({ losses: { atTransfer: 30, total: 50 } }), mix({ losses: { atTransfer: 0, total: 0 } }), mix({ losses: { atTransfer: 25, total: 10 } }),
  mix({ concrete: { fci: 10, fc: 17, lambda: 0.75, weight: 10 } }), mix({ concrete: { fci: 100, fc: 120, lambda: 1, weight: 30 } }), mix({ concrete: { fc: 55 } }), mix({ concrete: { fc: 70 } }),
  mix({ section: { kind: 'typed', b: 600, h: 800, A: 280000, I: 1.6e10, yb: 450, bw: 150, hf: 150 } }), mix({ section: { kind: 'typed', b: 600, h: 800, A: 280000, I: 1.6e10, yb: 450, bw: 150, hf: 50 } }),
  mix({ section: { kind: 'typed', b: 200, h: 300, A: 5e4, I: 4e8, yb: 100 } }), mix({ section: { kind: 'typed' } }), mix({ section: { kind: 'typed', b: 'x', h: '700', A: ' 1e5 ', bw: 1000, hf: 9999 } }),
  mix({ section: { b: 100, h: 200 }, strand: { ...base.strand, Aps: 800, eMid: 80 } }), mix({ section: { b: 5000, h: 5000 } }), mix({ section: { b: 1, h: 1 } }),
  mix({ loads: { selfWeight: 4.2, wSd: 1, wL: 1 } }), mix({ loads: { selfWeight: 0, wSd: 1, wL: 1 } }), mix({ loads: { selfWeight: 'x' } }), mix({ loads: { selfWeight: '3.5' } }),
  mix({ loads: { wSd: '12', wL: ' 8 ' } }), mix({ loads: { wSd: 'abc', wL: true } }), mix({ loads: { wSd: null, wL: [] } }), mix({ loads: [] }), mix({ loads: 5 }), mix({ section: 7, strand: 'x', losses: null, concrete: [], loads: undefined }),
  mix({ L: '12000' }), mix({ L: 'x' }), mix({ L: -5 }), mix({ L: 1e300 }),
  { strand: { fpu: 2100, Aps: 2000, fpi: 1700, type: 'low', eMid: 220 }, L: 20000, loads: { wSd: 10, wL: 15 }, section: { kind: 'typed', b: 1200, h: 900, A: 4e5, I: 2.7e10, yb: 500, bw: 200, hf: 180 } },
  { strand: { Aps: 4000, fpu: 1000, type: 'bar' }, L: 8000 }, { strand: { fpu: 1000, fpi: 300 }, losses: { total: 40 } },
  mix({ strand: { ...base.strand, fpu: 1000, fpi: 300 }, losses: { atTransfer: 30, total: 50 } }),
];
const out = [];
inputs.forEach((x, i) => {
  const input = clean(x);
  const ent = { in: x === undefined ? null : input, undef: x === undefined };
  const cl = clean(P.cleanPrestress(x));
  if (cl === null) ent.clean = null;                      // otherwise the check's `input` is the cleaned figures
  const res = P.prestressCheck(x);
  ent.check = clean(res);
  ent.problems = clean(P.prestressProblems(res, { t }));
  if (res.rows && res.klass) { ent.table = clean(P.prestressTable(res, t)); if (i < 24) ent.tableLen = clean(P.prestressTable(res, t, len)); }
  out.push(ent);
});
const nums = [0, -0, 0.004, -0.004, 0.005, -0.005, 1.005, -1.005, 12.5, -12.5, 123.456, -0.5, 1e-9, NaN, Infinity, null, undefined, 1e21, 2.5, 0.125, -2.5];
const numCases = [];
for (const v of nums) for (const u of ['MPa', 'mm', 'kN·m', '']) numCases.push({ v: v === undefined ? null : Number.isNaN(v) ? 'NaN' : v === Infinity ? 'Infinity' : v, undef: v === undefined, unit: u, out: P.prestressNum(v, u) });
process.stdout.write(JSON.stringify({ cases: out, nums: numCases, strands: P.STRAND_TYPES }) + '\n');

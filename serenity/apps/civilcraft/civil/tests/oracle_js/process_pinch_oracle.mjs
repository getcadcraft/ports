// Oracle for process/pinch.js (0.17.0): problemTable, compositeCurves, areaTarget, tradeoff, minUnits and segmentsFromEnthalpy (with a
// stub flash whose enthalpy has a latent jump) on a spread of stream sets (the classic four-stream problem, own film coefficients,
// equal temperatures, one-sided sets, zero CP, hostile numbers). Output JSON [{ api, streams, ... , out }]; NaN and undefined are null.
// usage: JSAPP=<folder holding the 0.17.0 app/> node process_pinch_oracle.mjs > process_pinch_oracle.json   (default folder: civilcraft-0.17.0)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || process.argv[2] || 'civilcraft-0.17.0';
const P = await import(pathToFileURL(path.resolve(app, 'app/process/pinch.js')).href);
const clean = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const S = (Ts, Tt, CP, h) => (h === undefined ? { Ts, Tt, CP } : { Ts, Tt, CP, h });
const sets = {
  classic: [S(250, 40, 15), S(200, 80, 25), S(20, 180, 20), S(140, 230, 30)],
  film: [S(250, 40, 15, 500), S(200, 80, 25, 2000), S(20, 180, 20, 800), S(140, 230, 30, 0)],
  threshold: [S(180, 60, 30), S(150, 30, 15), S(30, 135, 20)],
  hotOnly: [S(200, 50, 10), S(150, 40, 20)],
  coldOnly: [S(20, 100, 10), S(30, 150, 20)],
  same: [S(100, 50, 10), S(50, 100, 10)],
  zeroCP: [S(200, 50, 0), S(20, 120, 10)],
  flat: [S(100, 100, 10), S(20, 120, 10)],
  one: [S(150, 50, 40)],
  many: [S(300, 100, 12), S(280, 120, 8), S(240, 60, 20), S(150, 70, 35), S(40, 250, 18), S(60, 200, 25), S(90, 160, 9), S(30, 140, 14)],
  close: [S(100.0000000001, 50, 10), S(50.0000000002, 100, 10), S(75, 25, 5), S(25, 75, 5)],
  neg: [S(100, -50, 10), S(-80, 60, 10)],
  big: [S(1e6, 5e5, 1e3), S(4e5, 8e5, 2e3)],
  nan: [S(NaN, 50, 10), S(20, 120, 10)],
  empty: [],
};
const dts = [0, 1, 10, 20, 35, 100, 1000];
const out = [];
for (const [name, streams] of Object.entries(sets)) {
  for (const d of dts) {
    const r = { name, dTmin: d, streams };
    r.problemTable = clean(P.problemTable(streams, d));
    r.composite = clean(P.compositeCurves(streams, d));
    r.area = clean(P.areaTarget(streams, d));
    r.area500 = clean(P.areaTarget(streams, d, 500));
    r.units = clean(P.minUnits(streams, d));
    out.push(r);
  }
}
const trade = [];
for (const [name, streams] of Object.entries(sets)) {
  trade.push({ name, streams, dTs: [5, 10, 20, 40], out: clean(P.tradeoff(streams, [5, 10, 20, 40])) });
  trade.push({ name, streams, dTs: [10, 30], h: 250, out: clean(P.tradeoff(streams, [10, 30], 250)) });
}
const flash = { flashPT: (T, Pr, z) => ({ H: 30 * T + (T > 100 ? 40000 : 0) + Pr * 0.01 + z.length }) };
const seg = [];
for (const [sIn, sOut, n] of [[{ F: 2, T: 20, P: 101325, z: [1, 2], H: 30 * 20 + 101325 * 0.01 + 2 }, { T: 180 }, 12], [{ F: 1, T: 20, P: 1000, z: [1], H: 700 }, { T: 20 }, 4],
  [{ F: 3, T: 200, P: 5e5, z: [1, 2, 3], H: 30 * 200 + 40000 + 5e5 * 0.01 + 3 }, { T: 40 }, 8], [{ F: 1, T: 90, P: 1e5, z: [], H: 2700 + 1000 }, { T: 110 }, 1], [{ F: 1, T: 50, P: 1e5, z: [], H: 0 }, { T: 150 }, 0], [{ F: 1, T: 50, P: 1e5, z: [] }, { T: 150 }, 3]]) {
  seg.push({ sIn, sOut, n, out: clean(P.segmentsFromEnthalpy(flash, sIn, sOut, n)) });
}
seg.push({ sIn: { F: 2, T: 20, P: 101325, z: [1, 2], H: 1000 }, sOut: { T: 180 }, n: null, out: clean(P.segmentsFromEnthalpy(flash, { F: 2, T: 20, P: 101325, z: [1, 2], H: 1000 }, { T: 180 })) });
process.stdout.write(JSON.stringify({ cases: out, trade, seg }) + '\n');

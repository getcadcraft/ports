// The Node oracle for insul.js (BimCraft 0.17.0). Writes <out-dir>/insul_oracle.json.
//   node tests/oracle_js/insul.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { imp, write } from './pure.mjs';
const I = await imp(process.argv[3], 'insul.js');
const tr = (f) => { try { return { ok: f() }; } catch (e) { return { err: e.message }; } };
const lists = [
  [30, 33, 36, 39, 42, 45, 48, 51, 52, 53, 54, 55, 56, 56, 56, 56], [20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 42, 44, 46, 48, 50],
  [40, 43, 46, 49, 52, 55, 58, 59, 60, 61, 62, 63, 63, 63, 63, 63], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], [100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100],
  [25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25, 25], [-100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100, -100],
  [60, 62, 64, 66, 68, 70, 71, 72, 72, 72, 72, 70, 66, 62, 58, 54], [45.5, 47.2, 49.9, 51.1, 53.3, 55.5, 57.7, 58.1, 58.9, 59.6, 60.2, 61.1, 61.7, 62.3, 62.9, 63.4],
  ['30', 33, 36, 39, 42, 45, 48, 51, 52, 53, 54, 55, 56, 56, 56, 56], [30, 33, 36, 39, 42, 45, 48, 51, 52, 53, 54, 55, 56, 56, 56], [30, 33, 36, 39, 42, 45, 48, 51, 52, 53, 54, 55, 56, 56, 56, 'x'], [30, 33, 36, 39, 42, 45, 48, 51, 52, 53, 54, 55, 56, 56, 56, null], [30, 33, 36, 39, 42, 45, 48, 51, 52, 53, 54, 55, 56, 56, 56, 'Infinity'],
  [30, 33, 36, 39, 42, 45, 48, 51, 52, 53, 54, 55, 56, 56, 56, ''], null, 'abc', [], {}, [true, 33, 36, 39, 42, 45, 48, 51, 52, 53, 54, 55, 56, 56, 56, 56],
];
for (let k = 0; k < 40; k++) lists.push(Array.from({ length: 16 }, (_, i) => Math.round((20 + 30 * Math.sin(k * 0.7 + i * 0.4) + k + i * 2) * 10) / 10));
const out = { air: [], imp: [], law: [], crit: [], bands: [], consts: { THIRD_OCTAVES: I.THIRD_OCTAVES, REF_AIRBORNE: I.REF_AIRBORNE, REF_IMPACT: I.REF_IMPACT, SPECTRUM_1: I.SPECTRUM_1, SPECTRUM_2: I.SPECTRUM_2, MATERIALS: I.MATERIALS } };
for (const l of lists) { out.air.push({ in: l, out: tr(() => I.airborneRating(l)) }); out.imp.push({ in: l, out: tr(() => I.impactRating(l)) }); }
for (const [m, f] of [[100, 500], [1, 1], [250, 1000], [0.5, 4000], [0, 100], [-5, 100], [2300 * 0.2, 125], [1e6, 1e6]]) out.law.push({ m, f, out: I.massLawR(m, f) });
const panels = [];
for (const [k, mt] of Object.entries(I.MATERIALS)) for (const h of [0.005, 0.012, 0.1, 0.2, 0.5, 1]) panels.push({ k, ...mt, h });
panels.push({ rho: 2300, E: 25e9, h: 0.2 }, { rho: 2300, E: 25e9, nu: 0.2, h: 0 }, { rho: 0, E: 1, nu: 0.2, h: 0.1 });
for (const p of panels) { out.crit.push({ p, out: I.criticalFrequency(p) }); out.bands.push({ p, out: I.massLawBands(p) }); }
write(process.argv[2] || '.', 'insul_oracle.json', out);

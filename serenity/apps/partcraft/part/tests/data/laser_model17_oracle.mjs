// Oracle for the 0.17 changes of laser/laser-model.js (MW.1341 `kept` on an off layer, MW.1796 job.kerfGrid, and putBack / onlyThis that use
// `kept`) plus cleanJob, jobFor, turnAllOff, putBack and onlyThis on the 0.17.0 module: cases as JSON { fn, args, out [, after] }.
// usage: JSAPP=<folder holding the 0.17.0 app/> node laser_model17_oracle.mjs > laser_model17_oracle.json   (default folder: partcraft-0.17.0)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || 'partcraft-0.17.0';
const M = await import(pathToFileURL(path.resolve(app, 'app/laser/laser-model.js')).href);
const cases = [];
const clean = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const cp = (v) => (v === undefined ? undefined : JSON.parse(JSON.stringify(v)));
const kept = (mode, extra = {}) => ({ mode, speed: 1200, power: 60, passes: 2, ...extra });
const jobs = [
  { layers: [{ name: 'A', mode: 'off', kept: kept('cut') }, { name: 'B', mode: 'cut' }] },
  { layers: [{ name: 'A', mode: 'off', kept: kept('engrave', { speed: 9e9, power: -5 }) }] },
  { layers: [{ name: 'A', mode: 'off', kept: kept('off') }, { name: 'B', mode: 'off', kept: kept('bogus') }, { name: 'C', mode: 'off', kept: 'x' }, { name: 'D', mode: 'off', kept: null }, { name: 'E', mode: 'off', kept: [1] }] },
  { layers: [{ name: 'A', mode: 'cut', kept: kept('fill') }] },
  { layers: [{ name: 'A', mode: 'off', kept: kept('image') }, { name: 'B', mode: 'off', kept: kept('fill', { more: [kept('cut')] }) }] },
  { layers: [{ name: 'A', mode: 'off', kept: { mode: 'score' } }, { name: 'B', mode: 'off', kept: { mode: 'offsetfill', speed: 'fast' } }] },
  { layers: [], kerfGrid: { nominal: 0.2, step: 0.01, count: 5 } },
  { layers: [], kerfGrid: { nominal: 0.2, step: 0.01, count: 5.5 } },
  { layers: [], kerfGrid: { nominal: 0.05, step: 0.01, count: 5 } },
  { layers: [], kerfGrid: { nominal: 0.2, step: 0.0005, count: 5 } },
  { layers: [], kerfGrid: { nominal: 0.2, step: 0.01, count: 0 } },
  { layers: [], kerfGrid: { nominal: 99, step: 9, count: 99 } },
  { layers: [], kerfGrid: { nominal: '0.3', step: '0.02', count: '3' } },
  { layers: [], kerfGrid: {} }, { layers: [], kerfGrid: [] }, { layers: [], kerfGrid: 'x' }, { layers: [], kerfGrid: null }, { layers: [], kerfGrid: { nominal: NaN, step: 1, count: 1 } },
  { layers: [], kerfGrid: { nominal: 1, step: 1, count: 2 }, order: ['A', 'A'], place: { dx: 1 } },
];
for (const j of jobs) { const a = cp(j); cases.push({ fn: 'cleanJob', args: clean([a]), out: clean(M.cleanJob(a)) }); }
// putBack / onlyThis with kept
const base = M.cleanJob({ layers: [{ name: 'A', mode: 'off', kept: kept('engrave') }, { name: 'B', mode: 'off' }, { name: 'C', mode: 'cut' }, { name: 'D', mode: 'off', kept: kept('fill') }] });
const mems = [undefined, null, {}, { B: { name: 'B', mode: 'score' } }, { A: { name: 'A', mode: 'cut', speed: 1 } }, { Z: { name: 'Z', mode: 'cut' } }];
for (const keepOff of [false, true, undefined]) for (const mem of mems) {
  const j = cp(base); const n = M.putBack(j, cp(mem), keepOff);
  cases.push({ fn: 'putBack', args: clean([base, mem ?? null, keepOff ?? null]), out: clean(n), after: clean(j) });
}
for (const name of ['A', 'B', 'C', 'D', 'Q']) for (const mem of mems) for (const j0 of [base, (() => { const t = cp(base); M.turnAllOff(t); return t; })()]) {
  const j = cp(j0); const r = M.onlyThis(j, name, cp(mem));
  cases.push({ fn: 'onlyThis', args: clean([j0, name, mem ?? null]), out: clean(r), after: clean(j) });
}
{ const j = cp(base); const r = M.turnAllOff(j); cases.push({ fn: 'turnAllOff', args: clean([base]), out: clean(r), after: clean(j) }); }
for (const names of [['A', 'B', 'C'], ['C', 'X', 'A'], [], ['A', 'A']]) cases.push({ fn: 'jobFor', args: clean([base, names]), out: clean(M.jobFor(cp(base), names)) });
console.log(JSON.stringify(cases));

// The Node oracle for coves-shape.js and the number-and-row parts of render-bim.js (BimCraft 0.17.0).
//   node tests/fp19f2_f_oracle.mjs <out-file> <bimcraft-0.17.0 release folder> <scratch dir>
// render-bim.js imports three and the viewer: the oracle cuts bimSunBase, bimSun, coveColor and lampOp out of the unchanged source into a
// scratch file (with the imports they need, and a ModelWriter that records the rows it is given).
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const url = (f) => pathToFileURL(path.join(APP, f)).href;
const src = fs.readFileSync(path.join(APP, 'render-bim.js'), 'utf8');
const lines = src.split('\n');
const grab = (a, b) => lines.slice(a - 1, b).join('\n');
const findLine = (re) => lines.findIndex((l) => re.test(l)) + 1;
const endOf = (start) => { for (let i = start; i < lines.length; i++) if (lines[i] === '}') return i + 1; return start; };
const sunBase = findLine(/^export function bimSunBase/), sun = findLine(/^export function bimSun\(/), cove = findLine(/^function coveColor/), lamp = findLine(/^export function lampOp/);
const body = [`import { sunPosition } from '${url('render/sun.js')}';`, `import { isGlowRgb } from '${url('coves-shape.js')}';`,
  `class ModelWriter { constructor() {} run(f) { return f(); } upsertPset(id, name, rows) { globalThis.__rows = [id, name, rows]; } }`,
  `const KINDS = ['point', 'spot', 'area']; const LAMP_PSET = 'CadCraft_Light';`, grab(findLine(/^const hexOk/), findLine(/^const num = /)), grab(sunBase, endOf(sunBase)), grab(sun, endOf(sun)), grab(cove, endOf(cove)), grab(lamp, endOf(lamp)),
  'export { coveColor };'].join('\n');
const copy = path.join(path.resolve(process.argv[4]), 'render-bim-x.mjs');
fs.writeFileSync(copy, body);
const RB = await import(pathToFileURL(copy).href);
const CS = await import(url('coves-shape.js'));
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const dc = (a) => (a === undefined ? undefined : JSON.parse(JSON.stringify(a)));
const add = (fn, args, f) => { let out; try { out = clean(f(...args.map(dc))); } catch (e) { out = { $throws: true }; } cases.push({ fn, args: clean(args), out }); };
const SITES = [null, { lat: 40, lon: -105, north: [0, 1] }, { lat: -33.9, lon: 151.2, north: [0, 1] }, { lat: 51.5, lon: -0.1, north: [0.6, 0.8] }, { lat: 78, lon: 15, north: [1, 0] }, { lat: 89, lon: 0 }, { lat: 0, lon: 179.9, north: [-1, 0] }, { lat: 35, lon: 139.7, north: [0, -1] }];
for (const s of SITES) add('bimSunBase', [s], RB.bimSunBase);
const SETS = [null, {}, { sun: { month: 12, day: 21, hour: 12 } }, { sun: { month: 3, day: 20, hour: 7.5 } }, { sun: { hour: 2 } }, { sun: { hour: 23 } }, { sun: { month: 1, day: 1, hour: 9.25, year: 2028 } }, { sun: { lat: 10, lon: 20, tz: 1 } }, { sun: { month: 2, day: 29, year: 2028, hour: 11 } }, { sun: { month: 13, day: 5 } }, { sun: { month: 6.5 } }];
const PLACES = [null, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1], [0, 0, -1, 0, 0, 1, 0, 0, 1, 0, 0, 0, 5, 6, 7, 1], [0.8, 0.6, 0, 0, -0.6, 0.8, 0, 0, 0, 0, 1, 0, 1, 2, 3, 1]];
for (const s of SITES) for (const st of SETS) for (const p of PLACES) if ((SITES.indexOf(s) + SETS.indexOf(st) + PLACES.indexOf(p)) % 3 === 0) add('bimSun', [s, st, p], RB.bimSun);
for (const k of ['#ffa050', '#ffb878', '#ffc489', '#ffdbba', '#ffece0', '#fff9fd', '#FFA050', '#ffa051', '#e6e3dc', '#fff', 'ffa050', '', '#ffb87', '#gggggg', '#ffc88a', '#ffd0a0']) add('coveColor', [k], RB.coveColor);
for (let i = 0; i < CS.KELVIN_MAX; i += 0) break;
for (const k of [2200, 2300, 2650, 2700, 2701, 3000, 3500, 4000, 4500, 5000, 5800, 6500, 100, 99999, 0, -5, '3500', 'x', null, 2200.5]) add('kelvinRgb', [k], CS.kelvinRgb);
const STRIPS = [undefined, null, {}, { on: false }, { on: 'false' }, { on: 0 }, { on: true, kelvin: 2500, brightness: 50 }, { kelvin: 9000, brightness: 200 }, { kelvin: 1000, brightness: -4 }, { kelvin: 'warm', brightness: '70' }, { kelvin: 3333.3, brightness: 60.5 }, 'x', 5, []];
for (const s of STRIPS) { add('cleanStrip', [s], CS.cleanStrip); add('stripColor', [s], CS.stripColor); }
for (const c of [[1, 0.627, 0.314], [255, 160, 80], [255, 196, 137], [1, 1, 1], [0, 0, 0], [255, 196, 138], [0.5, 0.5, 0.5], [255, 249, 253], [2, 1, 1]]) add('isGlowRgb', [c], (a) => CS.isGlowRgb(...a));
for (const k of [0, 255, 100]) add('isGlowRgb', [[CS.kelvinRgb(3000 + k)[0] / 255, CS.kelvinRgb(3000 + k)[1] / 255, CS.kelvinRgb(3000 + k)[2] / 255]], (a) => CS.isGlowRgb(...a));
add('coveProfile', [], () => CS.coveProfile()); add('coveProfile', [100, 300], CS.coveProfile); add('coveProfile', [undefined, 250], CS.coveProfile); add('stripProfile', [], CS.stripProfile);
// strip lamps: a straight run of 3 points, a closed square, two pieces, with a ring of 4 points per section
const ring = (c) => [[c[0], c[1] - 10, c[2]], [c[0] + 10, c[1], c[2]], [c[0], c[1] + 10, c[2]], [c[0] - 10, c[1], c[2]]];
const mk = (pts, per = 4) => ({ points: pts.flatMap((c) => ring(c).slice(0, per)), length: 0 });
const P3 = [[0, 0, 100], [1500, 0, 100], [3000, 0, 100]], SQ = [[0, 0, 0], [2000, 0, 0], [2000, 2000, 0], [0, 2000, 0]];
const lens = (pts, closed) => { let t = 0; for (let i = 0; i < (closed ? pts.length : pts.length - 1); i++) { const a = pts[i], b = pts[(i + 1) % pts.length]; t += Math.hypot(b[0] - a[0], b[1] - a[1]); } return t; };
const pc = (pts, closed = false) => ({ pts: pts.map((p) => [p[0], p[1]]), closed });
for (const strip of [undefined, { brightness: 100 }, { brightness: 30, kelvin: 4000 }, { on: false }, { brightness: 0 }]) {
  for (const [pcs, sets, closed] of [[[pc(P3)], [P3], false], [[pc(SQ, true)], [SQ], true], [[pc(P3), pc(SQ, true)], [P3, SQ], false], [[pc(P3)], [[[0, 0, 0], [20000, 0, 0]]], false]]) {
    const pts = sets.flat(); const m = mk(pts); m.length = sets.reduce((t, s) => t + lens(s, closed), 0);
    add('stripLamps', [m, pcs, strip, {}], (a, b, c, d) => CS.stripLamps(a, b, c, d));
    add('stripLamps', [m, pcs, strip, { step: 200, max: 5 }], (a, b, c, d) => CS.stripLamps(a, b, c, d));
  }
}
add('stripLamps', [{ points: [], length: 0 }, [pc(P3)], {}, {}], (a, b, c, d) => CS.stripLamps(a, b, c, d));
add('stripLamps', [{ points: [[0, 0, 0], [1, 1, 1], [2, 2, 2]], length: 5 }, [pc(P3)], {}, {}], (a, b, c, d) => CS.stripLamps(a, b, c, d));
add('stripLamps', [{ points: [[0, 0, 0], [1, 1, 1], [2, 2, 2]], length: 5 }, [], {}, {}], (a, b, c, d) => CS.stripLamps(a, b, c, d));
const PATCHES = [{}, { kind: 'spot' }, { kind: 'Spot' }, { kind: 'bogus' }, { kind: null }, { lumens: 1200.6 }, { lumens: 0 }, { lumens: 9e9 }, { lumens: 'x' }, { lumens: null }, { lumens: '500' }, { color: '#FFAA00' }, { color: 'red' }, { color: '#fff' }, { color: 5 }, { angle: 3 }, { angle: 200 }, { angle: 45.5 }, { angle: 'a' }, { on: false }, { on: 0 }, { on: 'yes' }, { on: null }, { kind: 'area', lumens: 800, color: '#00ff00', angle: 60, on: true }];
for (const p of PATCHES) add('lampOp', [7, p], (id, patch) => { globalThis.__rows = null; RB.lampOp(id, patch)({ W: 0, api: 0, mid: 0 }); return globalThis.__rows; });
fs.writeFileSync(process.argv[2], JSON.stringify({ generator: 'fp19f2_f_oracle.mjs', cases }));
console.log('cases', cases.length, fs.statSync(process.argv[2]).size);

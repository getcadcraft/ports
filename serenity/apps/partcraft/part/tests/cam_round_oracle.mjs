// The Node oracle for the stand-alone parts of cam-radial.js (roundArea, radialSpokes, spiralCurve, cutCurve) and cam-bore.js
// (minorDiameter, boreRadii, leadHalf, levelsOf, pickedRounds) of PartCraft 0.17.0. The modules are copied to the OS temp
// directory with imports made absolute (cam-bore's design-features import, which only threadForRound uses, is replaced by an
// empty stub) and their private names exported; the JS under test is unchanged. Writes tests/data/cam_round_oracle.json.
//   node tests/cam_round_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_round_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_round_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
const dir = mkdtempSync(join(tmpdir(), 'cr-'));
writeFileSync(join(dir, 'stub.mjs'), 'export const holeThread = () => null;\n');
const load = async (name, extra, stub) => {
  let src = readFileSync(new URL(name, appDir), 'utf8').replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`) + extra;
  if (stub) src = src.replace(/from 'file:[^']*design-features\.js'/, `from 'file://${join(dir, 'stub.mjs')}'`);
  const file = join(dir, name.replace('.js', '.mjs'));
  writeFileSync(file, src);
  return import('file://' + file);
};
const R = await load('cam-radial.js', '');
const B = await load('cam-bore.js', '\nexport { levelsOf, pickedRounds, leadHalf };\n', true);
const CP = await load('cam-paths.js', '\nexport { Path };\n');
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.message }; } cases.push({ fn, input: enc(input), out: enc(out) }); };

// roundArea
const boxes = [{ min: [0, 0, 0], max: [40, 30, 10] }, { min: [-20, -20, 0], max: [20, 20, 5] }, { min: [5, 5, 0], max: [6, 6, 1] }];
const params = [{}, { centerX: 10, centerY: 5 }, { radiusIn: 3 }, { radiusOut: 12, radiusIn: 2 }, { radiusOut: 2, radiusIn: 2 }, { radiusIn: -4 }, { radiusOut: null, centerX: null }, { radiusOut: 100, radiusIn: 99.9999999 }, { centerX: 0 }];
for (const box of boxes) for (const p of params) run('roundArea', { box, p }, () => R.roundArea({ box }, p));
// radialSpokes
for (const [angle, rOut, rIn, s, start, sweep] of [[10, 20, 0, 1], [1, 25, 0, 0.5], [7, 25, 2, 1], [45, 10, 0, 2], [10, 20, 0, 1, 30, 120], [10, 20, 3, 1, 0, 360], [3, 20, 0, 1, 10, 359.9999999999], [0.02, 20, 0, 1], [90, 5, 0, 0.1, 0, 90], [13, 30, 1, 2, -45, 200], [400, 10, 0, 1], [360, 10, 0, 1, 0, 360]]) {
  const a = [angle, rOut, rIn, s]; if (start !== undefined) a.push(start); if (sweep !== undefined) a.push(sweep);
  run('radialSpokes', { angle, rOut, rIn, s, start, sweep }, () => R.radialSpokes(...a));
}
// spiralCurve
for (const [c, rIn, rOut, pitch, sense] of [[[0, 0], 0, 20, 2, 1], [[5, 5], 3, 20, 1.5, -1], [[0, 0], 0, 5000, 1, 1], [[1, 2], 0, 20, 0.005, 1], [[0, 0], 5, 5.5, 2, 1], [[2, 3], 10, 10, 1, -1]]) run('spiralCurve', { c, rIn, rOut, pitch, sense }, () => {
  const s = R.spiralCurve(c, rIn, rOut, pitch, sense);
  return { total: s.total, turns: s.turns, at: [0, 0.01, 0.1, 0.33, 0.5, 0.77, 0.999, 1].map((u) => s.at(u)), radius: [0, 0.5, 1, 2, 3.7, 40, 1e4].map((w) => s.radius(w)) };
});
// cutCurve with a mock dropper
const mkDr = (R0, cx, cy, rad2, wave) => ({ R: R0, ok: (x, y) => (x - cx) * (x - cx) + (y - cy) * (y - cy) < rad2, tip: (x, y) => 2 + 0.03 * x * y - 0.012 * x * x + 0.008 * y * y + wave * Math.abs((x - cx) % 3 - 1.5) });
const curves = {
  circle: (u) => [10 + 8 * Math.cos(2 * Math.PI * u), 8 + 8 * Math.sin(2 * Math.PI * u)],
  line: (u) => [-5 + 40 * u, 8],
  wave: (u) => [30 * u, 8 + 5 * Math.sin(12 * u)],
  spiral: (u) => { const s = R.spiralCurve([10, 8], 0, 12, 1.5, 1); return s.at(u); },
};
run('curves', {}, () => Object.keys(curves));
for (const cn of Object.keys(curves)) for (const [dr, n, tol] of [[[1, 10, 8, 49, 0], 40, 0.01], [[1, 10, 8, 400, 0.02], 60, 0.01], [[2, 10, 8, 30, 0.05], 90, 0.005], [[1, 0, 0, 1, 0], 20, 0.01], [[1, 10, 8, 130, 0.1], 200, 0.05]]) run('cutCurve', { cn, dr, n, tol }, () => R.cutCurve(mkDr(...dr), curves[cn], n, { tol }));
run('cutCurve', { cn: 'line', dr: [1, 10, 8, 49, 0], n: 40, def: true }, () => R.cutCurve(mkDr(1, 10, 8, 49, 0), curves.line, 40));
// bore
for (const [d, p, inside] of [[10, 1.5, true], [10, 1.5, false], [6, 1, true], [0, 0, false], [24, 3, false]]) run('minorDiameter', { d, p, inside }, () => B.minorDiameter(d, p, inside));
for (const [f, c, s] of [[5, 3, 0.5], [2, 3, 0.5], [5, 1, 5], [3, 0, 1], [3, 3, 0.9], [10, 4, 0.7], [0.5, 2, 1]]) run('boreRadii', { f, c, s }, () => B.boreRadii(f, c, s));
for (const [params, st, h, clamp] of [[{ clearance: 2, retract: 1, bottomOff: 0, feedHeight: 1 }, 10, { top: 8, bottom: 0 }], [{ clearance: 2, retract: 5, bottomOff: -1, feedHeight: 1, top: 9, bottom: 1 }, 10, { top: 8, bottom: 0 }], [{ clearance: 2, retract: 1, bottomOff: 0.5, feedHeight: 2, top: null, bottom: null }, 10, { top: 8, bottom: 0 }, 15], [{ clearance: 2, retract: 1, bottomOff: 0, feedHeight: 1, top: 12 }, 10, { top: 8, bottom: 0 }, 3]]) run('levelsOf', { params, st, h, clamp }, () => B.levelsOf({ params }, { model: { stock: { max: [0, 0, st] } }, clampZ: clamp }, h));
// pickedRounds with a mock model
const infos = [{ c: [5, 5], r: 3, top: 10, bottom: 0, hole: true, full: true, through: true }, { c: [9, 5], r: 2, top: 10, bottom: 2, hole: false, full: true }, { c: [1, 1], r: 2, hole: true, full: false }, null];
const mm = { faceIndex: (ref) => (ref.name === 'gone' ? -1 : Number(ref.name)), cylinderInfo: (i) => infos[i] };
for (const [names, bosses] of [[['0'], false], [['0', '1'], true], [['1'], false], [['2'], false], [['3'], true], [['gone'], false], [[], false], [['0', 'gone'], true]]) run('pickedRounds', { names, bosses, infos }, () => B.pickedRounds({ geo: { faces: names.map((name) => ({ name })) } }, mm, bosses));
// leadHalf
for (const [c, rho, a, z, ccw, f, out] of [[[0, 0], 4, 0, -2, true, 300, true], [[3, 4], 2.5, 1.2, 1, false, 100, false], [[0, 0], 1, 3.5, 0, true, 50, false]]) run('leadHalf', { c, rho, a, z, ccw, f, out }, () => { const P = new CP.Path(); P.rapid(0, 0, 5); B.leadHalf(P, c, rho, a, z, ccw, f, out); return { moves: P.moves, pos: P.pos }; });
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');

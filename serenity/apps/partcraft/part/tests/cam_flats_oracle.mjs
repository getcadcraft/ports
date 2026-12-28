// The Node oracle for the stand-alone geometry of cam-flats.js (PartCraft 0.17.0): floorArea, goodRuns and the private
// splitWhere and outside. The module is copied to the OS temp directory with imports made absolute and the private names
// exported; the JS is unchanged. The model is a mock (faceLoops, tol, heightAt written with comparisons and arithmetic so both
// sides compute the same). Writes tests/data/cam_flats_oracle.json, read by tests/cam_flats_oracle.rs.
//   node tests/cam_flats_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_flats_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_flats_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
const dir = mkdtempSync(join(tmpdir(), 'cl-'));
const src = readFileSync(new URL('cam-flats.js', appDir), 'utf8').replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`) + '\nexport { splitWhere, goodRuns, outside };\n';
const file = join(dir, 'cam-flats-copy.mjs');
writeFileSync(file, src);
const F = await import('file://' + file);
const O = await import(new URL('cam-offset.js', appDir).href);
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.message }; } cases.push({ fn, input: enc(input), out: enc(out) }); };
const rect = (x0, y0, x1, y1, ccw = true) => { const p = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]; if (!ccw) p.reverse(); return p.map((a, i) => O.line(a, p[(i + 1) % 4])); };

// floors: loops and the height of the part around them
const floors = {
  // walls on the left (x < 0) and top (y > 20); open on the right and bottom
  corner: { z: 2, loops: [rect(0, 0, 30, 20)], h: (x, y) => (x < 0 || y > 20 ? 9 : -Infinity) },
  // a pocket: walls all round
  pocket: { z: 2, loops: [rect(0, 0, 30, 20)], h: (x, y) => (x < 0 || x > 30 || y < 0 || y > 20 ? 9 : -Infinity) },
  // a floor with nothing around it (open everywhere)
  island: { z: 2, loops: [rect(0, 0, 30, 20)], h: () => -Infinity },
  // a pocket with an island: the hole's outline is wall
  ring: { z: 2, loops: [rect(0, 0, 40, 30), rect(12, 8, 28, 22, false)], h: (x, y) => (x < 0 || x > 40 || y < 0 || y > 30 || (x > 12 && x < 28 && y > 8 && y < 22) ? 9 : -Infinity) },
  // a round pocket
  round: { z: 1, loops: [[O.circle([20, 20], 12)]], h: (x, y) => ((x - 20) * (x - 20) + (y - 20) * (y - 20) > 144 ? 7 : -Infinity) },
  // a step: wall below the part only where it is higher than the floor by more than the tolerance
  step: { z: 2, loops: [rect(0, 0, 30, 20)], h: (x, y) => (x < 0 ? 2.01 : y > 20 ? 2.2 : x > 30 ? 5 : -Infinity) },
  // half open: left wall only
  leftwall: { z: 0, loops: [rect(0, 0, 25, 25)], h: (x) => (x < 0 ? 4 : -Infinity) },
  // an L-shaped floor with walls on the inside corner sides
  lshape: { z: 3, loops: [[O.line([0, 0], [30, 0]), O.line([30, 0], [30, 10]), O.line([30, 10], [10, 10]), O.line([10, 10], [10, 30]), O.line([10, 30], [0, 30]), O.line([0, 30], [0, 0])]], h: (x, y) => (x > 10 && y > 10 ? 9 : x < 0 ? 9 : -Infinity) },
};
run('floorsIn', {}, () => Object.fromEntries(Object.entries(floors).map(([k, f]) => [k, { z: f.z, loops: f.loops }])));
for (const [fn, f] of Object.entries(floors)) for (const [d, tol] of [[2, 0.001], [3.5, 0.01], [0.5, 0.0005], [20, 0.001]]) run('floorArea', { fn, d, tol }, () => {
  const model = { tol, faceLoops: () => ({ z: f.z, loops: f.loops }), heightAt: f.h };
  return F.floorArea(model, 0, d);
});
// splitWhere / outside / goodRuns
const prims = { line: O.line([0, 0], [20, 0]), arc: O.arc([0, 0], 10, 0, Math.PI), cw: O.arc([5, 5], 4, 1, -2.5), short: O.line([0, 0], [0.3, 0]), long: O.line([0, 0], [5000, 0]) };
run('primsIn', {}, () => prims);
const goods = { all: () => true, none: () => false, half: (u) => u < 0.5, mid: (u) => u > 0.3 && u < 0.7, ends: (u) => u < 0.2 || u > 0.8, thirds: (u) => Math.floor(u * 3) % 2 === 0, tiny: (u) => u < 0.0000001 };
for (const [pn, p] of Object.entries(prims)) for (const [gn, g] of Object.entries(goods)) for (const ds of [0.5, 2]) run('splitWhere', { pn, gn, ds }, () => F.splitWhere(p, g, ds));
for (const [pn, p] of Object.entries(prims)) for (const [u, off] of [[0, 0.05], [0.5, 0.05], [1, -0.3], [0.25, 1]]) run('outside', { pn, u, off }, () => F.outside(p, u, off));
const pgood = { all: () => true, none: () => false, left: (q) => q[0] < 15, band: (q) => q[1] > 5 && q[1] < 15, notnear: (q) => (q[0] - 10) ** 2 + (q[1] - 10) ** 2 > 16 };
const loopsG = { sq: rect(0, 0, 30, 20), tri: [O.line([0, 0], [20, 0]), O.line([20, 0], [10, 17]), O.line([10, 17], [0, 0])], disc: [O.circle([10, 10], 9)], big: rect(-50, -50, 50, 50) };
run('loopsG', {}, () => loopsG);
for (const [ln, l] of Object.entries(loopsG)) for (const [gn, g] of Object.entries(pgood)) for (const ds of [0.5, 3]) run('goodRuns', { ln, gn, ds }, () => F.goodRuns(l, g, ds));
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');

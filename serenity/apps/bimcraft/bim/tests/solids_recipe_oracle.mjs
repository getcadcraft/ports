// The Node oracle for the recipe part of solids-model.js (BimCraft 0.17.0): exactArea, cleanRecipe (every refusal and what it makes whole), recipeVolume,
// toWorld, toLocal. Writes tests/data/solids_recipe_oracle.json.
//   node tests/solids_recipe_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const M = await B.imp('solids-model.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const tryit = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message), fill: clean(e.fill ?? null) }; } };
const rect = [[0, 0], [1000, 0], [1000, 600], [0, 600]], ell = [[0, 0], [2000, 0], [2000, 500], [500, 500], [500, 2000], [0, 2000]];
const arc = [[0, 0, 0.5], [1000, 0], [1000, 400], [0, 400]], circle = [[-300, 0, 1], [300, 0, 1]];
const specs = [
  { kind: 'extrude', outline: rect, d1: 300, d2: 0 }, { outline: rect, d1: 300, d2: 100, taper: 10 }, { outline: rect, d1: 0, d2: 0 }, { outline: rect, d1: -5, d2: 20 },
  { outline: rect, d1: 100, d2: 0, taper: 90 }, { outline: rect, d1: 400, d2: 0, taper: 70 }, { outline: rect, d1: 200, d2: 200, taper: -20 }, { outline: ell, d1: 300, d2: 0, taper: 30 },
  { outline: arc, d1: 250, d2: 50, category: 'column', material: 7, cut: 1 }, { outline: circle, d1: 1000, d2: 0, category: 'weird' }, { outline: [[0, 0], [100, 0]], d1: 10 },
  { outline: [[0, 0], [1000, 600], [1000, 0], [0, 600]], d1: 10 }, { outline: [[0, 0], [5, 0], [5, 5], [0, 5]], d1: 10 }, { outline: [], d1: 10 }, { d1: 10 },
  { outline: [['0', '0'], ['1000', '0'], ['1000', '600'], ['0', '600']], d1: '300', d2: '10.00001' },
  { outline: rect, d1: 300, limit: { guid: 'abc', point: [1, 2, 3], normal: [0, 0, 5], side: -2 } }, { outline: rect, d1: 300, limit: { guid: '', point: [1, 2, 3], normal: [0, 0, 1], side: 1 } },
  { outline: rect, d1: 300, limit: { guid: 'abc', point: [1, 2, 3], normal: [0, 0, 0], side: 0 } },
  { kind: 'turn', outline: rect.map(([u, v]) => [u + 200, v]), axis: [0, 0, 0, 1000], angle: 360 }, { kind: 'turn', outline: rect, axis: [0, 0, 0, 1000], angle: 90 },
  { kind: 'turn', outline: rect, axis: [500, 0, 500, 1000] }, { kind: 'turn', outline: rect, axis: [-10, 0, -10, 1000], angle: 400 }, { kind: 'turn', outline: rect, axis: [-10, 0, -10, 0.5], angle: 90 },
  { kind: 'turn', outline: rect, axis: [-10, 0, -10], angle: 90 }, { kind: 'turn', outline: rect, axis: [-10, 0, -10, 'x'], angle: 90 }, { kind: 'turn', outline: rect, angle: 90 },
  { kind: 'turn', outline: rect, axis: [-10, 0, -10, 1000], angle: 0 }, { kind: 'turn', outline: arc, axis: [-10, 0, -10, 1000], angle: 123.456789 }, { kind: 'turn', outline: rect, axis: [-10, 0, -10, 1000], angle: 'a' },
];
const cases = { clean: [], volume: [], area: [], frame: [] };
for (const s of specs) {
  const r = tryit(() => M.cleanRecipe(s));
  cases.clean.push({ spec: s, out: r });
  if (r.ok) cases.volume.push({ rec: r.ok, out: tryit(() => M.recipeVolume(r.ok)) });
}
for (const o of [rect, ell, arc, circle, [[0, 0, -0.3], [1000, 0, 0.7], [1000, 600], [0, 600]]]) cases.area.push({ outline: o, out: tryit(() => M.exactArea(o)) });
for (const F of [{ o: [10, 20, 30], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] }, { o: [0, 0, 0], x: [0, 1, 0], y: [0, 0, 1], n: [1, 0, 0] }, { o: [5, -5, 1000], x: [0.6, 0.8, 0], y: [-0.8, 0.6, 0], n: [0, 0, 1] }]) {
  for (const [u, v, z] of [[0, 0, 0], [100, 200, 50], [-30.5, 7, -2]]) cases.frame.push({ F, u, v, z, w: M.toWorld(F, u, v, z), l: M.toLocal(F, M.toWorld(F, u, v, z)) });
}
const file = path.join(out, 'solids_recipe_oracle.json');
fs.writeFileSync(file, JSON.stringify({ cases }));
console.log('bytes', fs.statSync(file).size, Object.entries(cases).map(([k, v]) => k + ':' + v.length + '/' + v.filter((c) => c.out?.threw).length).join(' '));

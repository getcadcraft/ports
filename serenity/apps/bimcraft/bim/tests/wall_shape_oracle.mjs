// The Node oracle for groundBottom of wall-shape.js (BimCraft 0.17.0). The ground is one of a few formulas the Rust test also has.
// Writes tests/data/wall_shape_oracle.json.
//   node tests/wall_shape_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[3]);
const S = await B.imp('wall-shape.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const tryit = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message) }; } };
const grounds = {
  flat: () => 0, plane: (x, y) => 100 + 0.05 * x - 0.02 * y, steep: (x) => -300 + 0.3 * x, none: () => null, hole: (x) => (x > 2000 && x < 3000 ? null : 50 + 0.1 * x),
  stairs: (x) => 40 * Math.floor(x / 450), valley: (x) => 0.0001 * (x - 2500) * (x - 2500) - 200, noisy: (x, y) => 25 * Math.sin(x / 130) + 0.03 * y, late: (x) => (x < 800 ? null : 300),
};
const walls = [
  { a: [0, 0], b: [5000, 0], baseOffset: 0 }, { a: [0, 0], b: [0, 3000], baseOffset: 100 }, { a: [100, 200], b: [3000, 2700], baseOffset: -50 }, { a: [0, 0], b: [150, 0], baseOffset: 0 }, { a: [0, 0], b: [200, 0], baseOffset: 0 },
  { a: [0, 0], b: [200.5, 0], baseOffset: 0 }, { a: [5000, 0], b: [0, 0], baseOffset: 20 }, { a: [0, 0], b: [12345.6, 777], baseOffset: 0 }, { a: [0, 0], b: [3, 4], baseOffset: 0 },
];
const cases = [];
for (const [gk, g] of Object.entries(grounds)) for (const w of walls) for (const step of [undefined, 200, 100, 333.3, 1000]) {
  const wall = { ...w, len: Math.hypot(w.b[0] - w.a[0], w.b[1] - w.a[1]) };
  cases.push({ ground: gk, wall: w, step: step ?? null, out: tryit(() => S.groundBottom(wall, g, step)) });
}
fs.writeFileSync(path.join(out, 'wall_shape_oracle.json'), JSON.stringify({ cases }));
const some = cases.filter((c) => c.out.ok).length;
console.log('bytes', fs.statSync(path.join(out, 'wall_shape_oracle.json')).size, 'cases', cases.length, 'lines', some, 'threw', cases.filter((c) => c.out.threw).length);

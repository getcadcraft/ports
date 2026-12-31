// The Node oracle for clash.js clashes(skip, touch), triTouch, nearness (BimCraft 0.17.0). Writes <out-dir>/clash_touch_oracle.json.
//   node tests/oracle_js/clash_touch.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { imp, write } from './pure.mjs';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { pathToFileURL } from 'node:url'; import { release } from './pure.mjs';
// nearness and touching are not exported: run a copy of clash.js with an export line added (geom-vec.js linked beside it)
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'clash-touch-'));
fs.writeFileSync(path.join(tmp, 'clash.js'), fs.readFileSync(path.join(release(process.argv[3]), 'app', 'clash.js'), 'utf8') + '\nexport { nearness, touching };\n');
fs.symlinkSync(path.join(release(process.argv[3]), 'app', 'geom-vec.js'), path.join(tmp, 'geom-vec.js'));
const K = await import(pathToFileURL(path.join(tmp, 'clash.js')).href);
const cube = (key, x0, y0, z0, x1, y1, z1) => {
  const p = (x, y, z) => [x, y, z], q = (a, b, c, d) => [...a, ...b, ...c, ...a, ...c, ...d];
  const t = [q(p(x0, y0, z0), p(x0, y1, z0), p(x1, y1, z0), p(x1, y0, z0)), q(p(x0, y0, z1), p(x1, y0, z1), p(x1, y1, z1), p(x0, y1, z1)), q(p(x0, y0, z0), p(x1, y0, z0), p(x1, y0, z1), p(x0, y0, z1)), q(p(x1, y0, z0), p(x1, y1, z0), p(x1, y1, z1), p(x1, y0, z1)), q(p(x1, y1, z0), p(x0, y1, z0), p(x0, y1, z1), p(x1, y1, z1)), q(p(x0, y1, z0), p(x0, y0, z0), p(x0, y0, z1), p(x0, y1, z1))].flat();
  return { key, box: [x0, y0, z0, x1, y1, z1], tris: new Float32Array(t) };
};
const els = (list) => list.map((e) => ({ key: e.key, box: e.box, tris: [...e.tris] }));
const A = [cube(1, 0, 0, 0, 1, 1, 1), cube(2, 5, 0, 0, 6, 1, 1), cube(3, 0, 5, 0, 1, 6, 1), cube(4, 10, 10, 0, 11, 11, 1), cube(5, 20, 0, 0, 22, 2, 2), cube(6, 30, 0, 0, 31, 1, 1)];
const B = [cube(11, 1, 0, 0, 2, 1, 1), cube(12, 6.0004, 0, 0, 7, 1, 1), cube(13, 0.5, 0.5, 0.5, 1.5, 1.5, 1.5), cube(14, 1, 5, 0, 2, 6, 1), cube(15, 3, 3, 0, 4, 4, 1), cube(16, 0, 6.4, 0.3, 1, 7, 1.3), cube(17, 11.5, 10.2, 0.4, 12.5, 11.2, 1.4), cube(1, 20, 20, 20, 21, 21, 21), cube(18, 22, 0.5, 0.5, 23, 1.5, 1.5), cube(19, 21, 0, 0, 22.5, 2, 2), cube(20, 31, 0.5, 0, 32, 1.5, 1), cube(21, 31.0005, 0, 0, 32, 1, 1), cube(22, 31.1, 0, 0, 32, 1, 1)];
const out = { clashes: [], tri: [], near: [] };
for (const tolerance of [0, 0.01, 0.5]) for (const touch of [false, true]) for (const skip of [null, 'list', 'fn']) for (const stopAt of [0, 3]) {
  let n = 0; const prog = [];
  const opt = { tolerance, touch, onProgress: (i, t) => prog.push([i, t]) };
  if (skip === 'list') opt.skip = [[1, 11], [20, 6]]; if (skip === 'fn') opt.skip = (a, b) => (a + b) % 7 === 0;
  if (stopAt) opt.shouldStop = () => ++n > stopAt;
  out.clashes.push({ tolerance, touch, skip, stopAt, out: K.clashes(els(A), els(B), opt), prog });
}
out.clashes.push({ tolerance: 0.01, touch: true, skip: 'none', both: true, out: K.clashes(els([...A, ...B]), els([...B, ...A]), { touch: true }) });
// triTouch on pairs of triangles
const T = (...v) => new Float32Array(v);
const tris = [
  T(0, 0, 0, 2, 0, 0, 0, 2, 0), T(0, 0, 0, 0, 2, 0, 2, 0, 0), T(0.2, 0.2, 0, 1, 0.2, 0, 0.2, 1, 0), T(0.2, 0.2, 0.0005, 1, 0.2, 0.0005, 0.2, 1, 0.0005),
  T(0.2, 0.2, 0.01, 1, 0.2, 0.01, 0.2, 1, 0.01), T(2, 0, 0, 4, 0, 0, 2, 2, 0), T(2, 0, 0, 0, 2, 0, 2, 2, 0), T(1, 1, 0, 3, 1, 0, 1, 3, 0), T(0, 0, 0, 0, 0, 0, 1, 1, 0),
  T(0.5, 0.5, 0, 1.5, 0.5, 0, 0.5, 1.5, 0), T(0, 0, 0, 1, 0, 0, 0, 1, 1), T(-1, -1, 0, 3, -1, 0, -1, 3, 0), T(0.1, 0.1, 0, 0.1, 1.1, 0, 1.1, 0.1, 0),
];
for (let i = 0; i < tris.length; i++) for (let j = 0; j < tris.length; j++) for (const op of [false, true]) out.tri.push({ i, j, op, out: K.triTouch(tris[i], 0, tris[j], 0, op) });
const bxs = [[0, 0, 0, 1, 1, 1], [1, 0, 0, 2, 1, 1], [1.0005, 0, 0, 2, 1, 1], [0.5, 0.5, 0.5, 2, 2, 2], [5, 5, 5, 6, 6, 6], [0, 0, 0, 1, 1, 1]];
for (const a of bxs) for (const b of bxs) out.near.push({ a, b, out: K.nearness(a, b) });
out.touch = K.TOUCH;
const ea = els(A), eb = els(B);
out.touching = [];
for (const x of ea) for (const y of eb) for (const op of [false, true]) out.touching.push({ a: x.key, b: y.key, op, out: K.touching(x, y, op, null) });
fs.rmSync(tmp, { recursive: true, force: true });
write(process.argv[2] || '.', 'clash_touch_oracle.json', out);

// Oracle for RadialDropper / radialDrop of cam-multiaxis.js (PartCraft 0.17.0), run unchanged under node.
//   node tests/cam_rotary_drop_a2_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_rotary_drop_a2_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, imp, rnd, finish } = await start(import.meta, process.argv);
const M = await imp('cam-multiaxis.js');
const bx = (x0, y0, z0, x1, y1, z1) => ({ positions: [x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1], indices: [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7] });
const cat = (...ms) => { const P = [], I = []; for (const m of ms) { const o = P.length / 3; P.push(...m.positions); I.push(...m.indices.map((i) => i + o)); } return { positions: P, indices: I }; };
const rt = (n) => { const P = [], I = []; for (let i = 0; i < n * 3; i++) { P.push(rnd() * 20, rnd() * 10 - 5, rnd() * 10 - 5); I.push(i); } return { positions: P, indices: I }; };
const meshes = { box: bx(0, -3, -3, 10, 3, 3), offset: bx(2, 0, 1, 8, 4, 5), two: cat(bx(0, -4, -1, 4, 4, 1), bx(6, -1, -4, 10, 1, 4)), r1: rt(10), r2: rt(40), thin: { positions: [0, 0, 0, 5, 0, 0, 0, 3, 0], indices: [0, 1, 2] }, wall: { positions: [0, 0, 0, 5, 0, 0, 5, 0, 3, 0, 0, 3], indices: [0, 1, 2, 0, 2, 3] }, empty: { positions: [], indices: [] } };
for (const [name, m] of Object.entries(meshes)) for (const [ay, az, Rb] of [[0, 0, 1], [0.5, -0.3, 2.5], [0, 0, 0.1]]) {
  const xs = [-5, -0.5, 0, 1.3, 2.9, 5, 7.7, 10, 10.6, 25];
  const ths = [0, 0.4, Math.PI / 2, 2.5, -1.2, Math.PI];
  run('radialDrop', { name, mesh: m, ay, az, Rb }, () => {
    const out = [];
    const D = new M.RadialDropper({ positions: Float64Array.from(m.positions), indices: Uint32Array.from(m.indices) }, ay, az, Rb);
    for (const th of ths) for (const x of xs) out.push([x, th, D.drop(x, th), M.radialDrop({ positions: Float64Array.from(m.positions), indices: Uint32Array.from(m.indices) }, ay, az, Rb, x, th)]);
    return out;
  });
}
finish();

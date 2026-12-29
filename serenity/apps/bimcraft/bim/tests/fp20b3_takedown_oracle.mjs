// Node oracle for load-takedown.js (BimCraft 0.17.0): node tests/fp20b3_takedown_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { load, clean } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const M = await load(APP, 'load-takedown.js');
const cases = [];
const sq = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const shape = (r) => ({
  supports: Object.fromEntries(r.supports), footings: r.footings, findings: r.findings,
  floors: r.floors.map((f) => ({ id: f.id, level: f.level, area: f.area, shared: f.shared, cell: f.cell, cellY: f.cellY, x0: f.x0, y0: f.y0, nx: f.nx, ny: f.ny, supportIds: f.supportIds,
    ownerLen: f.owner.length, ownerSum: Array.from(f.owner).reduce((s, v, i) => s + v * ((i % 7) + 1), 0), ownerMissing: Array.from(f.owner).filter((v) => v < 0).length })),
});
const add = (name, input) => { let out; try { out = clean(shape(M.takedown(JSON.parse(JSON.stringify(input))))); } catch (e) { out = { $throws: true }; } cases.push({ fn: 'takedown', name, args: [input], out }); };
// a two-storey frame: footings, columns, a wall, a beam, two floors
const frame = () => ({
  floors: [{ id: 'F1', level: 'L1', outline: sq(0, 0, 6000, 4000), holes: [], top: 3000, thickness: 200, dead: 1.5 }, { id: 'F2', level: 'L2', outline: sq(0, 0, 6000, 4000), holes: [sq(2500, 1500, 800, 800)], top: 6000, thickness: 200, dead: 1 }],
  supports: [
    { id: 'c1', kind: 'column', level: 'L0', a: [0, 0], z0: 0, z1: 2800, size: 300, self: 5 }, { id: 'c2', kind: 'column', level: 'L0', a: [6000, 0], z0: 0, z1: 2800, size: 300, self: 5 },
    { id: 'c3', kind: 'column', level: 'L0', a: [6000, 4000], z0: 0, z1: 2800, size: 300, self: 5 }, { id: 'w1', kind: 'wall', level: 'L0', a: [0, 4000], b: [3000, 4000], z0: 0, z1: 2800, size: 200, self: 30 },
    { id: 'c4', kind: 'column', level: 'L1', a: [0, 0], z0: 3000, z1: 5800, size: 300, self: 4 }, { id: 'c5', kind: 'column', level: 'L1', a: [6000, 0], z0: 3000, z1: 5800, size: 300, self: 4 },
    { id: 'b1', kind: 'beam', level: 'L1', a: [0, 2000], b: [6000, 2000], z0: 5600, z1: 5800, size: 250, self: 12 }, { id: 'c6', kind: 'column', level: 'L1', a: [3000, 4000], z0: 3000, z1: 5800, size: 300, self: 4 },
    { id: 'c7', kind: 'column', level: 'L1', a: [0, 2000], z0: 3000, z1: 5800, size: 300, self: 4 }, { id: 'c8', kind: 'column', level: 'L1', a: [6000, 2000], z0: 3000, z1: 5800, size: 300, self: 4 }, { id: 'c9', kind: 'column', level: 'L1', a: [3000, 2000], z0: 3000, z1: 5800, size: 300, self: 4 },
  ],
  rooms: [{ level: 'L1', outline: sq(0, 0, 3000, 4000), holes: [], use: 'office' }, { level: 'L1', outline: sq(3000, 0, 3000, 4000), use: 'store' }, { level: 'L2', outline: sq(0, 0, 6000, 4000), use: 'none' }],
  uses: { office: 2.5, store: 5 }, live: 1.5, dead: 0.5,
  footings: [{ id: 'ft1', level: 'L0', at: [0, 0], width: 1000, length: 1000, angle: 0, top: -100, kind: 'pad' }, { id: 'ft2', level: 'L0', at: [6000, 0], width: 1200, length: 800, angle: 30, top: 0, kind: 'pad' }, { id: 'ft3', at: [6000, 4000], width: 1000, length: 1000, top: -50, kind: 'pilecap' }, { id: 'ft4', at: [1500, 4000], width: 3400, length: 600, top: 0, kind: 'strip' }],
});
add('frame', frame());
{ const i = frame(); i.cell = 250; add('coarse cell', i); }
{ const i = frame(); i.cell = 37; i.footings = []; add('no footings', i); }
{ const i = frame(); i.supports = []; add('no supports', i); }
{ const i = frame(); i.floors = []; add('no floors', i); }
{ const i = frame(); i.floors[0].outline = [[0, 0], [1, 1]]; add('degenerate floor', i); }
{ const i = frame(); i.supports.push({ id: 'l1', kind: 'column', level: 'L9', a: [-9000, -9000], z0: 5000, z1: 5900, size: 100 }); add('stray column', i); }
{ const i = frame(); i.supports.push({ id: 'bb', kind: 'beam', level: 'L2', a: [0, 100], b: [2000, 100], z0: 8000, z1: 8200, size: 200, self: 3 }, { id: 'bc', kind: 'beam', level: 'L2', a: [2000, 100], b: [4000, 100], z0: 8000, z1: 8200, size: 200 }); add('beams on beams', i); }
{ const i = frame(); i.supports = i.supports.filter((s) => s.id !== 'c4'); add('beam end open', i); }
{ const i = frame(); i.supports.push({ id: 'bl1', kind: 'beam', a: [0, 0], b: [3000, 0], z0: 2800, z1: 3000, size: 200 }, { id: 'bl2', kind: 'beam', a: [3000, 0], b: [0, 0], z0: 2800, z1: 3000, size: 200 }); add('beams resting on each other', i); }
{ const i = frame(); i.supports[0].id = 'c2'; add('duplicate ids', i); }
{ const i = frame(); i.floors[0].outline = [[0, 0], [6000, 0], [6000, 2000], [3000, 2000], [3000, 4000], [0, 4000]]; i.floors[0].holes = [sq(500, 500, 400, 400)]; add('L floor', i); }
{ const i = frame(); i.floors[1].outline = [[0, 0], [6000, 500], [5500, 4000], [200, 3500]]; i.cell = 120; add('slanted floor', i); }
{ const i = frame(); i.floors = [{ id: 'big', level: 'L1', outline: sq(0, 0, 80000, 60000), top: 3000, thickness: 200 }]; i.rooms = []; add('big floor', i); }
{ const i = frame(); i.supports.push({ id: 'cz', kind: 'column', level: 'L1', a: [3000, 2000], z0: 2000, z1: 3050, size: 0, self: 'x' }, { id: 'cn', kind: 'column', level: 'L1', a: [2000, 2000], z0: 3000, z1: 2900, size: 100, self: -4 }); add('odd supports', i); }
{ const i = frame(); i.uses = {}; i.rooms.forEach((r) => { r.use = undefined; }); delete i.live; delete i.dead; add('no uses', i); }
{ const i = frame(); i.supports.push({ id: 'w2', kind: 'wall', a: [0, 0], b: [0, 4000], z0: 3000, z1: 5800, size: 200, self: 20 }, { id: 'w3', kind: 'wall', a: [6000, 0], b: [6000, 4000], z0: 0, z1: 2900, size: 200, self: 20 }); add('walls', i); }
add('empty', {});
fs.writeFileSync(process.argv[2], JSON.stringify({ cases }));

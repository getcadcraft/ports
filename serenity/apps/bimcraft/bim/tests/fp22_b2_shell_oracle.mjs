// Node oracle for outside-shell.js and the rest of workplane/plane.js (BimCraft 0.17.0). Writes data/fp22_b2_shell_oracle.json:
//   node tests/fp22_b2_shell_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
import { imp, run, save } from './fp22_b2_lib.mjs';
const S = await imp('outside-shell.js'), W = await imp('workplane/plane.js');
let st = 987;
const rnd = () => { st = (Math.imul(st, 1103515245) + 12345) >>> 0; return st / 4294967296; };
const R = (a, b) => a + (b - a) * rnd();
const RI = (a, b) => Math.round(R(a, b));
// ---- plane.js
const F = (o, x, y, n) => ({ o, x, y, n });
const frames = [F([0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1]), F([0, 0, 100], [1, 0, 0], [0, 1, 0], [0, 0, 1]), F([5, 5, 0], [0, 1, 0], [0, 0, 1], [1, 0, 0]), W.frame([10, 20, 30], [1, 1, 0]), W.frame([0, 0, 0], [0, 0, -1]), W.frame([1, 2, 3], [1, 2, 3]), W.levelPlane(2500)];
for (const [a, b, z] of [[[0, 0], [10, 0], 0], [[0, 0], [0, 10], 500], [[1, 1], [4, 5], 100], [[0, 0], [0, 0], 0], [[0, 0], [1e-13, 0], 0], [[5, 5], [-5, -5], undefined], [[0, 0], [3, 3], 1.5]]) run('linePlane', [a, b, z], W.linePlane);
for (const f of frames) for (const [p, q] of [[[0, 0], [10, 0]], [[0, 0], [0, 10]], [[1, 2], [4, 6]], [[3, 3], [3, 3]], [[-5, 2], [7, -9]]]) run('acrossPlane', [f, p, q], W.acrossPlane);
for (const f of [...frames, F([0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, -1]), F([0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0.9999995, 0.0001]), F([0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0.5, 0.5])]) run('isLevel', [f], W.isLevel);
const polys = [[[0, 0], [10, 0], [10, 10], [0, 10]], [[0, 0], [0, 10], [10, 10], [10, 0]], [[0, 0], [4, 0], [4, 4], [0, 4]], [[0, 0], [10, 0], [5, 8]], [[0, 0], [20, 0], [20, 3], [0, 3]], [[0, 0], [1, 0], [1, 1], [0, 1]], [[0, 0], [10, 0], [10, 10], [5, 3], [0, 10]], [[0, 0], [1, 0]], []];
for (const p of polys) { run('polyArea', [p], W.polyArea); for (const d of [0, 0.5, 1, 2, 4.9, 5, 10, -1]) run('insetConvex', [p, d], W.insetConvex); }
for (const a of polys.slice(0, 5)) for (const b of polys.slice(0, 5)) run('clipConvex', [a, b], W.clipConvex);
run('clipConvex', [[[-5, -5], [15, -5], [15, 15], [-5, 15]], polys[0]], W.clipConvex); run('clipConvex', [[[20, 20], [30, 20], [30, 30]], polys[0]], W.clipConvex);
// face outlines: a plane, a soup of cells (two triangles each), a few left out (holes), a few off the plane
const quad = (f, x0, y0, x1, y1, dz = 0, jitter = 0) => { const P = (u, v) => W.fromPlane(f, u + R(-jitter, jitter), v + R(-jitter, jitter), dz); const a = P(x0, y0), b = P(x1, y0), c = P(x1, y1), d = P(x0, y1); return [...a, ...b, ...c, ...a, ...c, ...d]; };
const soup = (f, nx, ny, size, skip, off, jit) => { const t = []; for (let i = 0; i < nx; i++) for (let j = 0; j < ny; j++) { const k = i * ny + j; if (skip.includes(k)) continue; t.push(...quad(f, i * size, j * size, (i + 1) * size, (j + 1) * size, off.includes(k) ? 50 : 0, jit)); } return t; };
const soups = [[3, 3, 1000, [], [], 0], [3, 3, 1000, [4], [], 0], [4, 3, 500, [5, 6], [], 0], [2, 2, 1000, [], [3], 0], [1, 1, 1000, [], [], 0], [5, 1, 300, [2], [], 0], [3, 3, 1000, [], [], 0.3], [2, 3, 700, [0, 1, 2, 3, 4, 5], [], 0], [4, 4, 250, [5, 6, 9, 10], [], 0]];
for (const f of [frames[1], frames[2], frames[3], W.frame([0, 0, 0], [0, 1, 0]), frames[6]]) for (const [nx, ny, size, skip, off, jit] of soups) { const tris = soup(f, nx, ny, size, skip, off, jit); run('faceOutline', [f, tris], W.faceOutline); run('faceOutline', [f, tris, 5], W.faceOutline); }
run('faceOutline', [frames[0], []], W.faceOutline); run('faceOutline', [frames[0], [0, 0, 0, 1, 0, 0, 0, 1, 0]], W.faceOutline); run('faceOutline', [frames[0], [0, 0, 0, 1, 0, 0, 0, 1, 0, 5]], W.faceOutline); run('faceOutline', [frames[0], [0, 0, 5, 100, 0, 5, 0, 100, 5]], W.faceOutline);
run('faceOutline', [frames[0], [0, 0, 0, 100, 0, 0, 0, 100, 0, 0, 0, 0, 0, 100, 0, 100, 0, 0]], W.faceOutline);   // two triangles with opposite edges: they cancel
// ---- outside-shell.js
for (const t of [[], ['Balcony slab'], ['x', 'Canopy over door'], ['', undefined, null, 'EAVE'], ['Cantilever'], ['Overhanging'], ['none', 'nothing'], ['overhang '], ['over hang'], ['É']]) run('meantByName', t, S.meantByName);
const sq = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
for (const [p, ring] of [[[5, 5], sq(0, 0, 10, 10)], [[15, 5], sq(0, 0, 10, 10)], [[5, 5], [[0, 0], [10, 0], [5, 8]]], [[0, 0], sq(0, 0, 10, 10)], [[10, 10], sq(0, 0, 10, 10)], [[5, 5], []], [[5, 5], [[0, 0], [1, 1]]]]) run('inRing', [p, ring], S.inRing);
const regionOf = (list) => ({ inside: (p) => list.some((s) => s.loops.some((r) => S.inRing(p, r)) && !s.holes.some((h) => S.inRing(p, h))), rings: list.flatMap((s) => [...s.loops, ...s.holes]), list });
const store = (loops, holes = []) => ({ loops, holes });
const regions = [[store([sq(0, 0, 10000, 8000)])], [store([sq(0, 0, 10000, 8000)], [sq(3000, 3000, 6000, 5000)])], [store([[[0, 0], [10000, 0], [10000, 3000], [4000, 3000], [4000, 8000], [0, 8000]]])], [store([sq(0, 0, 6000, 6000)]), store([sq(5000, 0, 12000, 6000)])], [store([sq(0, 0, 10000, 8000), sq(12000, 0, 14000, 3000)])], [store([[[0, 0], [10000, 0], [5000, 8000]]])]];
const fps = (o) => [{ outer: sq(...o) }];
const foots = [fps([1000, 1000, 5000, 5000]), fps([-500, 1000, 5000, 5000]), fps([9000, -2000, 12000, 2000]), fps([-1000, -1000, 11000, 9000]), fps([2000, 3500, 5000, 4500]), fps([20000, 20000, 21000, 21000]), [{ outer: sq(0, 0, 4000, 4000), holes: [sq(1000, 1000, 2000, 2000)] }], [{ outer: sq(8000, 6000, 12000, 10000) }, { outer: sq(1000, 1000, 2000, 2000) }], [{ outer: [[0, 0], [12000, 0], [12000, 500], [0, 500]] }], [{ outer: [[-1000, 4000], [11000, 4100], [11000, 4500], [-1000, 4400]] }], [{ outer: [[5000, 0], [15000, 4000], [5000, 8000]] }], [{ outer: sq(5000, 1000, 5001, 1001) }]];
for (const list of regions) { const rg = regionOf(list); for (const fp of foots) run('outsidePart', [fp, list], (f, l) => S.outsidePart(f, regionOf(l))); }
const lines = [[[0, 4000], [12000, 4000]], [[1000, 1000], [2000, 2000]], [[-5000, -5000], [15000, 15000]], [[5000, 4000], [5000, 4000]], [[0, 0], [10000, 0]], [[3000, 4000], [8000, 4000], [8000, 12000]], [[20000, 0], [30000, 0]], [[11000, 1000], [11000, 2000]]];
for (const list of regions) for (const l of lines) run('outsideLength', [l, list], (ln, li) => S.outsideLength(ln, regionOf(li)));
const tri = (a, b, c) => [...a, ...b, ...c];
const roofs = [[], [tri([0, 0, 3000], [10000, 0, 3000], [10000, 8000, 3000]), tri([0, 0, 3000], [10000, 8000, 3000], [0, 8000, 3000])], [tri([0, 0, 3000], [10000, 0, 3000], [5000, 8000, 5000])], [tri([0, 0, 0], [0, 0, 5000], [10000, 0, 0])], [tri([0, 0, 3000], [10, 0, 3000], [0, 10, 3000]), tri([0, 0, 4000], [10000, 0, 4000], [0, 10000, 4000])], [tri([0, 0, 3000], [10000, 0, 3000], [10000, 8000, 3000]), tri([0, 0, 3500], [10000, 0, 3500], [10000, 8000, 3500])]];
for (const t of roofs) for (const p of [[1000, 1000], [5000, 4000], [9000, 1000], [9999.9999, 1], [0, 0], [-1, -1], [5000, 7999], [100, 100]]) run('roofZ', [t, p], S.roofZ);
// whole shells
const ring2 = (x0, y0, x1, y1) => sq(x0, y0, x1, y1);
const wallsOf = (x0, y0, x1, y1, t = 300, tag = 'w') => [{ guid: tag + 'a', name: tag + ' south', a: [x0, y0], b: [x1, y0], t }, { guid: tag + 'b', name: tag + ' east', a: [x1, y0], b: [x1, y1], t }, { guid: tag + 'c', name: tag + ' north', a: [x1, y1], b: [x0, y1], t }, { guid: tag + 'd', name: tag + ' west', a: [x0, y1], b: [x0, y0], t }];
const storeys = [{ id: 'g', name: 'Ground', elev: 0, loops: [ring2(0, 0, 10000, 8000)], holes: [], walls: wallsOf(0, 0, 10000, 8000, 300, 'g'), hasWalls: true }, { id: 'u', name: 'Upper', elev: 3000, loops: [ring2(0, 0, 8000, 8000)], holes: [ring2(3000, 3000, 5000, 5000)], walls: wallsOf(0, 0, 8000, 8000, 300, 'u'), hasWalls: true },
  { id: 'x', name: 'Deck', elev: 6000, loops: [], holes: [], walls: [], hasWalls: false }, { id: 'y', name: 'Attic', elev: 6200, loops: [], holes: [], walls: [], hasWalls: true }, { id: 'b', name: 'Basement', elev: -3000, loops: [ring2(-500, -500, 10500, 8500)], holes: [], walls: [], hasWalls: true }];
const item = (kind, storey, polys, o = {}) => ({ guid: kind + (++item.n), kind, name: kind + ' ' + item.n, storey, polys, ...o }); item.n = 0;
const itemsets = [];
for (let k = 0; k < 40; k++) {
  const items = [];
  for (let j = 0; j < 6; j++) {
    const kind = ['beam', 'member', 'ceiling', 'floor'][RI(0, 3)], storey = ['g', 'u', 'x', 'y', 'b', 'zz'][RI(0, 5)];
    const x0 = RI(-1500, 6000), y0 = RI(-1500, 5000), w = RI(200, 8000), h = RI(200, 6000);
    const o = {};
    if (kind === 'beam') o.lines = [[[x0, y0 + h / 2], [x0 + w, y0 + h / 2]]];
    if (rnd() < 0.3) o.tops = [[x0 + 100, y0 + 100, RI(2500, 8000)], [x0 + w / 2, y0 + h / 2, RI(2500, 8000)]];
    if (rnd() < 0.1) o.meant = true;
    if (rnd() < 0.1) o.name = 'Balcony beam';
    if (rnd() < 0.1) o.typeName = 'Canopy member';
    if (kind === 'floor' && rnd() < 0.2) o.floorUse = rnd() < 0.5 ? 'balcony' : 'office';
    const polys = rnd() < 0.1 ? [] : rnd() < 0.2 ? [{ outer: ring2(x0, y0, x0 + w, y0 + h), holes: [ring2(x0 + 50, y0 + 50, x0 + 100, y0 + 100)] }, { outer: ring2(x0 + w, y0, x0 + w + 800, y0 + 600) }] : [{ outer: ring2(x0, y0, x0 + w, y0 + h) }];
    items.push(item(kind, storey, polys, o));
  }
  itemsets.push(items);
}
const roofSets = [[], roofs[1], roofs[2], roofs[5], [tri([-500, -500, 5000], [11000, -500, 5000], [11000, 9000, 5000]), tri([-500, -500, 5000], [11000, 9000, 5000], [-500, 9000, 5000])]];
const tolList = [20, 20, 20, 100, 0, undefined];
itemsets.forEach((items, k) => run('outsideShell', [{ storeys: k % 7 === 6 ? storeys.slice(0, 2) : storeys, items, roof: roofSets[k % roofSets.length] }, tolList[k % tolList.length]], S.outsideShell));
run('outsideShell', [{}], S.outsideShell); run('outsideShell', [{ storeys: [], items: [] }], S.outsideShell); run('outsideShell', [{ storeys, items: [] }, 20], S.outsideShell);
run('outsideShell', [{ storeys, items: [item('beam', 'g', [{ outer: ring2(9000, 3000, 12000, 3400) }], { lines: [[[9000, 3200], [12000, 3200]]] })] }, 20], S.outsideShell);
run('outsideShell', [{ storeys, items: [item('floor', 'x', [{ outer: ring2(0, 0, 3000, 3000) }]), item('floor', 'y', [{ outer: ring2(0, 0, 3000, 3000) }]), item('beam', 'x', [{ outer: ring2(0, 0, 3000, 300) }])] }, 20], S.outsideShell);
run('outsideShell', [{ storeys, items: [item('floor', 'u', [{ outer: ring2(-200, -200, 8300, 8200) }])], roof: [] }, 20], S.outsideShell);
save('fp22_b2_shell_oracle.json');

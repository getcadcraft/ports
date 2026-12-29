// Oracle for boundarycut_faces.rs (boundarycut-faces.js; CadCraft 0.17.0):
//   node boundarycut_faces_oracle.mjs <0.17.0 app dir> > data/boundarycut_faces_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const F = await import(path.join(APP, 'boundarycut-faces.js'));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const sq = (x0, y0, x1, y1, z = 0) => [[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]];
const faces = {
  square: { loops: [sq(0, 0, 4, 4)], color: 'red' },
  squareCw: { loops: [sq(0, 0, 4, 4).reverse()] },
  holed: { loops: [sq(0, 0, 10, 10), sq(3, 3, 6, 6).reverse()], color: 7 },
  holedTwo: { loops: [sq(0, 0, 10, 10), sq(1, 1, 3, 3), sq(6, 6, 8, 8)] },
  tri: { loops: [[[0, 0, 0], [5, 0, 0], [0, 5, 0]]] },
  far: { loops: [sq(50, 50, 52, 52)] },
  inside: { loops: [sq(4, 4, 5, 5)] },
  tilted: { loops: [[[0, 0, 0], [6, 0, 3], [6, 6, 3], [0, 6, 0]]] },
  wall: { loops: [[[2, -3, 0], [2, 3, 0], [2, 3, 2], [2, -3, 2]]] },
  warped: { loops: [[[0, 0, 0], [4, 0, 0], [4, 4, 1], [0, 4, 0]]] },
  tiny: { loops: [sq(0.001, 0.001, 0.003, 0.003)] },
  empty: { loops: [[]] },
  two: { loops: [[[0, 0, 0], [1, 1, 1]]] },
  lshape: { loops: [[[0, 0, 0], [8, 0, 0], [8, 3, 0], [3, 3, 0], [3, 8, 0], [0, 8, 0]]] },
};
const rings = {
  box: sq(2, 2, 7, 7).map((p) => [p[0], p[1], 0]),
  tri: [[1, 1, 0], [9, 1, 0], [5, 9, 0]],
  tiny: [[0.002, 0.002, 0], [0.01, 0.002, 0], [0.01, 0.01, 0]],
  line: [[0, 0, 0], [5, 0, 0]],
  edge: [[0, 0, 0], [5, 0, 0], [5, 0, 5], [0, 0, 5]],
  bow: [[0, 0, 0], [6, 6, 0], [6, 0, 0], [0, 6, 0]],
};
const dirs = { up: [0, 0, 1], down: [0, 0, -1], tilt: [0.28, 0, 0.96], side: [1, 0, 0], diag: [0.6, 0.0, 0.8] };
const cases = [];
for (const [fn, f] of Object.entries(faces)) out: {
  const t = (() => { try { return fix(F.faceTriangles(f)); } catch (e) { return { throws: true }; } })();
  cases.push({ kind: 'tri', face: fn, r: t });
}
for (const [rn, ring] of Object.entries(rings)) for (const [dn, d] of Object.entries(dirs)) for (const keep of ['in', 'out']) {
  const names = Object.keys(faces);
  let r; try { const o = F.cutFaces(names.map((n) => faces[n]), ring, d, keep); r = { faces: fix(o.faces), clipped: o.clipped, removed: o.removed }; } catch (e) { r = { throws: String(e.message).slice(0, 40) }; }
  cases.push({ kind: 'cut', ring: rn, d: dn, keep, r });
  for (const n of ['square', 'holed', 'tilted', 'wall', 'warped', 'lshape']) {
    let q; try { const o = F.cutFaces([faces[n]], ring, d, keep); q = { faces: fix(o.faces), clipped: o.clipped, removed: o.removed }; } catch (e) { q = { throws: true }; }
    cases.push({ kind: 'cut1', face: n, ring: rn, d: dn, keep, r: q });
  }
}
const grid = (m, n, z = (i, j) => 0) => { const v = []; for (let i = 0; i < m; i++) for (let j = 0; j < n; j++) v.push(i, j, z(i, j)); return v; };
const items = {
  mesh: { type: 'POLYLINE_MESH', mesh: { m: 3, n: 4, flags: 0, vertices: grid(3, 4) } },
  meshClosed: { type: 'POLYLINE_MESH', mesh: { m: 3, n: 3, flags: 33, vertices: grid(3, 3, (i, j) => (i * j) % 2) } },
  meshWarp: { type: 'POLYLINE_MESH', mesh: { m: 2, n: 2, flags: 0, vertices: grid(2, 2, (i, j) => i * j) } },
  meshBad: { type: 'POLYLINE_MESH', mesh: { m: 3, n: 4, flags: 0, vertices: grid(3, 3) } },
  meshOne: { type: 'POLYLINE_MESH', mesh: { m: 1, n: 4, vertices: grid(1, 4) } },
  meshFrac: { type: 'POLYLINE_MESH', mesh: { m: 3.9, n: 2.2, flags: 1, vertices: grid(3, 2) } },
  pface: { type: 'POLYLINE_PFACE', mesh: { vertices: grid(2, 3), faces: [{ indices: [1, 2, 5, 4] }, [2, 3, 6, 5], [1, -2, 3, 0, 5], [1, 2, 99], [1, 1, 1, 1], [1, 1, 2, 3], { indices: [4, 5, 6] }, [1, 2, 3, 4, 5], [], [1, 2, 1], { indices: [] }, [1, 2, 3, 6]] } },
  pfaceNone: { type: 'POLYLINE_PFACE', mesh: { vertices: grid(2, 2) } },
};
for (const [n, it] of Object.entries(items)) for (const k of [1, 0.001]) cases.push({ kind: 'mesh', item: n, k, r: fix(F.meshItemFaces(it, k)) });
const bodies = [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 1, 1], triangles: [0, 1, 2, 1, 3, 2, 0, 1] }, { positions: [5, 5, 5], triangles: [0, 0, 0, 0, 0, 7] }, { positions: [], triangles: [] }];
for (const k of [1, 0.01]) cases.push({ kind: 'acis', k, r: fix(F.acisTriangles(bodies, k)) });
console.log(JSON.stringify({ faces, rings, dirs, items, bodies, cases }));

// Oracle for boundarycut_3d.rs `plan_kept` / `run_kept` (planKept, runKept of boundarycut-cmd.js, CadCraft 0.17.0):
//   node boundarycut_kept_oracle.mjs <0.17.0 app dir> <manifold-3d dir> > data/boundarycut_kept_oracle.json
// Both are private to the command file: a copy of its text with the relative imports made absolute, an export line added and the
// ACIS reader's loading replaced by a stand-in reader (it reads a solid's `acis.data` as JSON: { bodies: [{ positions, triangles,
// closed }], notDrawn }) is loaded from a temporary file (the original is not touched). The stand-in is an input; every expected
// value is what the JavaScript made of it.
import path from 'node:path';
import fs from 'node:fs';
import os from 'node:os';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const MAN = process.argv[3] || './manifold-3d';
const url = (p) => pathToFileURL(path.join(APP, p)).href;
let src = fs.readFileSync(path.join(APP, 'boundarycut-cmd.js'), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (_, p) => `from '${url(p)}'`).replace(/import\('\.\/([^']+)'\)/g, (_, p) => `import('${url(p)}')`);
src = src.replace('await loadReader()', 'globalThis.__cc');
src += '\nexport { planKept, runKept };\n';
const tmp = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'bckept-')), 'bc.mjs');
fs.writeFileSync(tmp, src);
globalThis.__cc = {
  readAcis(acis) { try { const j = JSON.parse(acis.data); return { bodies: j.bodies, notDrawn: j.notDrawn || [] }; } catch { return null; } },
  notDrawnText(nd) { return 'ND:' + nd.map((x) => x[0] + 'x' + x[1]).join(','); },
};
const X = await import(pathToFileURL(tmp).href);
const M3 = await import(path.join(APP, 'm3d/model.js'));
const BC = await import(path.join(APP, 'boundarycut.js'));
const B3 = await import(path.join(APP, 'boolean3d.js'));
const M = await B3.manifold(() => import(pathToFileURL(path.resolve(MAN, 'manifold.js')).href));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const K = 0.001;
const grid = (m, n, s, ox, oy, z = 0) => { const v = []; for (let i = 0; i < m; i++) for (let j = 0; j < n; j++) v.push(ox + i * s, oy + j * s, z + ((i * j) % 2) * 10); return v; };
const mesh = (m, n, s, ox, oy, extra = {}) => ({ type: 'POLYLINE_MESH', mesh: { m, n, flags: 0, vertices: grid(m, n, s, ox, oy) }, ...extra });
const boxBody = (x0, y0, z0, x1, y1, z1) => {
  const positions = [x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1];
  const triangles = [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7];
  return { positions, triangles, closed: true };
};
const acis = (o) => ({ format: 'sat', data: JSON.stringify(o) });
const solids = [
  mesh(4, 4, 500, 0, 0),
  mesh(3, 3, 500, 10000, 10000),
  mesh(3, 3, 200, 800, 800),
  { type: '3DSOLID', layer: '0', color: 1, acis: acis({ bodies: [boxBody(1000, 1000, 0, 3000, 3000, 2000)] }) },
  { type: 'SURFACE', layer: '0', color: '#AABBCC', acis: acis({ bodies: [{ positions: [0, 0, 500, 3000, 0, 500, 3000, 3000, 500, 0, 3000, 500], triangles: [0, 1, 2, 0, 2, 3], closed: false }] }) },
  { type: 'REGION', layer: '0', acis: acis({ bodies: [boxBody(1000, 0, 0, 2000, 1000, 5)] }) },
  { type: '3DSOLID', layer: '0', acis: acis({ bodies: [boxBody(0, 0, 0, 10, 10, 10)], notDrawn: [['SPLINE', 2]] }) },
  { type: '3DSOLID', layer: '0', acis: acis({ bodies: [] }) },
  { type: '3DSOLID', layer: '0' },
  mesh(4, 4, 500, 0, 0, { layer: 'LOCK' }),
  mesh(4, 4, 500, 0, 0, { layer: 'OFF' }),
  mesh(4, 4, 500, 0, 0, { layer: 'Roofs', color: 3 }),
  { type: '3DSOLID', layer: 'Walls', color: '#00FF00', acis: acis({ bodies: [boxBody(-500, -500, 0, 1500, 1500, 1500)] }) },
  { type: '3DSOLID', layer: '0', acis: acis({ bodies: [boxBody(9000, 9000, 0, 9500, 9500, 500)] }) },
];
const layers = { LOCK: { on: true, frozen: false, locked: true }, OFF: { on: true, frozen: true, locked: false } };
const rect = (a, b) => BC.boundaryFromRect({ x: a[0], y: a[1] }, { x: b[0], y: b[1] });
const bounds = { r1: [[500, 500], [2500, 2500]], r2: [[-2000, -2000], [20000, 20000]] };
const out = { solids, layers, K, bounds, cases: [] };
const summary = (m) => [...m.root.insts.entries()].map(([iid, i]) => { const def = m.def(i.def); const info = M3.solidInfo(def); return { iid, name: i.name ?? null, tag: i.tag ?? null, verts: def.verts.size, faces: def.faces.size, soft: [...def.edges.values()].filter((e) => e.soft).length, closed: info.closed, volume: info.volume, colors: [...new Set([...def.faces.values()].map((f) => f.color ?? null))] }; });
const run = (name, bk, d, keep, everything, yes) => {
  const m3 = new M3.Model();
  m3.k = K;
  const doc = { solids: solids.map((s) => s), layers: new Map(Object.entries(layers)), model3d: m3, setSolids(l) { this.solids = l; } };
  const c = { doc };
  const B = rect(...bounds[bk]);
  const lib = { B3, M3, M };
  const kept = fix(null) ?? null;
  return (async () => {
    const plan = await X.planKept(c, B, d, keep, everything);
    const count = { volume: 0, goneKept: 0, meshFaces: 0, chosen: 0, surfaceFaces: 0, replaced: 0, failed: [] };
    X.runKept(c, lib, plan, d, keep, count, yes);
    out.cases.push({ name, bk, d, keep, everything, yes,
      plan: fix({ jobs: plan.jobs.map((j) => ({ i: solids.indexOf(j.s), act: j.act, n: j.tris.length, faces: j.faces ? j.faces.length : null })), locked: plan.locked, unreadable: plan.unreadable, ring: plan.ring ? plan.ring.length : null }),
      count: fix(count), left: doc.solids.map((s) => solids.indexOf(s)), model: fix(summary(m3)), tags: m3.tags.map((t) => t.name) });
  })();
};
const up = [0, 0, 1];
for (const keep of ['in', 'out']) for (const everything of [false, true]) for (const yes of [false, true]) await run(`r1-${keep}-${everything}-${yes}`, 'r1', up, keep, everything, yes);
await run('big-in', 'r2', up, 'in', true, true);
await run('big-out', 'r2', up, 'out', true, true);
await run('edge-on', 'r1', [1, 0, 0], 'in', true, true);
await run('side', 'r1', [0.28, 0, 0.96], 'out', true, true);
console.log(JSON.stringify(out));

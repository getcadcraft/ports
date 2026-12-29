// Oracle for boundarycut_3d.rs `cut_solid` (cutSolid of boundarycut-cmd.js, CadCraft 0.17.0):
//   node boundarycut_cut_oracle.mjs <0.17.0 app dir> <manifold-3d dir> > data/boundarycut_cut_oracle.json
// cutSolid is private to the command file: a copy of its text with the relative imports made absolute and an export line added is
// loaded from a temporary file (the original is not touched).
import path from 'node:path';
import fs from 'node:fs';
import os from 'node:os';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const MAN = process.argv[3] || './manifold-3d';
const url = (p) => pathToFileURL(path.join(APP, p)).href;
let src = fs.readFileSync(path.join(APP, 'boundarycut-cmd.js'), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (_, p) => `from '${url(p)}'`).replace(/import\('\.\/([^']+)'\)/g, (_, p) => `import('${url(p)}')`);
src += '\nexport { cutSolid };\n';
const tmp = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'bccut-')), 'bc.mjs');
fs.writeFileSync(tmp, src);
const X = await import(pathToFileURL(tmp).href);
const M3 = await import(path.join(APP, 'm3d/model.js'));
const V = await import(path.join(APP, 'm3d/vec.js'));
const B3 = await import(path.join(APP, 'boolean3d.js'));
const M = await B3.manifold(() => import(pathToFileURL(path.resolve(MAN, 'manifold.js')).href));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const faces = (def) => [...def.faces.keys()];
const build = () => {
  const m = new M3.Model();
  const ids = {};
  m.change('build', () => {
    const box = (name, p, w, h, dz) => { const d = m.newDef('group', name); M3.addPolygon(d, M3.rectPts([0, 0, 0], [1, 0, 0], [0, 1, 0], w, h)); M3.pushPull(d, faces(d).pop(), dz); return m.place(m.root, d.id, V.translation(p)); };
    const cyl = (name, p, r, n, dz) => { const d = m.newDef('group', name); const pts = M3.ngonPts([0, 0, 0], [0, 0, 1], [1, 0, 0], r, n); M3.addPolygon(d, pts); M3.tagCurve(d, pts, 'circle', true); M3.pushPull(d, faces(d).pop(), dz); return m.place(m.root, d.id, V.translation(p)); };
    ids.cyl = cyl('Cyl', [0, 0, 0], 0.5, 16, 1);
    ids.box = box('Box', [3, 0, 0], 2, 2, 2);
    ids.inside = box('Inside', [10.2, 0.2, 0], 0.5, 0.5, 1);
    m.root.insts.get(ids.cyl).name = 'Mine';
    m.root.insts.get(ids.box).name = 'Boxy';
  });
  return { m, ids };
};
const sq = (x0, y0, x1, y1, z = 0) => [[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]];
const out = { cases: [] };
const run = (name, ring, d, keep, which) => {
  const { m, ids } = build();
  const snap = m.snapshot();
  const count = { volume: 0 };
  const r = X.cutSolid({ doc: { model3d: m } }, { B3, M3, M }, ring, d, keep, ids[which], count);
  const insts = [...m.root.insts.entries()].map(([iid, i]) => { const def = m.def(i.def); const info = M3.solidInfo(def); return { iid, name: i.name ?? null, def: def.name, verts: def.verts.size, faces: def.faces.size, closed: info.closed, volume: info.volume }; });
  out.cases.push({ name, ring, d, keep, iid: ids[which], r, count: count.volume, insts: fix(insts), snap });
};
const up = [0, 0, 1];
run('cyl-in', sq(0.1, -1, 2, 1), up, 'in', 'cyl');
run('cyl-out', sq(0.1, -1, 2, 1), up, 'out', 'cyl');
run('cyl-all-in', sq(-2, -2, 2, 2), up, 'in', 'cyl');
run('cyl-all-out', sq(-2, -2, 2, 2), up, 'out', 'cyl');
run('box-miss-in', sq(0.1, -1, 2, 1), up, 'in', 'box');
run('box-miss-out', sq(0.1, -1, 2, 1), up, 'out', 'box');
run('box-half', sq(2, -1, 4, 5), up, 'in', 'box');
run('box-side', [[2, 0, -1], [4, 0, -1], [4, 0, 5], [2, 0, 5]], [0, 1, 0], 'in', 'box');   // (a ring seen edge-on makes cutSolid throw; not run)
run('inside-in', sq(10, 0, 11, 1), up, 'in', 'inside');
console.log(JSON.stringify(out));

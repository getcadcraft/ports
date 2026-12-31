// Node oracle for estatic2d.js (0.17.0): solveElectrostatic and maxwellForce on small structured meshes.
//   node tests/oracle_js/estatic2d.mjs <partcraft-0.17.0>/app > tests/data/estatic2d_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const E = await import(pathToFileURL(path.join(appDir, 'estatic2d.js')).href);
const ser = (v) => JSON.parse(JSON.stringify(v, (k, x) => {
  if (ArrayBuffer.isView(x)) x = Array.from(x);
  if (typeof x === 'number' && !Number.isFinite(x)) return Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf';
  return x === undefined ? null : x;
}));
// a W x H box cut in nx x ny cells, each in two triangles (diagonal flipped on odd cells), nodes numbered row by row; region from the cell centre
function grid(W, H, nx, ny, regionAt, skew = 0) {
  const nodes = [], tris = [], region = [];
  for (let j = 0; j <= ny; j++) for (let i = 0; i <= nx; i++) nodes.push(i * W / nx + (i % 2 && j % 2 ? skew : 0), j * H / ny);
  const id = (i, j) => j * (nx + 1) + i;
  for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
    const q = [id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)], r = regionAt((i + 0.5) * W / nx, (j + 0.5) * H / ny);
    const t = (i + j) % 2 ? [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] : [[q[0], q[1], q[3]], [q[1], q[2], q[3]]];
    for (const a of t) { tris.push(...a); region.push(r); }
  }
  return { nodes: Float64Array.from(nodes), tris: Int32Array.from(tris), region: Int32Array.from(region) };
}
const plates = (x, y) => (x > 2 && x < 3 && y > 2 && y < 6 ? 1 : x > 7 && x < 8 && y > 2 && y < 6 ? 2 : x > 4 && x < 6 && y > 3 && y < 5 ? 3 : x > 0 && y > 7 ? 4 : 0);
const out = [];
// long arrays of the geometry are saved as count, sum, first and last (the Rust test computes the same from its own)
const summ = (a) => ({ n: a.length, sum: Array.from(a).reduce((s, v) => s + v, 0), first: a[0] ?? null, last: a[a.length - 1] ?? null });
function run(name, mesh, spec, force) {
  let r;
  try {
    const res = E.solveElectrostatic(mesh, spec), o = { ok: ser({ ...res, geom: Object.fromEntries(Object.entries(res.geom).map(([k, v]) => [k, summ(v)])), region: summ(res.region) }) };
    if (force) o.force = force.map((b) => ser(E.maxwellForce(mesh, res, (x, y) => x > b[0] && x < b[1] && y > b[2] && y < b[3], !!spec.axisym)));
    r = o;
  } catch (e) { r = { threw: String(e.message) }; }
  out.push({ name, mesh: ser(mesh), spec: ser({ ...spec, conductors: spec.conductors }), force: force ?? null, out: r });
}
const g = grid(10, 8, 10, 8, plates), g2 = grid(10, 8, 15, 12, plates, 0.1), g3 = grid(10, 8, 10, 8, (x, y) => (x > 2 && x < 4 && y > 2 && y < 6 ? 1 : 0), 0.15);
const box = [[1.5, 3.5, 1.5, 6.5], [6.5, 8.5, 1.5, 6.5], [-1, 11, -1, 9]];
run('two plates, grounded box', g, { conductors: [{ region: 1, volts: 10 }, { region: 2, volts: -4 }], outer: 'ground' }, box);
run('two plates, insulated', g, { conductors: [{ region: 1, volts: 10 }, { region: 2, volts: 0 }], outer: 'insulated' }, box.slice(0, 2));
run('plates in oil', g, { conductors: [{ region: 1, volts: 100 }, { region: 2, volts: 0 }], outer: 'ground', epsr: { 0: 1, 4: 4.5 } });
run('bad permittivities', g, { conductors: [{ region: 1, volts: 5 }, { region: 2, volts: 0 }], outer: 'ground', epsr: { 0: -2, 4: 0, 7: 5 } });
run('floating third conductor', g, { conductors: [{ region: 1, volts: 10 }, { region: 2, volts: 0 }, { region: 3, volts: null }], outer: 'ground', epsr: { 4: 3 } }, [[4, 6, 2, 6]]);
run('floating undefined volts', g, { conductors: [{ region: 1, volts: 3 }, { region: 3 }, { region: 2, volts: 0 }], outer: 'insulated' });
run('two floating', g, { conductors: [{ region: 1, volts: 10 }, { region: 2, volts: null }, { region: 3, volts: null }], outer: 'ground' });
run('one conductor, grounded box', g3, { conductors: [{ region: 1, volts: 1 }], outer: 'ground' }, [[1.5, 4.5, 1.5, 6.5]]);
run('refined mesh', g2, { conductors: [{ region: 1, volts: 10 }, { region: 2, volts: -4 }], outer: 'ground' }, [[1.5, 3.5, 1.5, 6.5]]);
run('axisymmetric grounded', g, { conductors: [{ region: 1, volts: 10 }, { region: 2, volts: 0 }], outer: 'ground', axisym: true }, box.slice(0, 1));
run('axisymmetric insulated', g, { conductors: [{ region: 1, volts: 10 }, { region: 2, volts: 2 }], outer: 'insulated', axisym: true }, box.slice(0, 2));
run('volts as text', g, { conductors: [{ region: 1, volts: '7' }, { region: 2, volts: 'x' }], outer: 'ground' });
run('spec region overrides', g, { region: Int32Array.from(g.region, (r) => (r === 4 ? 0 : r)), conductors: [{ region: 1, volts: 1 }, { region: 2, volts: 0 }], outer: 'ground', epsr: { 4: 9 } });
run('duplicate conductor regions', g, { conductors: [{ region: 1, volts: 1 }, { region: 1, volts: 2 }, { region: 2, volts: 0 }], outer: 'ground' });
run('no conductors', g, { conductors: [], outer: 'ground' });
run('conductor region absent', g, { conductors: [{ region: 9, volts: 1 }], outer: 'ground' });
const touch = grid(10, 8, 10, 8, (x, y) => (x > 2 && x < 4 && y > 2 && y < 6 ? 1 : x > 4 && x < 6 && y > 2 && y < 6 ? 2 : 0));
run('touching conductors', touch, { conductors: [{ region: 1, volts: 1 }, { region: 2, volts: 0 }], outer: 'ground' });
run('insulated, nothing fixed', grid(10, 8, 10, 8, () => 0), { conductors: [{ region: 5, volts: 1 }], outer: 'insulated' });
run('island of dielectric', grid(10, 8, 10, 8, (x, y) => (x > 2 && x < 4 && y > 2 && y < 6 ? 1 : x > 6 && x < 9 && y > 5 ? 3 : 0)), { conductors: [{ region: 1, volts: 1 }], outer: 'insulated' });
run('lone floating conductor', g3, { conductors: [{ region: 1, volts: null }], outer: 'ground' });
run('floating cut off', grid(10, 8, 10, 8, (x, y) => (x > 2 && x < 4 && y > 2 && y < 6 ? 1 : x > 6 && x < 8 && y > 2 && y < 6 ? 2 : 0)), { conductors: [{ region: 1, volts: 0 }, { region: 2, volts: null }], outer: 'insulated' });
const sk = grid(10, 8, 10, 8, plates, 0.4);
run('skewed mesh', sk, { conductors: [{ region: 1, volts: 10 }, { region: 2, volts: -4 }], outer: 'ground' }, box.slice(0, 1));
console.log(JSON.stringify(out));

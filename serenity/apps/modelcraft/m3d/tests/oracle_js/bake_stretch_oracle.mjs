// node bake_stretch_oracle.mjs [app-folder] > ../data/bake_stretch_oracle.json   (app folder: argument or env JSAPP; default ./app)
// shading/bake.js 0.17.0 `bakeMaterial(...).stretch` (MW.1585): the output node's stretch_x, stretch_y, stretch_z read as given, from
// a raw graph (a missing one is undefined, written null) and from the cleaned graph (its defaults and limits).
import path from 'node:path'; import { pathToFileURL } from 'node:url';
const app = path.resolve(process.argv[2] || process.env.JSAPP || './app');
const imp = (f) => import(pathToFileURL(path.join(app, f)).href);
const B = await imp('shading/bake.js'), G = await imp('shading/graph.js');
const raw = (params) => ({ format: 'cc-material', version: 1, name: 'stretch', nodes: [
  { id: 1, type: 'output', values: {}, params: { width: 0.4, height: 0.2, sharpness: 6, normal_strength: 1.5, displacement_scale: 0.03, mapping: 'box', ...params } },
  { id: 2, type: 'rgb', params: { color: '#cc6633' } }, { id: 3, type: 'value', params: { value: 0.35 } }],
  links: [{ from: [2, 'color'], to: [1, 'base_color'] }, { from: [3, 'value'], to: [1, 'specular_roughness'] }] });
const cases = {
  given: { stretch_x: 2, stretch_y: 3, stretch_z: 0.5 },
  linked: { stretch_x: 2, stretch_y: 2, stretch_z: 2, stretch_link: true },
  absent: {},
  partial: { stretch_y: 4 },
  out_of_range: { stretch_x: 20, stretch_y: 0, stretch_z: -1 },
  text: { stretch_x: '2', stretch_y: null, stretch_z: true },
  tiny: { stretch_x: 1e-9, stretch_y: 1e9, stretch_z: 0.1 },
};
const num = (x) => (x === undefined ? null : Number.isFinite(x) ? x : String(x));
const out = {};
for (const [k, p] of Object.entries(cases)) {
  const g = raw(p);
  const a = B.bakeMaterial(JSON.parse(JSON.stringify(g)), { size: 4 });
  const c = G.cleanGraph(JSON.parse(JSON.stringify(g)));
  const b = B.bakeMaterial(c.graph || c, { size: 4 });
  out[k] = { graph: g, raw: a.stretch.map(num), cleaned: b.stretch.map(num), mapping: a.mapping, size: a.size.map(num) };
}
console.log(JSON.stringify(out));

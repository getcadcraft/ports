// Oracle for compute/bench-make.js (0.17.0): makeScenes() — the seven bench scenes. Each mesh is kept as a summary (counts, sums,
// index-weighted sums, first and last values); everything else of a scene (camera, materials, instances, lights, scatter, frames) whole.
// usage: node bench_make_oracle.mjs <folder holding the 0.17.0 app/ folder> > bench_make_oracle.json   (or env JSAPP; default folder: modelcraft-0.17.0)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.argv[2] || process.env.JSAPP || 'modelcraft-0.17.0';
const { makeScenes } = await import(pathToFileURL(path.resolve(app, 'app/compute/bench-make.js')).href);
const sumw = (a) => ({ n: a.length, sum: a.reduce((s, x) => s + x, 0), wsum: a.reduce((s, x, i) => s + (i + 1) * x, 0), first: a.slice(0, 6), last: a.slice(-6) });
const scenes = makeScenes();
const out = {};
for (const [k, s] of Object.entries(scenes)) {
  out[k] = { ...JSON.parse(JSON.stringify(s)), meshes: s.meshes.map((m) => ({ name: m.name, positions: sumw(m.positions), indices: sumw(m.indices) })) };
}
process.stdout.write(JSON.stringify(out) + '\n');

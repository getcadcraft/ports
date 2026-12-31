// DC_APP=<0.17.0 app folder> DC_TMP=<scratch folder> node --import ./reg.mjs o_bent_prims.mjs <out.json> ../data/marks_017_oracle.json
// drawings.js bentPrims of 0.17.0 (private: the file is copied with the name exported) on four bent plates (along x with one bend, along y with two bends and a turn
// of 30 degrees, a sloped one, a standing one with a radius) in eight views (plan, elevation, two sides, a tilted one, and the same three views from behind).
// The model is the bent plate of the model of tests/data/marks_017_oracle.json (its 12th entry) with the members replaced.
import fs from 'node:fs';
import path from 'node:path';
import { expose } from './expose.mjs';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const M = await import(path.join(A, 'model.js'));
const { build } = await import(path.join(A, 'build.js'));
const D = await expose('drawings.js', ['bentPrims'], 'dr');
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const base = JSON.parse(JSON.parse(fs.readFileSync(process.argv[3], 'utf8'))[11].text);
const plate = (id, start, end, rotation, bends) => ({ id, type: 'plate', profile: 'PL10x200', material: 'A36', start, end, rotation, position: 'middle', name: '', cuts: [], holes: [], phase: 1, bends });
base.members = [
  plate('m1', [0, 0, 0], [800, 0, 0], 0, [{ at: 300, angle: 90 }]),
  plate('m2', [0, 1000, 0], [0, 2200, 0], 30, [{ at: 300, angle: 60, r: 20 }, { at: 700, angle: -45 }]),
  plate('m3', [2000, 0, 0], [2600, 0, 400], 0, [{ at: 250, angle: 30 }]),
  plate('m4', [3000, 0, 0], [3000, 0, 900], 90, [{ at: 400, angle: 90, r: 15 }]),
];
base.phases = [{ n: 1, name: '' }];
const text = JSON.stringify(base);
const m = new M.Model(M.emptyState('x'));
m.load(text);
const built = build(m.state);
const norm = (v) => { const l = Math.hypot(...v); return v.map((x) => x / l); };
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const tilt = (() => { const N = norm([-0.55, 1, 0.6]), U0 = [0, 0, 1], d = U0[0] * N[0] + U0[1] * N[1] + U0[2] * N[2], U = norm(U0.map((x, i) => x - N[i] * d)); return { R: cross(U, N), U, N }; })();
const views = [
  { name: 'plan', R: [1, 0, 0], U: [0, 1, 0], N: [0, 0, 1] },
  { name: 'elevation', R: [1, 0, 0], U: [0, 0, 1], N: [0, -1, 0] },
  { name: 'side', R: [0, 1, 0], U: [0, 0, 1], N: [1, 0, 0] },
  { name: 'tilted', ...tilt },
  { name: 'plan from below', R: [1, 0, 0], U: [0, -1, 0], N: [0, 0, -1] },
  { name: 'elevation from behind', R: [-1, 0, 0], U: [0, 0, 1], N: [0, 1, 0] },
  { name: 'side from behind', R: [0, -1, 0], U: [0, 0, 1], N: [-1, 0, 0] },
  { name: 'tilted the other way', R: tilt.R.map((x) => -x), U: tilt.U, N: tilt.N.map((x) => -x) },
];
const cases = [];
for (const part of built.parts) {
  if (!part.bends) continue;
  for (const v of views) {
    const P = (p) => [p[0] * v.R[0] + p[1] * v.R[1] + p[2] * v.R[2], p[0] * v.U[0] + p[1] * v.U[1] + p[2] * v.U[2]];
    const prims = D.bentPrims(part, { kind: 'plan', R: v.R, U: v.U, N: v.N }, P, 'B' + part.id).map((q) => ({ kind: q.kind, pts: q.pts, w: q.style.w, depth: q.depth, tag: q.tag ?? null, along: q.along ?? null }));
    cases.push({ part: part.id, view: v.name, R: v.R, U: v.U, N: v.N, prims });
  }
}
const out = JSON.stringify(J({ text, cases })).replace(/[\u0080-\uffff]/g, (c) => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0'));
fs.writeFileSync(process.argv[2], out);

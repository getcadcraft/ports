// The Node oracle for res-roof.js edgeEntry / keepOverhangs / clipBandLocal (BimCraft 0.17.0). Writes <out-dir>/roof_edges_oracle.json.
//   node tests/roof_edges_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3]);
const R = await import(pathToFileURL(path.join(REL, 'app', 'res-roof.js')).href);
const S = await import(pathToFileURL(path.join(REL, 'app', 'res-roofshape.js')).href);
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const J = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const curs = [null, { kind: 'pitch' }, { kind: 'pitch', pitch: 30 }, { kind: 'pitch', overhang: 450 }, { kind: 'gable', overhang: 200 }, { kind: 'none' }, { kind: 'pitch', pitch: 35, overhang: 100 }];
const kinds = ['pitch', 'gable', 'none'];
const patches = [{}, { kind: 'gable' }, { kind: 'pitch', pitch: 35 }, { pitch: 35 }, { pitch: 35.0000001 }, { overhang: 300 }, { overhang: undefined }, { pitch: NaN }, { kind: 'none', overhang: 0 }, { pitch: 40, overhang: 12.5 }];
const entries = [];
for (const c of curs) for (const k of kinds) for (const p of patches) for (const rp of [35, 30]) entries.push({ cur: c, kind: k, patch: J(p), has: Object.keys(p).filter((x) => p[x] === undefined), nan: Object.keys(p).filter((x) => typeof p[x] === 'number' && Number.isNaN(p[x])), roofPitch: rp, out: J(R.edgeEntry(c, k, p, rp)) });
const maps = [[], [['a', { kind: 'pitch' }]], [['a', { kind: 'gable' }], ['b', { kind: 'none' }]], [['a', { kind: 'pitch', pitch: 20 }], ['c', { kind: 'gable', overhang: 5 }]]];
const prevs = [[], [['a', { kind: 'pitch', overhang: 300 }]], [['a', { kind: 'gable', overhang: 100 }], ['b', { kind: 'pitch', overhang: 50 }], ['z', { kind: 'none', overhang: 9 }]], [['b', { kind: 'pitch' }], ['c', { kind: 'pitch', overhang: 0 }]]];
const keeps = [];
for (const n of maps) for (const p of prevs) keeps.push({ next: n, prev: p, out: J([...R.keepOverhangs(new Map(n), new Map(p))]) });
const polys = [[[0, 0], [10, 0], [10, 10], [0, 10]], [[0, 0], [20, 5], [10, 30], [-5, 12]], [[-3, -3], [3, -3], [3, 3], [-3, 3]], [[0, 0], [1, 1]]];
const clips = [];
for (const p of polys) for (const axis of [0, 1]) for (const [lo, hi] of [[2, 8], [-100, 100], [5, 5], [11, 20], [-2, 1]]) clips.push({ poly: p, axis, lo, hi, out: J(S.clipBand(p, (q) => q[axis], lo, hi)) });
fs.writeFileSync(path.join(out, 'roof_edges_oracle.json'), JSON.stringify({ entries, keeps, clips }));
console.log(entries.length, keeps.length, clips.length);

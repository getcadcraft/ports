// Node oracle for floor-frame.js (pure parts), beam-block.js and poly-clip.js (BimCraft 0.17.0), run through the release's own modules.
//   node tests/fp21b3_frame_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean } from './wall_e_common.mjs';
const B = await boot(process.argv[3]);
const FF = await B.imp('floor-frame.js'), BB = await B.imp('beam-block.js'), PC = await B.imp('poly-clip.js');
const rect = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
const polys = {
  r6x4: rect(0, 0, 6000, 4000), r4x7: rect(0, 0, 4000, 7000), sq: rect(1000, 1000, 3500, 3500), tiny: rect(0, 0, 5, 5), thin: rect(0, 0, 8000, 90),
  L: [[0, 0], [6000, 0], [6000, 2500], [2500, 2500], [2500, 5000], [0, 5000]], tri: [[0, 0], [5000, 0], [2000, 4000]], cw: [[0, 0], [0, 3000], [4000, 3000], [4000, 0]],
  two: [[0, 0], [1, 1]], off: rect(-3000, 2000, 2500, 6000),
};
const holes = { none: [], one: [rect(1000, 1000, 2000, 2000)], two: [rect(500, 500, 1200, 1200), rect(2500, 1500, 3200, 2600)], edge: [rect(-100, 1000, 800, 2000)] };
const frames = [
  null, undefined, {}, { construction: 'slab' }, { construction: 'framed' }, { construction: 'framed', spacing: 600, direction: 45, sheathing: 22, width: 50, joists3d: true },
  { construction: 'framed', spacing: 50, direction: -30, sheathing: -1, width: 0 }, { construction: 'framed', spacing: '400', direction: '270', sheathing: '', width: null, joists3d: 'yes' },
  { construction: 'framed', spacing: NaN, direction: 'x', sheathing: Infinity, width: 38 }, { construction: 'framed', spacing: 101, direction: 90 }, { construction: 'framed', spacing: 100, direction: 179.9, width: 2000 },
  { construction: 'beamblock' }, { construction: 'beamblock', direction: 90 }, { construction: 'beamblock', beamWidth: 100, blockLength: 500, start: 0, beams3d: 1, catalogue: 'X'.repeat(100), maxSpan: 3000 },
  { construction: 'beamblock', start: '', direction: '45', beamWidth: -4, blockWidth: 0, topping: '60', maxSpan: 'a' }, { construction: 'beamblock', start: -5, minGap: 400, lengthStep: 300, bearing: 150 },
  { construction: 'beamblock', beamWidth: 125, blockLength: 440, start: 3000, direction: 180 }, { construction: 'beamblock', direction: 0.5, start: 1e9 },
];
const out = { polys, holes, frames: clean(frames.map((f) => (f === undefined ? { undef: true } : f))), clean: [], dirs: {}, layouts: [], bb: [], cat: [], start: [], cons: [], defaults: {}, clip: [], tri: [], weld: [], clipLine: [] };
for (const f of frames) out.clean.push(clean(FF.cleanFrame(f)));
for (const f of frames) out.cons.push(FF.constructionOf(f));
for (const [k, p] of Object.entries(polys)) out.dirs[k] = FF.shortSideDirection(p);
out.defaults = clean({ m: FF.FRAME_DEFAULTS(true), i: FF.FRAME_DEFAULTS(false), bm: BB.BB_DEFAULTS(true), bi: BB.BB_DEFAULTS(false), th: BB.bbThickness(BB.cleanBB({ construction: 'beamblock' })) });
for (const c of ['slab', 'framed', 'beamblock', 'x']) for (const m of [true, false]) for (const p of [null, polys.r6x4, polys.r4x7]) out.start.push({ c, m, p: p ? Object.keys(polys).find((k) => polys[k] === p) : null, r: clean(FF.startFloor(c, m, p)) });
const sum = (L) => ({ count: L.count, length: L.length, sheathingArea: L.sheathingArea, capped: L.capped, joists: L.joists.length > 40 ? L.joists.filter((_, i) => i % 7 === 0 || i === L.joists.length - 1) : L.joists, n: L.joists.length });
for (const [pk, p] of Object.entries(polys)) for (const [hk, h] of Object.entries(holes)) for (const fi of [5, 6, 7, 9, 10, 4]) {
  if (hk !== 'none' && !['r6x4', 'L', 'off', 'sq'].includes(pk)) continue;
  out.layouts.push({ pk, hk, fi, r: clean(sum(FF.layout(p, h, frames[fi]))) });
}
const bbs = frames.map((f, i) => i).filter((i) => frames[i] && frames[i].construction === 'beamblock');
for (const [pk, p] of Object.entries(polys)) for (const [hk, h] of Object.entries(holes)) for (const fi of bbs) {
  if (hk !== 'none' && !['r6x4', 'L', 'off', 'sq'].includes(pk)) continue;
  const L = BB.bbLayout(p, h, frames[fi]);
  out.bb.push({ pk, hk, fi, r: clean({ ...L, beams: L.beams.length > 30 ? L.beams.filter((_, i) => i % 5 === 0) : L.beams, bays: L.bays.length > 30 ? L.bays.filter((_, i) => i % 5 === 0) : L.bays, nb: L.beams.length, nbay: L.bays.length }) });
}
out.bb.push({ pk: 'none', hk: 'none', fi: -1, r: clean(BB.bbLayout(null, [], frames[11])), nul: 'poly' }, { pk: 'none', hk: 'none', fi: -2, r: clean(BB.bbLayout(polys.r6x4, [], null)), nul: 'frame' });
const cats = ['', 'Name;BeamWidth;BeamDepth;BlockLength;BlockWidth;BlockDepth\nA;125;150;440;215;100\nB;100,5;150;440;215;100\n\nC;x;1;1;1;1\n;1;1;1;1;1',
  '\uFEFFname,beam width,beam_depth,block-length,blockwidth,blockdepth,maxspan\r\n"T1",125,150,440,215,100,4500\r\nT2,125,150,440,215,100,\r\nT3,125,150,440,215,100,60000\r\n',
  'name,beamwidth\nA,1', '\n\n  \nname;beamwidth;beamdepth;blocklength;blockwidth;blockdepth\nZ;5001;1;1;1;1\nY;+5;-0;1;1;1', null, 12];
for (const t of cats) out.cat.push({ t: t === null ? { nul: 1 } : t, r: clean(BB.parseCatalogue(t === null ? undefined : t)) });
const many = 'name,beamwidth,beamdepth,blocklength,blockwidth,blockdepth\n' + Array.from({ length: 503 }, (_, i) => `N${i},10,10,10,10,10`).join('\n');
out.cat.push({ t: { many: 503 }, r: clean(((r) => ({ rows: r.rows.length, errors: r.errors, last: r.rows.at(-1) }))(BB.parseCatalogue(many))) });
const cp = [[0, 0], [4, 0], [4, 3], [0, 3]], cp2 = [[2, 1], [6, 1], [6, 5], [2, 5]];
const pc = [['a', cp, cp2], ['cw', cp, cp2.slice().reverse()], ['apart', cp, [[10, 10], [12, 10], [12, 12]]], ['tri', [[0, 0], [10, 0], [0, 10]], [[1, 1], [9, 1], [1, 9]]], ['edge', cp, [[4, 0], [8, 0], [8, 3], [4, 3]]],
  ['big', rect(0, 0, 3000, 2000), [[1000, -500], [2500, 3000], [-200, 1500]]], ['same', cp, cp], ['sliver', rect(0, 0, 100, 100), rect(0, 99.9, 100, 200)]];
for (const [k, a, b] of pc) out.clip.push({ k, a, b, i: clean(PC.intersectConvex(a, b)), s: clean(PC.subtract(a, b)), area: PC.areaOf(a), ccw: clean(PC.ccw(a)) });
for (const [k, p] of Object.entries(polys)) out.tri.push({ k, r: clean(PC.triangles(p)) });
out.tri.push({ k: 'star', r: clean(PC.triangles([[0, 0], [4, 1], [8, 0], [7, 4], [8, 8], [4, 7], [0, 8], [1, 4]])) }, { k: 'dup', r: clean(PC.triangles([[0, 0], [4, 0], [4, 0], [4, 4], [0, 4]])) },
  { k: 'line', r: clean(PC.triangles([[0, 0], [1, 1], [2, 2], [3, 3]])) });
const wl = [['two', [[[0, 0], [4, 0], [4, 4], [0, 4]], [[4, 0], [8, 0], [8, 4], [4, 4]]]], ['tee', [[[0, 0], [8, 0], [8, 4], [0, 4]], [[2, 4], [6, 4], [6, 8], [2, 8]]]],
  ['near', [[[0, 0], [100, 0], [100, 100], [0, 100]], [[100.004, 0], [200, 0], [200, 100], [100.004, 100]]]], ['empty', []], ['dupe', [[[0, 0], [0, 0], [1, 0]], [[0, 0], [5, 0], [5, 5], [0, 5]]]],
  ['grid', [0, 1, 2].flatMap((i) => [0, 1].map((j) => rect(i * 1000, j * 700, i * 1000 + 1000, j * 700 + 700)))], ['mixed', [rect(0, 0, 1000, 1000), [[1000, 300], [1800, 300], [1800, 900], [1000, 900]], [[0, 1000], [1000, 1000], [500, 1800]]]]];
for (const [k, p] of wl) out.weld.push({ k, p, r: clean(PC.weld(p)) });
const rings = [polys.r6x4, holes.one[0]];
for (const [o, c, s] of [[[0, 0], 1, 0], [[0, 100], 1, 0], [[0, 0], 0, 1], [[1500, 0], 0, 1], [[0, 1500], Math.SQRT1_2, Math.SQRT1_2], [[-9000, 0], 1, 0], [[0, 1000], 1, 0], [[0, 4000], 1, 0], [[3000, 0], 0, 1]]) out.clipLine.push({ o, c, s, r: clean(FF.clipLine(o, c, s, rings)), tiny: clean(FF.clipLine(o, c, s, [polys.tiny])) });
fs.writeFileSync(path.join(process.argv[2], 'fp21b3_frame_oracle.json'), JSON.stringify(out));
console.log('ok', JSON.stringify(out).length);

// Node oracle for floor-shape.js (checkShape, solidOf, heightOf, carryShape, readShape, writeShape) and carryHeights of floor-falls-model.js,
// BimCraft 0.17.0:  node tests/fp21b3_shape_oracle.mjs <out-dir> <release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, scenario, thrown } from './fp21b3_lib.mjs';
const OUT = process.argv[2], B = await boot(process.argv[3]);
const text = fs.readFileSync(path.join(OUT, 'fp21b3_base.ifc'), 'utf8'), info = JSON.parse(fs.readFileSync(path.join(OUT, 'fp21b3_base_info.json'), 'utf8'));
const SH = await B.imp('floor-shape.js'), FM = await B.imp('floor-falls-model.js');
const t = (f) => { try { return clean(f()); } catch (e) { return { threw: thrown(e) }; } };
const sq = (x, y, a, b) => [[x, y], [x + a, y], [x + a, y + b], [x, y + b]];
const floor = (over = {}) => ({ points: sq(0, 0, 6000, 4000), openings: [], fa: false, frame: null, thickness: 200, offset: 0, ...over });
const shapes = {
  empty: {},
  pts: { points: [{ p: [3000, 2000], h: 100 }, { p: [1000, 1000], h: -50 }], corners: [0, 50, null, -30], lines: [{ a: 'p0', b: 'c0' }, { a: 'p0', b: 'c2' }] },
  flat: { under: 'flat', least: 80, points: [{ p: [3000, 2000], h: -40 }], corners: [], lines: [] },
  flatThin: { under: 'flat', least: 100, points: [{ p: [3000, 2000], h: -150 }], corners: [], lines: [] },
  flatLeast: { under: 'flat', least: 3, points: [], corners: [], lines: [] },
  range: { points: [{ p: [3000, 2000], h: 2500 }], corners: [], lines: [] },
  rangeLo: { points: [{ p: [3000, 2000], h: -2500 }], corners: [], lines: [] },
  off: { points: [{ p: [9000, 2000], h: 10 }], corners: [], lines: [] },
  badLine: { points: [], corners: [], lines: [{ a: 'c0', b: 'c0' }] },
  cross: { points: [], corners: [], lines: [{ a: 'c0', b: 'c2' }, { a: 'c1', b: 'c3' }] },
  ridge: { points: [{ p: [3000, 2000], h: 120 }], corners: [0, 0, 0, 0], lines: [{ a: 'c0', b: 'p0' }, { a: 'p0', b: 'c2' }] },
};
const floors = {
  plain: floor(), hole: floor({ openings: [{ points: sq(1000, 1000, 800, 800) }] }), area: floor({ fa: { x: 1 } }), bb: floor({ frame: { construction: 'beamblock' } }), framed: floor({ frame: { construction: 'framed' } }),
  off: floor({ offset: 100, thickness: 250 }), lshape: floor({ points: [[0, 0], [6000, 0], [6000, 2000], [3000, 2000], [3000, 4000], [0, 4000]] }),
};
const out = { check: [], solid: [], height: [], carry: [], carryHeights: [] };
for (const [fn, f] of Object.entries(floors)) for (const [sn, s] of Object.entries(shapes)) {
  const r = t(() => SH.checkShape(s, f)); out.check.push({ f: fn, s: sn, shape: s, floor: f, r });
  if (r.clean && !(fn === 'framed' || fn === 'area' || fn === 'bb')) {
    const ff = { ...f, shape: r.clean };
    const sol = t(() => { const x = SH.solidOf(ff); return { np: x.closed.points.length, nt: x.closed.tris.length, sz: x.closed.points.reduce((a, p) => a + p[2], 0), sx: x.closed.points.reduce((a, p, i) => a + p[0] * (1 + i % 7) + p[1] * (1 + i % 5), 0), st: x.closed.tris.reduce((a, q, i) => a + (q[0] * 3 + q[1] * 5 + q[2] * 7) * (1 + i % 11), 0), volume: x.volume, grossVolume: x.grossVolume, zMin: x.zMin, zMax: x.zMax, thinnest: x.thinnest, thickest: x.thickest }; });
    out.solid.push({ f: fn, s: sn, ff, sol });
    out.height.push({ f: fn, s: sn, ff, h: [[3000, 2000], [100, 100], [5900, 3900], [9000, 9000], [1500, 500], [4500, 3000]].map((p) => [p, SH.heightOf(ff, p)]) });
  }
}
// carry: a moved, turned, reshaped floor
const base = floor({ openings: [{ points: sq(1000, 1000, 800, 800) }] });
const sh0 = SH.checkShape({ points: [{ p: [3000, 2000], h: 100 }, { p: [2500, 3000], h: -60 }], corners: [0, 50, null, -30], lines: [{ a: 'p0', b: 'c0' }, { a: 'p0', b: 'c2' }] }, base).clean;
const rings0 = [base.points, ...base.openings.map((o) => o.points)];
const moved = (dx, dy) => ({ points: base.points.map((p) => [p[0] + dx, p[1] + dy]), openings: base.openings.map((o) => ({ points: o.points.map((p) => [p[0] + dx, p[1] + dy]) })) });
const turned = () => { const c = Math.cos(0.7), s = Math.sin(0.7), T = (p) => [p[0] * c - p[1] * s + 100, p[0] * s + p[1] * c - 50]; return { points: base.points.map(T), openings: base.openings.map((o) => ({ points: o.points.map(T) })) }; };
const mirrored = () => ({ points: base.points.map((p) => [-p[0], p[1]]).reverse(), openings: base.openings.map((o) => ({ points: o.points.map((p) => [-p[0], p[1]]).reverse() })) });
const reshaped = () => ({ points: [[0, 0], [6000, 0], [6000, 3000], [0, 3000]], openings: base.openings });
const reshaped2 = () => ({ points: [[0, 0], [5000, 0], [5000, 4000], [2000, 4500], [0, 4000]], openings: [] });
const small = () => ({ points: sq(0, 0, 2500, 2500), openings: [] });
const cases = { same: () => base, move: () => moved(500, 300), turn: turned, mirror: mirrored, reshape: reshaped, reshape2: reshaped2, small, noRings: () => base };
for (const [n, fn] of Object.entries(cases)) {
  const nf = { ...base, ...fn() };
  out.carry.push({ n, nf, shape: sh0, rings: n === 'noRings' ? [] : rings0, r: t(() => SH.carryShape(sh0, n === 'noRings' ? [] : rings0, nf)) });
  const T = FM.rigidMap(rings0, [nf.points, ...nf.openings.map((o) => o.points)]);
  const falls = { edge: 40, least: 20, points: sh0.points, corners: sh0.corners, lines: sh0.lines, slope: { edge: 1, fall: 0.02 } };
  out.carryHeights.push({ n, nf, rings: rings0, falls, withT: !!T, r: t(() => FM.carryHeights(falls, rings0, nf, T)), r2: t(() => FM.carryHeights({ ...falls, slope: undefined }, rings0, nf, T, { lo: -2000, hi: 2000 })) });
}
// in the file
const ed0 = await B.load(text), { ModelWriter } = B;
const run = (w, s) => {
  const id = info.floors[s.fl].id;
  switch (s.fn) {
    case 'write': SH.writeShape(w, id, s.shape, s.rings); return {};
    case 'read': return { r: SH.readShape(w, id) };
    default: throw new Error(s.fn);
  }
};
const ring = [base.points, base.openings[0].points];
out.ops = [];
out.ops.push(await scenario(B, 'shape.file', text, [{ fn: 'read', fl: 0 }, { fn: 'write', fl: 0, shape: null, rings: [] }, { fn: 'write', fl: 0, shape: sh0, rings: ring }, { fn: 'read', fl: 0 }, { fn: 'write', fl: 0, shape: { ...sh0, under: 'flat', least: 77.5 }, rings: ring }, { fn: 'read', fl: 0 }, { fn: 'write', fl: 0, shape: null, rings: [] }, { fn: 'read', fl: 0 }, { fn: 'read', fl: 1 }], run));
fs.writeFileSync(path.join(OUT, 'fp21b3_shape_oracle.json'), JSON.stringify(out));
console.log('ok', JSON.stringify(out).length, out.check.length, out.solid.length, out.ops[0].threw);

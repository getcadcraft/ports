// Node oracle for tube-profile.js (0.17.0).
//   node tests/tube_profile_oracle.mjs <partcraft-0.17.0>/app > tests/data/tube_profile_oracle.json
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const T = await import(new URL('tube-profile.js', appDir).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const base = { kind: 'tube', height: 20 };
const feats = [
  { ...base, diameter: 20, wall: 2 }, { ...base, diameter: 20, wall: 2, sweep: 200, start: 30 }, { ...base, diameter: 20, wall: 2, sweep: 200, roundEnds: true },
  { ...base, diameter: 20, wall: 4, sweep: 340, roundEnds: true }, { ...base, diameter: 20, wall: 2, sweep: 90, start: 400, roundEnds: true, inner: 'round', bore: 10 },
  { ...base, outer: 'square', across: 30, wall: 3 }, { ...base, outer: 'square', across: 30, wall: 3, corner: 5 }, { ...base, outer: 'square', across: 30, wall: 3, corner: 5, sweep: 120, start: 10 },
  { ...base, outer: 'square', across: 30, corner: 16, inner: 'none' }, { ...base, outer: 'square', across: 30, corner: -1, inner: 'none' }, { ...base, outer: 'hex', across: 30, wall: 3 },
  { ...base, outer: 'hex', across: 30, inner: 'round', bore: 20 }, { ...base, outer: 'hex', across: 30, inner: 'round', bore: 29 }, { ...base, outer: 'hex', across: 30, inner: 'round', bore: 31 },
  { ...base, outer: 'oct', across: 30, inner: 'square', bore: 18, sweep: 270, start: 45 }, { ...base, outer: 'round', diameter: 30, inner: 'hex', bore: 15 },
  { ...base, outer: 'poly', sides: 5, across: 30, wall: 3 }, { ...base, outer: 'poly', sides: 7, across: 30, inner: 'poly', boreSides: 3, bore: 12, sweep: 100 }, { ...base, outer: 'poly', sides: 2, across: 30, wall: 3 },
  { ...base, outer: 'poly', sides: 65, across: 30, wall: 3 }, { ...base, outer: 'poly', sides: 5.5, across: 30, wall: 3 }, { ...base, outer: 'square', across: 30, inner: 'poly', bore: 10, boreSides: 70 },
  { ...base, outer: 'ellipse', length: 40, width: 20, wall: 2 }, { ...base, outer: 'ellipse', length: 40, width: 20, wall: 6 }, { ...base, outer: 'ellipse', length: 40, width: 20, inner: 'none' },
  { ...base, outer: 'slot', length: 40, width: 20, wall: 2 }, { ...base, outer: 'slot', length: 20, width: 20, wall: 2 }, { ...base, outer: 'slot', length: 40, width: 20, wall: 10 }, { ...base, outer: 'slot', length: 40, width: 20, inner: 'none' },
  { ...base, outer: 'slot', length: 10, width: 20, wall: 1 }, { ...base, outer: 'slot', length: 40, width: 20, wall: 2, sweep: 90 }, { ...base, outer: 'slot', length: 40, width: 20, wall: 2, inner: 'round' },
  { ...base, outer: 'ellipse', length: 40, width: 20, wall: 0.1 }, { ...base, outer: 'cone', diameter: 5, wall: 1 }, { ...base, diameter: 20, inner: 'blob', wall: 2 }, { ...base, diameter: 0, wall: 2 }, { ...base, diameter: 20, wall: 0 }, { ...base, diameter: 20, wall: 10 },
  { ...base, diameter: 20, wall: 0.2 }, { ...base, height: 0, diameter: 20, wall: 2 }, { ...base, outer: 'hex', across: 30, inner: 'hex', bore: 28 }, { kind: 'cyl', diameter: 20 },
  { ...base, diameter: 20, inner: 'round', bore: 15, wall: 1 }, { ...base, outer: 'square', across: 30, corner: 8, inner: 'square', bore: 20 }, { ...base, outer: 'square', across: 30, corner: 8, inner: 'oct', bore: 20, sweep: 200 },
  { ...base, diameter: 20, wall: 2, sweep: 359, start: -45, roundEnds: true }, { ...base, diameter: 20, wall: 2, sweep: 360, roundEnds: true }, { ...base, diameter: 20, wall: 2, sweep: 10, roundEnds: true }, { ...base, outer: 'poly', sides: 6, across: 30, wall: 3, sweep: 90, start: 100 },
];
const out = [];
for (const [i, f] of feats.entries()) {
  const c = { i, f: jn(f) };
  const t = (fn) => { try { return jn(fn()); } catch (e) { return { threw: String(e.message) }; } };
  c.preds = { outer: T.tubeOuter(f), inner: T.tubeInner(f), oval: T.tubeOval(f), profiled: T.tubeProfiled(f), ends: T.tubeEndsAllowed(f), rounded: T.tubeRounded(f), poly: T.tubePolygonal(f), exact: T.tubeExact(f), size: jn(T.tubeOuterSize(f)) };
  c.specs = t(() => T.tubeSpecs(f));
  c.problem = t(() => T.tubeProblem(f));
  c.wall = t(() => T.tubeWall(f));
  c.volume = t(() => T.tubeVolume(f, f.sweep ?? 360, f.start || 0));
  c.wallmax = t(() => T.ellipseWallMax(f));
  c.fit = t(() => T.tubeFitBore({ ...f, wall: f.wall ?? 2 }));
  c.loop = t(() => T.tubeLoop(f));
  c.points = t(() => { const { outer, inner } = T.tubeSpecs(f); const r = (s, tag) => { const p = T.tubePoints(T.tubeOutline(s, tag), 24); return { n: p.length, first: p[0], last: p[p.length - 1], sum: p.reduce((a, q) => a + q[0] * 3 + q[1], 0) }; }; return { outer: r(outer, 'side'), inner: inner ? r(inner, 'inner') : null }; });
  c.outline = t(() => { const { outer, inner } = T.tubeSpecs(f); return { outer: T.tubeOutline(outer, 'side'), inner: inner ? T.tubeOutline(inner, 'inner') : null }; });
  c.sides = t(() => T.tubeSides(f, { O: [1, 2, 3], ex: [1, 0, 0], ey: [0, 0, 1], n: [0, -1, 0] }, -1));
  out.push(c);
}
const per = [[3, 4], [1, 1], [20, 10], [0, 0], [5, 0], [1e-9, 1]].map(([a, b]) => ({ a, b, p: jn(T.ellipsePerimeter(a, b)) }));
console.log(JSON.stringify({ cases: out, per, consts: { TUBE_OUTERS: T.TUBE_OUTERS, TUBE_INNERS: T.TUBE_INNERS, TUBE_OVALS: T.TUBE_OVALS, LEAST: T.TUBE_LEAST_WALL, MIN: T.TUBE_MIN_SIDES, MAX: T.TUBE_MAX_SIDES } }));

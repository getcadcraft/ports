// CC_APP=<the 0.17.0 app/ folder> node pline_grips_oracle.mjs > pline_grips_oracle.json
// Runs app/pline-grips.js (grips, modes, drags, typed values, add/remove vertex, lengthen) of CadCraft 0.17.0 over polylines
// with straight sides, arcs, widths and elevations, open and closed.
const A = process.env.CC_APP || 'app';
const G = await import(A + '/pline-grips.js');
const norm = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const V = (x, y, o = {}) => ({ x, y, ...o });
const poly = (pts, o = {}) => ({ type: 'poly', layer: '0', closed: false, pts, ...o });
const polys = {
  open3: poly([V(0, 0), V(10, 0), V(10, 6)]),
  closed4: poly([V(0, 0), V(10, 0), V(10, 6), V(0, 6)], { closed: true }),
  arcmid: poly([V(0, 0), V(10, 0, { b: 0.5 }), V(10, 8), V(0, 8, { b: -0.4 })], { closed: true }),
  arcend: poly([V(0, 0, { b: 1 }), V(8, 0), V(8, 5, { b: -0.3 }), V(2, 5)]),
  widths: poly([V(0, 0, { sw: 1, ew: 3 }), V(10, 0, { sw: 0.5 }), V(10, 5, { z: 4 }), V(0, 5)], { w: 2 }),
  widthsC: poly([V(0, 0, { sw: 1, ew: 3 }), V(10, 0, { ew: 1 }), V(10, 5)], { closed: true, w: 0.5 }),
  nearpar: poly([V(0, 0), V(10, 0), V(20, 0.1), V(30, 5)]),
  zero: poly([V(0, 0), V(0, 0), V(5, 5)]),
  two: poly([V(0, 0), V(5, 0)]),
  tri: poly([V(0, 0), V(4, 0), V(2, 3)], { closed: true }),
  semi: poly([V(0, 0, { b: 1 }), V(6, 0)]),
  major: poly([V(0, 0, { b: 3 }), V(6, 0)]),
  tiny: poly([V(0, 0, { b: 1e-13 }), V(6, 0), V(6, 6)]),
};
const pts = [{ x: 4, y: 2 }, { x: 5, y: -3 }, { x: 12, y: 3 }, { x: 0, y: 0 }, { x: 10, y: 0 }, { x: 5, y: 0 }];
const out = { polys, pts, grips: {}, move: [], apply: [], typed: [], tv: [], single: [] };
const modes = ['stretch', 'lengthen', 'addv', 'removev', 'toline', 'toarc', 'other'];
const slim = (r) => (r && r.type === 'poly' ? { pts: r.pts, closed: r.closed } : r && r.e ? { pts: r.e.pts, closed: r.e.closed } : r);
const safe = (f) => { try { return norm(slim(f())); } catch (e) { return { threw: true }; } };
for (const [name, e] of Object.entries(polys)) {
  out.grips[name] = norm(G.plineGrips(e));
  const keys = out.grips[name].map((g) => g.key).concat(['v99', 'x1']);
  for (const key of keys) {
    out.apply.push({ n: name, key, modes: safe(() => G.gripModes(e, key)) });
    for (const to of pts.slice(0, 3)) out.move.push({ n: name, key, to, r: safe(() => G.plineGripMove(e, key, to)) });
    for (const mode of modes.slice(0, 6)) for (const p of pts.slice(0, 2)) {
      out.typed.push({ n: name, key, mode, p, r: safe(() => G.applyGrip(e, key, mode, p)) });
    }
    for (const mode of ['stretch', 'lengthen', 'toarc', 'addv']) out.tv.push({ n: name, key, mode, r: safe(() => G.typedValue(e, key, mode)) });
    for (const mode of ['stretch', 'lengthen', 'toarc']) for (const v of [3, -2, 7]) out.single.push({ n: name, key, mode, v, p: pts[0], r: safe(() => G.applyTyped(e, key, mode, v, pts[0])) });
  }
  const n = e.pts.length;
  out.grips[name + '#segs'] = safe(() => [...Array(n).keys()].map((i) => ({ i, arc: G.isArcSeg(e, i), mid: G.segMiddle(e, i), rad: G.segRadius(e, i) })));
}
out.bt = [];
for (const [a, b, p] of [[{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 5, y: 3 }], [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 5, y: -3 }], [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 15, y: 0 }], [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 0, y: 0 }], [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 5, y: 0 }], [{ x: 1, y: 1 }, { x: 1, y: 1 }, { x: 5, y: 5 }], [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 5, y: 1e-9 }]]) out.bt.push({ a, b, p, r: norm(G.bulgeThrough(a, b, p)) });
out.lengthen = [];
for (const [name, e] of Object.entries(polys)) for (const i of [0, e.pts.length - 1]) for (const how of [{ by: 2 }, { by: -3 }, { by: -100 }, { to: { x: 20, y: 1 } }, { to: { x: -5, y: -5 } }]) out.lengthen.push({ n: name, i, how, r: safe(() => G.lengthenEnd(e, i, how)) });
console.log(JSON.stringify(out));

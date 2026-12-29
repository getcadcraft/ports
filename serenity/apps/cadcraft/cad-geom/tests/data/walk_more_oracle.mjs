// node walk_more_oracle.mjs > walk_more_oracle.json
// Runs app/walk.js (polyBands, polyWide, clockwise, vpLtScale, byLayerRuns) of CadCraft 0.17.0.
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const W = await import(A + '/walk.js');
const { Doc } = await import(A + '/doc.js');
const norm = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const P = (x, y, o = {}) => ({ x, y, ...o });
const poly = (pts, o = {}) => ({ type: 'poly', closed: false, pts, ...o });
const ents = {
  plain: poly([P(0, 0), P(10, 0), P(10, 5)]),
  global: poly([P(0, 0), P(10, 0), P(10, 5)], { w: 0.5 }),
  badw: poly([P(0, 0), P(10, 0)], { w: -1 }),
  nanw: poly([P(0, 0), P(10, 0)], { w: NaN }),
  seg: poly([P(0, 0, { sw: 1, ew: 0.2 }), P(10, 0, { sw: 0.2, ew: 1 }), P(10, 5), P(0, 5, { sw: 0 })]),
  closed: poly([P(0, 0), P(10, 0), P(10, 10), P(0, 10)], { closed: true, w: 1 }),
  tri: poly([P(0, 0), P(10, 0), P(5, 8)], { closed: true, w: 2 }),
  sharp: poly([P(0, 0), P(10, 0), P(0, 0.5)], { w: 1 }),
  uturn: poly([P(0, 0), P(10, 0), P(0, 0)], { w: 1 }),
  straight: poly([P(0, 0), P(5, 0), P(10, 0)], { w: 1 }),
  nearstraight: poly([P(0, 0), P(5, 0), P(10, 1e-8)], { w: 1 }),
  repeat: poly([P(0, 0), P(5, 0), P(5, 0), P(10, 0)], { w: 1 }),
  one: poly([P(0, 0)], { w: 1 }),
  none: poly([], { w: 1 }),
  two: poly([P(0, 0), P(0, 0)], { w: 1, closed: true }),
  arc: poly([P(0, 0, { b: 1 }), P(10, 0), P(10, 6)], { w: 0.4 }),
  arccw: poly([P(0, 0, { b: -0.5 }), P(10, 0), P(12, 5, { b: 0.3 })], { w: 0.4 }),
  arcseg: poly([P(0, 0, { b: 0.7, sw: 0.1, ew: 1 }), P(10, 0)]),
  circle: poly([P(0, 0, { b: 1 }), P(10, 0, { b: 1 })], { closed: true, w: 1 }),
  hostile: poly([P(-1e300, 0), P(10, 0, { sw: 1 }), P(1e300, 1e300)], { w: 1 }),
  mixed: poly([P(0, 0, { sw: 1, ew: 1 }), P(10, 0), P(20, 0, { sw: 2, ew: 2 }), P(30, 5)]),
};
const dashes = {
  none: null,
  d1: { pattern: [4, -2], scale: 1, each: false },
  d1e: { pattern: [4, -2], scale: 1, each: true },
  d2: { pattern: [6, -2, 0, -2], scale: 0.5, each: false, at: new Set([1, 2]) },
  d3: { pattern: [20, -10], scale: 1, each: false },
  fine: { pattern: [0.0001, -0.0001], scale: 1, each: false },
  zero: { pattern: [0, 0], scale: 1, each: false },
  badscale: { pattern: [4, -2], scale: 0, each: false },
  empty: { pattern: [], scale: 1, each: false },
  marks: { pattern: [3, -1, 0.5, -1], scale: 1, each: true, at: new Set([0, 2]) },
};
const out = { wide: {}, bands: [], clockwise: [], lts: [], by: [] };
for (const [k, e] of Object.entries(ents)) out.wide[k] = W.polyWide(e);
for (const [ek, e] of Object.entries(ents)) for (const [dk, d] of Object.entries(dashes)) {
  const dash = d ? { ...d, marks: [] } : null;
  let r;
  try { r = W.polyBands(e, dash ? { pattern: dash.pattern, scale: dash.scale, each: dash.each, at: dash.at, marks: dash.marks } : null); } catch (err) { r = { error: String(err) }; }
  out.bands.push(norm({ e: ek, d: dk, r: r && !r.error ? { loops: r.loops, plain: r.plain, marks: dash ? dash.marks : [] } : r }));
}
out.ents = norm(ents);
const rings = [[0, 0, 1, 0, 1, 1, 0, 1, 0, 0], [0, 0, 0, 1, 1, 1, 1, 0, 0, 0], [], [0, 0], [0, 0, 1, 1], [0, 0, 1, 0, 1, 1], [3, 3, 3, 3, 3, 3, 3, 3], [0, 0, 5, 0, 5, 5, 0, 5], [1e9, 1e9, -1e9, 1e9, 0, 3e9]];
for (const r of rings) out.clockwise.push({ r, o: W.clockwise(r) });
// vpLtScale
const mk = (o) => { const d = new Doc(); d.load(o); return d; };
const base = (extra = {}) => ({ meta: { psltscale: 1 }, layers: [{ name: '0', linetype: 'Continuous' }, { name: 'D', linetype: 'DASHED' }], entities: [], ...extra });
const docs = {
  nopsl: mk({ ...base(), meta: {} }),
  psl0: mk({ ...base(), meta: { psltscale: 0 } }),
  empty: mk(base()),
  layerdash: mk(base({ entities: [{ type: 'line', layer: 'D', x1: 0, y1: 0, x2: 1, y2: 1 }] })),
  layercont: mk(base({ entities: [{ type: 'line', layer: '0', x1: 0, y1: 0, x2: 1, y2: 1 }] })),
  owndash: mk(base({ entities: [{ type: 'line', layer: '0', lt: 'CENTER', x1: 0, y1: 0, x2: 1, y2: 1 }] })),
  owncont: mk(base({ entities: [{ type: 'line', layer: 'D', lt: 'Continuous', x1: 0, y1: 0, x2: 1, y2: 1 }] })),
  inblock: mk(base({ blocks: [{ name: 'B', base: { x: 0, y: 0 }, entities: [{ type: 'line', layer: 'D', x1: 0, y1: 0, x2: 1, y2: 1 }] }] })),
  mydef: mk(base({ linetypes: [{ name: 'MINE', pattern: [1, -1] }], entities: [{ type: 'line', layer: '0', lt: 'MINE', x1: 0, y1: 0, x2: 1, y2: 1 }] })),
  mybad: mk(base({ linetypes: [{ name: 'MINE', pattern: [0, 0] }], entities: [{ type: 'line', layer: '0', lt: 'MINE', x1: 0, y1: 0, x2: 1, y2: 1 }] })),
};
out.ltdocs = {};
for (const [k, d] of Object.entries(docs)) {
  out.ltdocs[k] = [];
  const src = JSON.parse(JSON.stringify(k === 'x' ? {} : null));
  void src;
  for (const vp of [{ s: 0.5 }, { s: 2 }, { s: 1 }, { s: 3 }, { s: 0 }, { s: -1 }, {}, { s: 1.0000001 }, { s: 0.33333333 }, { s: 0.1, lov: { D: { lt: 'DASHED' } } }, { s: 0.1, lov: { D: { color: 3 } } }, { s: 0.1, lov: { D: { lt: 'Continuous' } } }, { s: 0.25, lov: 5 }, { s: 1e-9 }, { s: 123456789 }]) {
    out.ltdocs[k].push({ vp, r: W.vpLtScale(d, vp) });
  }
}
// byLayerRuns
const bd = mk({ meta: {}, layers: [{ name: '0', color: 1 }, { name: 'A', color: '#10a0ff' }, { name: 'B', color: 300 }, { name: 'C', color: 7.5 }, { name: 'H', color: '#GGGGGG' }, { name: 'N', color: 0 }, { name: 'Z', color: 255 }], entities: [] });
for (const [layer, parent, mt] of [['0', null, 'a\\C256;b\\C256;c'], ['0', 'A', 'x\\C256;'], ['A', null, '\\C256;'], ['B', null, '\\C256;t'], ['C', null, '\\C256;'], ['H', null, '\\C256;'], ['N', null, '\\C256;'], ['Z', null, '\\C256;'], ['Q', null, '\\C256;'], ['A', null, 'none'], ['0', '', '\\C256;'], ['0', 'Q', '\\C256;'], ['A', null, undefined]]) {
  const e = { type: 'mtext', layer, mt, x: 0, y: 0, h: 1 };
  const r = W.byLayerRuns(bd, e, parent);
  out.by.push({ layer, parent, mt: mt ?? null, r: r === e ? null : r.mt });
}
process.stdout.write(JSON.stringify(out));

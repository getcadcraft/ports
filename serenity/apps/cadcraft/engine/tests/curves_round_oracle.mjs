// Oracle for curves_round.rs (curves/round.js, CadCraft 0.17.0):
//   node curves_round_oracle.mjs <0.17.0 app dir> > data/curves_round_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const R = await import(path.join(APP, 'curves/round.js'));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
// a prism on an n-gon: rims tagged circle:1 (top) and circle:2 (bottom); caps one face, or a fan of triangles
function prism(n, r, h, { fan = false, tag = true, move = null, hole = 0, soft = false } = {}) {
  const verts = new Map(), faces = new Map(), edges = new Map();
  let vid = 1, fid = 1, eid = 1;
  const ring = (z, rr) => Array.from({ length: n }, (_, i) => { const a = (2 * Math.PI * i) / n; const id = vid++; verts.set(id, [rr * Math.cos(a), rr * Math.sin(a), z]); return id; });
  let bot = [], top = [], hb = [], ht = [];
  const half = hole ? 4 * r : 0;
  if (hole) { hb = ring(0, hole); ht = ring(h, hole); } else { bot = ring(0, r); top = ring(h, r); }
  const addE = (a, b, curve) => edges.set(eid++, { a, b, ...(curve ? { curve } : {}), ...(soft ? { soft: true } : {}) });
  const sidesOf = (lo, hi, flip, t1, t2) => { for (let i = 0; i < n; i++) { const j = (i + 1) % n; faces.set(fid++, { loops: [flip ? [lo[j], lo[i], hi[i], hi[j]] : [lo[i], lo[j], hi[j], hi[i]]] }); } };
  if (hole) sidesOf(hb, ht, true); else sidesOf(bot, top, false);
  const cap = (ids, rev) => {
    if (fan) for (let i = 1; i + 1 < n; i++) faces.set(fid++, { loops: [rev ? [ids[0], ids[i + 1], ids[i]] : [ids[0], ids[i], ids[i + 1]]] });
    else faces.set(fid++, { loops: [rev ? [...ids].reverse() : ids] });
  };
  if (!hole) { cap(top, false); cap(bot, true); }
  else {   // a square plate with a round hole: the cap's outer loop is a 4-gon around, the hole runs the other way
    const sq = (z) => [[-half, -half], [half, -half], [half, half], [-half, half]].map(([x, y]) => { const id = vid++; verts.set(id, [x, y, z]); return id; });
    const st = sq(h), sb = sq(0);
    faces.set(fid++, { loops: [st, [...ht].reverse()] });
    faces.set(fid++, { loops: [[...sb].reverse(), hb] });
    for (let i = 0; i < 4; i++) { const j = (i + 1) % 4; faces.set(fid++, { loops: [[sb[i], sb[j], st[j], st[i]]] }); }
  }
  for (let i = 0; i < n; i++) { const j = (i + 1) % n; if (!hole) { addE(top[i], top[j], tag ? 'circle:1' : null); addE(bot[i], bot[j], tag ? 'circle:2' : null); } if (hole) { addE(ht[i], ht[j], tag ? 'circle:3' : null); addE(hb[i], hb[j], tag ? 'circle:4' : null); } }
  if (move) verts.set(move[0], move[1]);
  return { verts, faces, edges };
}
const cube = () => {
  const verts = new Map([[1, [0, 0, 0]], [2, [1, 0, 0]], [3, [1, 1, 0]], [4, [0, 1, 0]], [5, [0, 0, 1]], [6, [1, 0, 1]], [7, [1, 1, 1]], [8, [0, 1, 1]]]);
  const faces = new Map([[1, { loops: [[1, 4, 3, 2]] }], [2, { loops: [[5, 6, 7, 8]] }], [3, { loops: [[1, 2, 6, 5]] }], [4, { loops: [[2, 3, 7, 6]] }], [5, { loops: [[3, 4, 8, 7]] }], [6, { loops: [[4, 1, 5, 8]] }]]);
  return { verts, faces, edges: new Map() };
};
const ser = (d) => ({ verts: [...d.verts], faces: [...d.faces], edges: [...d.edges], ...(d.exactCut ? { exactCut: d.exactCut } : {}) });
const tris = (d) => { const out = []; for (const f of d.faces.values()) { const l = f.loops[0]; for (let i = 1; i + 1 < l.length; i++) out.push([d.verts.get(l[0]), d.verts.get(l[i]), d.verts.get(l[i + 1])]); } return out; };
const sumTris = (ts) => { let s = 0; for (const t of ts) for (const p of t) for (const x of p) s += x; return { n: ts.length, sum: s, first: ts.slice(0, 2), last: ts.slice(-2) }; };
const cases = [];
const add = (name, d) => {
  const cut = d.exactCut;
  const ex = R.exactSolid(d);
  const c = { name, def: ser(d), exact: fix(ex), sig: R.shapeSig(d), planar: R.isPlanar(d) };
  if (ex?.circles?.length) {
    c.rims = ex.circles.map((q) => fix(R.findRim(d.verts, q)));
    c.refined = [1, 2].map((lv) => fix(sumTris(R.refineRound(tris(d), ex.circles, lv))));
  }
  cases.push(c);
};
add('cyl12', prism(12, 0.05, 0.1));
add('cyl8-fan', prism(8, 0.03, 0.2, { fan: true }));
add('cyl32', prism(32, 0.5, 1));
add('hole16', prism(16, 0.006, 0.01, { hole: 0.006 }));
add('hole16-untagged', prism(16, 0.006, 0.01, { hole: 0.006, tag: false }));
add('moved', prism(12, 0.05, 0.1, { move: [3, [0.06, 0.01, 0]] }));
add('untagged', prism(12, 0.05, 0.1, { tag: false }));
add('soft', prism(12, 0.05, 0.1, { soft: true }));
add('tiny', prism(12, 1e-6, 1e-5));
add('cube', cube());
const cutShape = prism(12, 0.05, 0.1, { tag: false });
cutShape.exactCut = { v: 0.000785, sig: R.shapeSig(cutShape) };
add('exact-cut', cutShape);
const stale = prism(12, 0.05, 0.1, { tag: false });
stale.exactCut = { v: 0.000785, sig: 'x:y:z' };
add('stale-cut', stale);
console.log(JSON.stringify(cases));

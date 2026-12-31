// MC_APP=<modelcraft-0.17.0>/app node o_gridbin_dividers.mjs <out.json>
// grid-bin-solid.js (0.17.0): the divider shares of a drawn layout (layoutRects with shares, dividerCentres, cellSpans, moveDivider, lineHidden, equalDividers,
// joinCells / splitCell / resizeLayout carrying the shares), drawerFit and drawerMargins. Layouts are {cols, rows, cells, xs?, ys?}; a value JSON cannot hold is
// the string "NaN" / "Infinity" / "-Infinity" in the data.
import fs from 'node:fs';
import path from 'node:path';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const G = await import(path.resolve(A + 'grid-bin-solid.js'));
const fix = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v, (k, x) => (typeof x === 'number' && !isFinite(x) ? String(x) : x)));
const T = (f) => { try { return fix(f()); } catch (e) { return { error: e.code || 'type', msg: e.code ? e.message : '' }; } };
const even = G.evenLayout(4, 3), big = G.evenLayout(6, 5);
const joined = G.joinCells(G.evenLayout(4, 3), [0, 0], [1, 1]);
const layouts = {
  even4x3: even, joined,
  xs: { ...even, xs: [0.2, 0.5, 0.9] },
  ys: { ...even, ys: [0.3, 0.6] },
  both: { ...joined, xs: [0.1, 0.4, 0.8], ys: [0.5, 0.75] },
  big: { ...big, xs: [0.1, 0.2, 0.3, 0.4, 0.5], ys: [0.2, 0.4, 0.6, 0.8] },
  tight: { ...even, xs: [0.01, 0.02, 0.03] },
  one: G.evenLayout(1, 1), two: G.evenLayout(2, 1),
  badLength: { ...even, xs: [0.2, 0.5] }, notRising: { ...even, xs: [0.5, 0.4, 0.9] }, outside: { ...even, ys: [0, 0.5] }, one1: { ...even, ys: [0.5, 1] },
  notList: { ...even, xs: 'a' }, junk: { ...even, xs: [0.1, 'x', 0.9] }, nulls: { ...even, xs: null, ys: null },
};
const out = { layouts: fix(layouts) };
out.rects = Object.entries(layouts).map(([k, l]) => [k, T(() => G.layoutRects(l))]);
out.centres = [[undefined, 4, 160, 1.2], [[0.2, 0.5, 0.9], 4, 160, 1.2], [undefined, 1, 100, 1.2], [undefined, 12, 300, 1.6], [[0.5], 2, 83.5, 1.2], [undefined, 3, 10, 5]].map(([l, n, span, div]) => ({ l: fix(l ?? null), n, span, div, c: fix(G.dividerCentres(l, n, span, div)), s: fix(G.cellSpans(l, n, span, div)) }));
const mv = [];
for (const [k, l] of Object.entries({ even4x3: layouts.even4x3, xs: layouts.xs, ys: layouts.ys, both: layouts.both, big: layouts.big, tight: layouts.tight, one: layouts.one, two: layouts.two })) {
  for (const axis of ['x', 'y']) {
    const n = axis === 'y' ? l.rows : l.cols;
    for (const i of [-1, 0, 1, n - 3, n - 2, n - 1, n]) {
      for (const pos of [-50, 0, 20, 55, 83.3, 120, 400, NaN, Infinity]) {
        const r = T(() => G.moveDivider(l, axis, i, pos, 160, 1.2, 10));
        mv.push({ layout: k, axis, i, pos: fix(pos), r: { layout: r.layout ? { xs: r.layout.xs ?? null, ys: r.layout.ys ?? null } : null, pos: r.pos, limit: r.limit } });
      }
    }
  }
}
// a span too small for any room, and a wide minimum
for (const [k, l] of [['even4x3', layouts.even4x3], ['xs', layouts.xs]]) for (const [span, div, min] of [[20, 1.2, 10], [160, 1.2, 70], [160, 1.2, 0]]) for (const pos of [5, 80]) mv.push({ layout: k, axis: 'x', i: 1, pos, span, div, min, r: (() => { const r = G.moveDivider(l, 'x', 1, pos, span, div, min); return { layout: { xs: r.layout.xs ?? null, ys: r.layout.ys ?? null }, pos: fix(r.pos), limit: r.limit }; })() });
out.moves = mv;
out.hidden = [];
for (const k of ['even4x3', 'joined', 'both']) for (const axis of ['x', 'y']) for (let i = -1; i <= 4; i++) out.hidden.push({ layout: k, axis, i, r: T(() => G.lineHidden(layouts[k], axis, i)) });
out.equal = ['xs', 'both', 'even4x3'].map((k) => [k, fix(G.equalDividers(layouts[k]))]);
const sh = (l) => ({ xs: l.xs ?? null, ys: l.ys ?? null });
out.edits = [];
for (const k of ['xs', 'ys', 'both', 'joined', 'big', 'badLength']) {
  const l = layouts[k];
  out.edits.push({ layout: k, op: 'join', a: [0, 0], b: [2, 1], r: T(() => G.joinCells(l, [0, 0], [2, 1])) });
  out.edits.push({ layout: k, op: 'split', at: [0, 0], r: T(() => G.splitCell(l, [0, 0])) });
  for (const [c, r] of [[4, 3], [5, 3], [7, 3], [4, 5], [3, 2], [2, 1], [1, 1], [12, 12], [0, 3], [13, 3]]) out.edits.push({ layout: k, op: 'resize', c, r, r2: T(() => G.resizeLayout(l, c, r)) });
}
out.fit = [];
for (const [w, d, u, lim] of [[300, 500, undefined, undefined], [0, 0], [41.9, 42], [42, 84.0001], [600, 700], [1200, 1200], [NaN, 100], [-5, 100], [Infinity, 100], [Number.MAX_VALUE, 42], ['x', 100], [504, 504], [505, 1009], [300, 300, 7, 12], [300, 300, 42, 3], [300, 100, 25, 4]]) {
  const r = T(() => (u === undefined ? G.drawerFit(w, d) : G.drawerFit(w, d, u, lim)));
  out.fit.push({ w: fix(w), d: fix(d), u: u ?? null, lim: lim ?? null, r });
  if (!r.error) for (const side of ['share', 'one', undefined, 'other']) out.fit.push({ margins: true, of: fix(w) + '/' + fix(d), side: side ?? null, r: T(() => (side === undefined ? G.drawerMargins(u === undefined ? G.drawerFit(w, d) : G.drawerFit(w, d, u, lim)) : G.drawerMargins(u === undefined ? G.drawerFit(w, d) : G.drawerFit(w, d, u, lim), side))) });
}
fs.writeFileSync(process.argv[2], JSON.stringify(out));

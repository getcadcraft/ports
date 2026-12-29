// The Node oracle for weld-joints.js and weld-sheets.js (0.17.0): joints, stretches, spans, spots, seams, projection welds,
// openings, studs, picked stretches, the plain topology of every bead, and the sheets' overlaps and shaped ends. Writes
// tests/data/weld_joints_oracle.json, which tests/weld_joints_oracle.rs reads.
//   node tests/weld_joints_oracle.mjs /path/to/js-apps/partcraft-0.17.0/app > tests/data/weld_joints_oracle.json
const appArg = process.argv[2];
if (!appArg) { console.error('usage: node weld_joints_oracle.mjs <app dir>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const W = await import(new URL('weld-joints.js', appDir).href);
const WS = await import(new URL('weld-sheets.js', appDir).href);

W.useShapes((profile, frame, z0, z1) => ({ outer: profile.outer, holes: profile.holes, frame, z0, z1 }));

// ------------------------------------------------------------ bodies
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const mul = (a, s) => [a[0] * s, a[1] * s, a[2] * s];
function box(id, lo, hi) {
  const [x0, y0, z0] = lo, [x1, y1, z1] = hi;
  const P = (x, y, z) => [x, y, z];
  const quad = (name, n, o, a, b, c, d) => {
    const u = sub(b, a), v = sub(c, a), k = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    const flip = k[0] * n[0] + k[1] * n[1] + k[2] * n[2] < 0;   // wound outward, as every mesh of the kernel is
    return { name, n, o, flat: true, tris: flip ? [[a, c, b], [a, d, c]] : [[a, b, c], [a, c, d]], edges: [[a, b], [b, c], [c, d], [d, a]] };
  };
  const faces = [
    quad('xmin', [-1, 0, 0], P(x0, y0, z0), P(x0, y0, z0), P(x0, y1, z0), P(x0, y1, z1), P(x0, y0, z1)),
    quad('xmax', [1, 0, 0], P(x1, y0, z0), P(x1, y0, z0), P(x1, y1, z0), P(x1, y1, z1), P(x1, y0, z1)),
    quad('ymin', [0, -1, 0], P(x0, y0, z0), P(x0, y0, z0), P(x1, y0, z0), P(x1, y0, z1), P(x0, y0, z1)),
    quad('ymax', [0, 1, 0], P(x0, y1, z0), P(x0, y1, z0), P(x1, y1, z0), P(x1, y1, z1), P(x0, y1, z1)),
    quad('zmin', [0, 0, -1], P(x0, y0, z0), P(x0, y0, z0), P(x1, y0, z0), P(x1, y1, z0), P(x0, y1, z0)),
    quad('zmax', [0, 0, 1], P(x0, y0, z1), P(x0, y0, z1), P(x1, y0, z1), P(x1, y1, z1), P(x0, y1, z1)),
  ];
  return { id, tris: faces.flatMap((f) => f.tris), faces };
}
// a cylinder (axis +z from o, length L): its side as a round face; wound outward (out) or inward
function side(o, r, L, N, outward) {
  const ring = (z) => Array.from({ length: N }, (_, i) => [o[0] + r * Math.cos(2 * Math.PI * i / N), o[1] + r * Math.sin(2 * Math.PI * i / N), o[2] + z]);
  const a = ring(0), b = ring(L), tris = [];
  for (let i = 0; i < N; i++) {
    const j = (i + 1) % N;
    tris.push(outward ? [a[i], a[j], b[j]] : [a[i], b[j], a[j]], outward ? [a[i], b[j], b[i]] : [a[i], b[i], b[j]]);
  }
  return tris;
}
function roundFace(name, o, r, L, N, out) {
  const m = [o[0] + r, o[1], o[2] + L / 2];
  return { name, flat: false, n: [1, 0, 0], o: m, tris: side(o, r, L, N, out), edges: [], round: { o, d: [0, 0, 1], r, out, circles: [o, add(o, [0, 0, L])], lines: [], mid: m, area: 2 * Math.PI * r * L, plain: true } };
}
function cyl(id, o, r, L, N = 24) {
  const f = roundFace('side', o, r, L, N, true);
  return { id, tris: f.tris, faces: [f] };
}
function tube(id, o, rIn, rOut, L, N = 24) {
  const a = roundFace('inner', o, rIn, L, N, false), b = roundFace('outer', o, rOut, L, N, true);
  return { id, tris: [...a.tris, ...b.tris], faces: [a, b] };
}
function ball(id, c, r, inward = false, N = 12) {
  const pt = (i, j) => { const th = Math.PI * j / (N / 2), ph = 2 * Math.PI * i / N; return [c[0] + r * Math.sin(th) * Math.cos(ph), c[1] + r * Math.sin(th) * Math.sin(ph), c[2] + r * Math.cos(th)]; };
  const tris = [];
  for (let i = 0; i < N; i++) for (let j = 0; j < N / 2; j++) {
    const a = pt(i, j), b = pt(i + 1, j), cc = pt(i + 1, j + 1), d = pt(i, j + 1);
    const t1 = [a, b, cc], t2 = [a, cc, d];
    for (const t of [t1, t2]) tris.push(inward ? t : [t[0], t[2], t[1]]);
  }
  const f = { name: 'ball', flat: false, n: [0, 0, 1], o: add(c, [0, 0, r]), tris: tris.filter((t) => { const u = sub(t[1], t[0]), v = sub(t[2], t[0]); return Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) > 1e-9; }), edges: [], ball: { c, r } };
  return { id, tris: f.tris, faces: [f] };
}
// a plate with a hole: the face `zmin` of the upper plate carries the outline (rectangle + circle as two half arcs)
function withHole(b, name, c, r) {
  const F = b.faces.find((f) => f.name === name);
  const lines = F.edges.map(([a, bb]) => ({ type: 'line', a, b: bb }));
  const a0 = [c[0] + r, c[1], c[2]], a1 = [c[0] - r, c[1], c[2]];
  F.curves = [...lines, { type: 'arc', a: a0, b: a1, c, r, sweep: Math.PI }, { type: 'arc', a: a1, b: a0, c, r, sweep: Math.PI }];
  return b;
}
function withSlot(b, name, c, len, r) {
  const F = b.faces.find((f) => f.name === name);
  const h = (len - 2 * r) / 2;
  const A = [c[0] - h, c[1], c[2]], B = [c[0] + h, c[1], c[2]];
  const lines = F.edges.map(([a, bb]) => ({ type: 'line', a, b: bb }));
  F.curves = [...lines,
    { type: 'line', a: [B[0], B[1] - r, c[2]], b: [A[0], A[1] - r, c[2]] }, { type: 'arc', a: [A[0], A[1] - r, c[2]], b: [A[0], A[1] + r, c[2]], c: A, r, sweep: Math.PI },
    { type: 'line', a: [A[0], A[1] + r, c[2]], b: [B[0], B[1] + r, c[2]] }, { type: 'arc', a: [B[0], B[1] + r, c[2]], b: [B[0], B[1] - r, c[2]], c: B, r, sweep: Math.PI }];
  return b;
}
// plain data as saved: numbers to 1e-6 (the Rust test reads the same numbers), the body's triangles are its faces' together
const fix = (b) => { const c = JSON.parse(JSON.stringify(b, (k, v) => (typeof v === 'number' ? Math.round(v * 1e6) / 1e6 : v))); c.tris = c.faces.flatMap((f) => f.tris); return c; };
const saved = (b) => ({ id: b.id, faces: b.faces });

// ------------------------------------------------------------ summaries
const R = (v) => v;
function sSum(s) {
  const o = { kind: s.kind, q: s.q, e: s.e, t0: s.t0, t1: s.t1 };
  if (s.kind === 'fillet') Object.assign(o, { u: s.u, v: s.v, du: s.du, dv: s.dv });
  else if (s.kind === 'edge') Object.assign(o, { n: s.n, m: s.m, gap: s.gap });
  else if (s.kind === 'lap') Object.assign(o, { n: s.n, inward: s.inward, gap: s.gap, fa: s.Fa?.name ?? null, fb: s.Fb?.name ?? null, place: s.place ?? null, round: s.round ?? null });
  else if (s.kind === 'flarebevel') Object.assign(o, { n: s.n, side: s.side, r: s.r, gap: s.gap, fill: s.fill, cut: s.cut, top: s.top });
  else Object.assign(o, { u: s.u, side: s.side, r1: s.r1, r2: s.r2, gap: s.gap, fill: s.fill, cut: s.cut });
  return o;
}
const jSum = (J) => ({ key: J.key, kind: J.kind, round: !!J.round, bodies: J.bodies, faces: J.faces, pair: J.pair ?? null, length: J.length, stretches: J.stretches.map(sSum) });
const wSum = (w) => ({ o: w.o, x: w.x, n: w.n, h: w.h, at: w.at, key: w.key, gap: w.gap ?? null, ends: w.ends ? { lo: { body: w.ends.lo.body.id, face: w.ends.lo.face?.name ?? null, depth: w.ends.lo.depth }, hi: { body: w.ends.hi.body.id, face: w.ends.hi.face?.name ?? null, depth: w.ends.hi.depth } } : null });
const names = (kind, i) => `${kind}:${i}`;
function topoSum(t) {
  if (!t) return null;
  const sum = (a) => a.reduce((s, v) => [s[0] + v[0], s[1] + v[1], s[2] + v[2]], [0, 0, 0]);
  return { nv: t.vertices.length, ne: t.edges.length, nf: t.faces.length, vsum: sum(t.vertices), v0: t.vertices[0], vl: t.vertices[t.vertices.length - 1], f0: t.faces[0], fl: t.faces[t.faces.length - 1], e0: t.edges[0], el: t.edges[t.edges.length - 1], names: t.faces.map((f) => f.name).slice(0, 3).concat(t.faces.slice(-3).map((f) => f.name)), box: t.box };
}
const topoOrSpec = (x) => (x && x.vertices ? { topo: topoSum(x) } : x);

// ------------------------------------------------------------ the flow of a joints case
function joints(name, bodies, opts, flow) {
  const b = bodies.map(fix);
  const covers = flow.covers ? flow.covers.map((i) => b[i]) : undefined;
  const res = W.findJoints(b, { ...opts, ...(covers ? { covers } : {}) });
  const out = { joints: res.joints.map(jSum), capped: res.capped };
  const byId = new Map(b.map((x) => [x.id, x]));
  const cov = covers || b;
  const pairs = W.pairSides(res.joints, b);
  out.pairs = [...pairs.entries()];
  const beads = [];
  for (const J of res.joints) for (const s of J.stretches) {
    const L = s.t1 - s.t0;
    if (s.kind === 'fillet') for (const passes of [1, 3]) for (let p = 1; p <= passes; p++) beads.push(W.beadTopo(s, 0, L, { leg: 4, width: 6, height: 2 }, names, p, passes));
    else if (s.kind === 'edge') beads.push(W.beadTopo(s, L * 0.1, L * 0.9, { leg: 4, width: 6, height: 2 }, names));
    else if (s.kind === 'flarebevel' || s.kind === 'flarev') beads.push(W.flareTopo(s, 0, L, names), W.flareTopo(s, L * 0.25, L * 0.75, names));
  }
  out.beads = beads;
  const ovl = W.overlaps(res.joints);
  out.overlaps = ovl.map((o) => ({ key: o.key, bodies: o.bodies, faces: o.faces, round: o.round, joints: o.joints.map((j) => j.key) }));
  const spots = [], seams = [];
  const placedSpots = [], placedSeams = [];
  for (const J of res.joints) {
    if (J.kind !== 'lap') continue;
    if (!J.round) for (const [by, extra] of [['pitch', { pitch: 6 }], ['count', { count: 3 }]]) {
      const r = W.placeSpots(J, byId, { diameter: 3, inset: 2, by, ...extra }, { covers: cov, placed: placedSpots, most: 500 });
      spots.push({ key: J.key, by, ...r, topo: r.spots.length ? W.spotTopo(r.spots[0], 3, names) : null });
    }
    for (const sh of [{ show: 'through', into: 50 }, { show: 'nugget', into: 40 }]) {
      const r = W.seamSpans(J, byId, { width: 3, inset: 2 }, { covers: cov, placed: placedSeams, most: 500 });
      seams.push({ key: J.key, show: sh.show, off: r.off, blocked: r.blocked, crowded: r.crowded, deep: r.deep, capped: r.capped,
        runs: r.runs.map((x) => ({ s: x.s ? sSum(x.s) : null, round: x.round ?? null, from: x.from, to: x.to, ta: x.ta, tb: x.tb, gap: x.gap, ua: x.ua, ub: x.ub, th0: x.th0, span: x.span })),
        topos: r.runs.map((x) => W.seamTopo(x, { width: 3, inset: 2, ...sh }, names)) });
    }
  }
  out.spots = spots; out.seams = seams;
  if (flow.points) {
    const frame = { x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] };
    const proj = [];
    for (const size of [{ shape: 'round', diameter: 4, ringWidth: 1, length: 0, width: 0, turn: 0, into: 60 }, { shape: 'ring', diameter: 6, ringWidth: 1.5, length: 0, width: 0, turn: 0, into: 100 }, { shape: 'oval', diameter: 0, ringWidth: 0, length: 8, width: 3, turn: 30, into: 50 }]) {
      const r = W.placeProjections(flow.points, ovl, byId, size, { frame, gap: opts.gap ?? 0.5, covers: cov, placed: [], most: 500 });
      proj.push({ size: size.shape, welds: r.welds.map(wSum), off: r.off, bent: r.bent, crowded: r.crowded, blocked: r.blocked, deep: r.deep, capped: r.capped, topos: r.welds.map((w) => topoOrSpec(W.projectionTopo(w, size, names))) });
    }
    out.proj = proj;
  }
  if (flow.sheet) {
    const skip = new Set(flow.noSkip ? [] : ovl.map((o) => o.key));
    const so = WS.sheetOverlaps(b, { gap: opts.gap ?? 0.5, skip, most: 200 });
    out.sheetOverlaps = so.map((o) => ({ key: o.key, bodies: o.bodies, faces: o.faces }));
    const frame = { x: [1, 0, 0], y: [0, 1, 0], n: flow.way || [0, 0, 1] };
    const proj = [];
    for (const size of [{ shape: 'round', diameter: 4, ringWidth: 1, length: 0, width: 0, turn: 0, into: 60 }, { shape: 'ring', diameter: 6, ringWidth: 1.5, length: 0, width: 0, turn: 0, into: 100 }, { shape: 'oval', diameter: 0, ringWidth: 0, length: 8, width: 3, turn: 30, into: 50 }]) {
      const r = W.placeProjections(flow.sheetPoints || flow.points, so, byId, size, { frame, gap: opts.gap ?? 0.5, covers: cov, placed: [], most: 500 });
      proj.push({ size: size.shape, welds: r.welds.map(wSum), off: r.off, bent: r.bent, crowded: r.crowded, blocked: r.blocked, deep: r.deep, capped: r.capped, topos: r.welds.map((w) => topoOrSpec(W.projectionTopo(w, size, names))) });
    }
    out.sheetProj = proj;
    // footOn on the first sample of each face
    out.feet = b.flatMap((x) => x.faces.map((F) => { const t = F.tris[0]; const c = mul(add(add(t[0], t[1]), t[2]), 1 / 3); const f = WS.footOn(F, add(c, [0.3, 0.2, 0.1])); return { body: x.id, face: F.name, p: f.p, n: f.n }; }));
  }
  if (flow.picks) out.picks = flow.picks.map(([p0, p1]) => { const r = W.pickedStretches(b, p0, p1, { gap: opts.gap ?? 0.5, leg: opts.leg ?? 4 }); return r ? { kind: r.kind, bodies: r.bodies, stretches: r.stretches.map(sSum) } : null; });
  if (flow.openings) {
    const r = W.findOpenings(b, { gap: opts.gap ?? 0.5, covers: cov });
    out.openings = { capped: r.capped, list: r.list, topos: r.list.map((o) => [W.openingTopo(o, 0, names), W.openingTopo(o, 1, names)]) };
  }
  if (flow.studs) {
    const r = W.studPlaces(b, flow.studs, { diameter: 4, length: 8 });
    out.studs = { ...r, topos: r.at.map((s) => W.studTopo(s, 4, 8, names)) };
  }
  return { name, bodies: b.map(saved), opts, flow, expected: out };
}

const cases = [];
// 1: a T joint with a 0.3 mm gap, a butt joint, picked lines
const base = box('base', [0, 0, 0], [60, 40, 3]);
const web = box('web', [10, 19, 3.3], [50, 21, 30]);
cases.push(joints('tee_gap', [base, web], { gap: 0.5, leg: 4 }, { picks: [[[10, 19, 3.3], [50, 19, 3.3]], [[10, 21, 3.3], [50, 21, 3.3]], [[5, 5, 3], [55, 5, 3]], [[0, 0, 0], [0, 0, 0.01]]] }));
const web2 = box('web', [10, 19, 3], [50, 21, 30]);
cases.push(joints('tee_two_sides', [base, web2], { gap: 0.5, leg: 5 }, { picks: [[[10, 19, 3], [50, 19, 3]]] }));
// a body in the way: a block lying across part of the joint
const block = box('block', [25, 10, 3], [30, 19, 12]);
cases.push(joints('tee_blocked', [base, web2, block], { gap: 0.5 }, { covers: [0, 1, 2] }));
cases.push(joints('tee_blocked_covers_off', [base, web2, block], { gap: 0.5 }, { covers: [0, 1] }));
// butt joints: coplanar plates edge to edge, with and without a gap
const pA = box('pa', [0, 0, 0], [30, 30, 3]), pB = box('pb', [30, 0, 0], [60, 30, 3]), pC = box('pc', [30.3, 0, 0], [60, 30, 3]);
cases.push(joints('butt', [pA, pB], { gap: 0.5, width: 6, height: 2 }, {}));
cases.push(joints('butt_gap', [pA, pC], { gap: 0.5, width: 6, height: 2 }, {}));
cases.push(joints('butt_gap_too_wide', [pA, box('pd', [31, 0, 0], [60, 30, 3])], { gap: 0.5 }, {}));
// a lap: a plate on a plate, with laps / spots / seams / projection welds, and the sheets' own overlaps
const lowP = box('low', [0, 0, 0], [60, 40, 2]), upP = box('up', [20, 10, 2], [80, 30, 4]);
cases.push(joints('lap', [lowP, upP], { gap: 0.5, laps: true }, { points: [[30, 20, 3], [40, 20, 3], [40.5, 20, 3], [58, 20, 3], [70, 20, 3], [-5, 5, 3]], sheet: true, noSkip: true, sheetPoints: [[30, 20, 3], [40, 20, 3], [58, 20, 3], [70, 20, 3]] }));
const upGap = box('up', [20, 10, 2.3], [80, 30, 4.3]);
cases.push(joints('lap_gap', [lowP, upGap], { gap: 0.5, laps: true }, { points: [[30, 20, 3], [45, 20, 3]] }));
const cross = box('cross', [38, 0, 4], [42, 40, 9]);
cases.push(joints('lap_cross', [lowP, upP, cross], { gap: 0.5, laps: true }, { points: [[30, 20, 3], [40, 20, 3], [50, 20, 3]] }));
// a lap that is the same without laps: nothing
cases.push(joints('lap_off', [lowP, upP], { gap: 0.5 }, {}));
// a plate with a hole over a plate (plug) and a slot (slot), studs on a plate
const lowO = box('low', [0, 0, 0], [60, 40, 2]);
const upH = withHole(box('up', [10, 10, 2], [50, 30, 4]), 'zmin', [30, 20, 2], 5);
cases.push(joints('plug', [lowO, upH], { gap: 0.5 }, { openings: true, studs: [{ id: 's1', p: [5, 5, 2] }, { id: 's2', p: [30, 20, 4] }, { id: 's3', p: [100, 0, 0] }, { id: 's4', p: [20, 20, 4] }] }));
const upS = withSlot(box('up', [10, 10, 2], [50, 30, 4]), 'zmin', [30, 20, 2], 20, 3);
cases.push(joints('slot', [lowO, upS, box('lid', [28, 18, 4], [32, 22, 9])], { gap: 0.5 }, { openings: true, studs: [{ id: 's1', p: [5, 5, 2] }, { id: 's2', p: [30, 20, 9] }] }));
// flares: a round bar on a plate (bevel), two bars side by side (V)
const slab = box('slab', [-20, -30, -4], [50, 30, 0]);
const barA = cyl('bar', [5, 0, 5], 5, 40, 32);   // axis +z from z=5? bars lie along z: rotate by building along x instead
// bars along z stand up from a plate: instead lay a plate against the bars' side, a "flat" face parallel to the axis
const wall = box('wall', [-20, -30, 0], [-5, 30, 60]);       // its xmax face is x = -5, parallel to the bar axis (z)
const bar1 = cyl('bar1', [0, 0, 5], 5, 40, 32);                // touches x = -5 when centered at x = 0
const bar2 = cyl('bar2', [10, 0, 5], 5, 40, 32);               // touches bar1 at x = 5
cases.push(joints('flare_bevel', [wall, bar1], { gap: 0.5, flares: true, fill: 4 }, {}));
cases.push(joints('flare_v', [bar1, bar2], { gap: 0.5, flares: true, fill: 3 }, {}));
cases.push(joints('flare_both_gap', [wall, bar1, cyl('bar3', [10.3, 0, 5], 5, 40, 32)], { gap: 0.5, flares: true, fill: 6 }, {}));
cases.push(joints('flare_blocked', [wall, bar1, box('cap', [-5, -2, 22], [0, 2, 28])], { gap: 0.5, flares: true, fill: 4 }, { covers: [0, 1, 2] }));
// round laps: a rod in a tube, a tube in a tube, with seam and projection welds on them
const rod = cyl('rod', [0, 0, 0], 5, 30, 32), tb = tube('tube', [0, 0, 0], 5.3, 7, 30, 32);
cases.push(joints('round_rod_tube', [rod, tb], { gap: 0.5, laps: true, round: true }, { points: [[5.2, 0, 10], [0, 5.2, 10], [-5.2, 0.1, 20], [3, 0, 10]], way: [1, 0, 0] }));
const tin = tube('tin', [0, 0, 0], 4, 5, 30, 32), tout = tube('tout', [0, 0, 0], 5.2, 6.5, 30, 32);
cases.push(joints('round_tubes', [tin, tout], { gap: 0.5, laps: true, round: true }, { points: [[5.1, 0, 10], [0, 5.1, 12], [-5.1, 0, 14]], sheet: true, noSkip: true, sheetPoints: [[5.1, 0, 10], [0, 5.1, 12], [-5.1, 0, 14]], way: [1, 0, 0] }));
const tshort = tube('tshort', [0, 0, 10], 5.2, 6.5, 12, 32);
cases.push(joints('round_short', [tin, tshort], { gap: 0.5, laps: true, round: true }, {}));
cases.push(joints('round_off', [tin, tout], { gap: 0.5, laps: true }, {}));
// curved sheets without lap edges: two spheres
const sIn = ball('sin', [0, 0, 0], 8), sOut = ball('sout', [0, 0, 0], 8.3, true);
cases.push(joints('balls', [sIn, sOut], { gap: 0.5, laps: true }, { sheet: true, sheetPoints: [[0, 0, 9], [3, 0, 8.2], [0, 0, -9], [30, 0, 0]] }));
// hostile: nothing, one body, a body with no flat faces, degenerate faces
cases.push(joints('empty', [], {}, {}));
cases.push(joints('single', [base], {}, {}));
const degenerate = box('deg', [0, 0, 0], [0, 0, 0]);
cases.push(joints('degenerate', [base, degenerate], { gap: 0.5, laps: true }, {}));
// many bodies: the cap of joints
const many = []; for (let i = 0; i < 8; i++) many.push(box('m' + i, [i * 10, 0, 0], [i * 10 + 10, 10, 3]));
cases.push(joints('row', many, { gap: 0.5, width: 5 }, {}));

// ------------------------------------------------------------ plain functions
const plain = {};
plain.tacks = []; for (const [L, size, pitch, most] of [[100, 10, 30, 500], [5, 10, 30, 500], [10.0005, 10, 3, 500], [1000, 2, 3, 4], [50, 10, 10, 500], [37.3, 7, 2, 500], [0, 5, 5, 500]]) plain.tacks.push({ args: [L, size, pitch, most], out: W.tackSpans(L, size, pitch, most) });
plain.stitch = []; for (const a of [[0, 100, 10, 30, 0, 0, 100, 500], [0, 100, 10, 30, 12, 0, 100, 500], [40, 100, 10, 30, 0, 0, 200, 500], [0, 8, 10, 30, 0, 0, 8, 500], [0, 0.04, 10, 30, 0, 0, 0.04, 500], [0, 500, 5, 5, 0, 0, 500, 7], [10, 60, 8, 20, 3, 0, 120, 500], [0, 100, 10, 30, -5, 0, 100, 500]]) plain.stitch.push({ args: a, out: W.stitchSpans(...a) });
plain.spots = []; for (const [L, o] of [[100, { diameter: 5, by: 'pitch', pitch: 20, ends: 0 }], [100, { diameter: 5, by: 'count', count: 4, ends: 10 }], [100, { diameter: 5, by: 'count', count: 1, ends: 0 }], [12, { diameter: 5, by: 'count', count: 9, ends: 0 }], [4, { diameter: 5, by: 'pitch', pitch: 5, ends: 0 }], [30, { diameter: 5, by: 'pitch', pitch: 2, ends: 1 }], [100, { diameter: 5, by: 'pitch', pitch: 20 }]]) plain.spots.push({ L, o, out: W.spotSpans(L, o, 500), few: W.spotSpans(L, o, 2) });
plain.keys = { jointKey: W.jointKey('fillet', 'a', 'f1', 'b', 'f2'), consts: [W.WELD_MAX_JOINTS, W.WELD_MAX_BEADS, W.WELD_MAX_FACES, W.WELD_MAX_BODIES, W.WELD_FLARE_MIN, W.WELD_SPOT_MAX_DEPTH, W.WELD_SEAM_MAX_LINES, W.WELD_STUD_LIMITS] };
plain.overlapKey = W.overlapKey({ bodies: ['a', 'b'], faces: ['x', 'y'] });
const wide = [0.1, 0.5, 3, 4.2, 10, 0]; // seam offsets are not exported: reached through seamSpans above
// results to 1e-11 (the Rust test compares to 1e-9)
console.log(JSON.stringify({ cases, plain }, (k, v) => (typeof v === 'number' && Number.isFinite(v) ? Math.round(v * 1e11) / 1e11 : v)));

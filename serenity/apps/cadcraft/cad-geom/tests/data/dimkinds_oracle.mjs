// node dimkinds_oracle.mjs > dimkinds_oracle.json
// Runs app/dimkinds.js (CadCraft 0.17.0): ordinateAxes, measureMore, moreUsable, buildMore, cuttable, applyExtras.
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const K = await import(A + '/dimkinds.js');
const { angularSweep, readable } = await import(A + '/dims.js');
const P = (x, y) => ({ x, y });
const out = {};
// inputs go to the JSON with their non-finite numbers as strings (a plain JSON.stringify writes null)
const S = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const sweepH = { angularSweep };
// --- ordinateAxes / measureMore
const ords = [
  { kind: 'ordinate', c: P(10, 20), p1: P(15, 30), loc: P(15, 40), axis: 'x', rot: 0 },
  { kind: 'ordinate', c: P(10, 20), p1: P(15, 30), loc: P(25, 30), axis: 'y', rot: 0 },
  { kind: 'ordinate', p1: P(-5, 3), loc: P(-5, -8), axis: 'x' },
  { kind: 'ordinate', c: P(1, 1), p1: P(5, 7), loc: P(9, 7), axis: 'y', rot: 0.5 },
  { kind: 'ordinate', c: P(1, 1), p1: P(5, 7), loc: P(5, 8), axis: 'x', rot: 0.5 },
  { kind: 'ordinate', c: P(0, 0), p1: P(5, 7), loc: P(5, 7), axis: 'x', rot: 2 },
  { kind: 'ordinate', c: P(0, 0), p1: P(5, 7), loc: P(5, 7.0000000001), axis: 'y', rot: -1 },
  { kind: 'ordinate', c: P(0, 0), p1: P(5, 7), loc: P(-30, 7.5), axis: 'x', rot: 3 },
];
const arcs = [
  { kind: 'arc', c: P(0, 0), p1: P(10, 0), p2: P(0, 10), loc: P(20, 20) },
  { kind: 'arc', c: P(0, 0), p1: P(10, 0), p2: P(0, 10), loc: P(-20, -20) },
  { kind: 'arc', c: P(0, 0), p1: P(10, 0), p2: P(0, 10), loc: P(5, 5) },
  { kind: 'arc', c: P(0, 0), p1: P(10, 0), p2: P(0, 10), loc: P(2, 2) },
  { kind: 'arc', c: P(1, 2), p1: P(11, 2), p2: P(1, -8), loc: P(9, -6) },
  { kind: 'arc', c: P(0, 0), p1: P(10, 0), p2: P(10, 0), loc: P(0, 12) },
  { kind: 'arc', c: P(0, 0), p1: P(10, 0), p2: P(0, 10), loc: P(0, 0) },
  { kind: 'arc', c: P(0, 0), p1: P(0, 0), p2: P(0, 10), loc: P(5, 5) },
  { kind: 'arc', c: P(0, 0), p1: P(10, 0), p2: P(0, 10), loc: P(10 * Math.SQRT1_2 + 1e-10, 10 * Math.SQRT1_2) },
  { kind: 'arc', c: P(0, 0), p1: P(10, 0), p2: P(0, 10), loc: P(10.0000000005, 0.0000001) },
];
const jogs = [
  { kind: 'jogged', c: P(0, 0), p1: P(10, 0), p2: P(0, 0), loc: P(5, 3) },
  { kind: 'jogged', c: P(0, 0), p1: P(10, 0), p2: P(-20, 0), loc: P(5, 3) },
  { kind: 'jogged', c: P(0, 0), p1: P(10, 0), p2: P(-20, 5), loc: P(-3, 3) },
  { kind: 'jogged', c: P(0, 0), p1: P(10, 0), p2: P(-20, -5), loc: P(-30, 3) },
  { kind: 'jogged', c: P(0, 0), p1: P(10, 0), p2: P(-20, -5), loc: P(100, 3) },
  { kind: 'jogged', c: P(3, 4), p1: P(3, 4), p2: P(0, 0), loc: P(5, 3) },
  { kind: 'jogged', c: P(3, 4), p1: P(9, 12), p2: P(-6, 7), loc: P(1, 1) },
  { kind: 'jogged', c: P(3, 4), p1: P(9, 12), p2: P(1, 1), loc: P(0, 0) },
];
const all = [...ords, ...arcs, ...jogs, { kind: 'linear' }, { kind: 'radius', c: P(0, 0), p1: P(1, 1) }, {}];
out.measure = all.map((e) => ({ e: S(e), r: K.measureMore(e, sweepH) }));
out.axes = ords.map((e) => ({ e: S(e), r: K.ordinateAxes(e) }));
// --- moreUsable
const U = [];
const base = { kind: 'ordinate', c: P(0, 0), p1: P(1, 2), loc: P(3, 4), rot: 0 };
U.push(base, { ...base, c: undefined }, { ...base, c: null }, { ...base, c: P(NaN, 1) }, { ...base, c: P('1', 1) }, { ...base, rot: Infinity }, { ...base, rot: null }, { ...base, rot: '1' }, { ...base, p1: null }, { ...base, loc: P(1) }, { ...base, p1: P(Infinity, 0) }, { ...base, rot: undefined }, { ...base, rot: NaN });
const ab = { kind: 'arc', c: P(0, 0), p1: P(1, 0), p2: P(0, 1), loc: P(2, 2) };
U.push(ab, { ...ab, p1: P(0, 0) }, { ...ab, p2: P(0, 1e-13) }, { ...ab, loc: P(0, 0) }, { ...ab, loc: P(1e-13, 0) }, { ...ab, p2: undefined }, { ...ab, c: P(0, NaN) });
const jb = { kind: 'jogged', c: P(0, 0), p1: P(1, 0), p2: P(5, 5), loc: P(2, 2) };
U.push(jb, { ...jb, p1: P(0, 0) }, { ...jb, p2: undefined }, { ...jb, loc: P(1, null) }, { ...jb, p1: P(0, 1e-13) }, { kind: 'linear', c: P(0, 0), p1: P(1, 1), p2: P(2, 2), loc: P(3, 3) }, {}, { kind: 'ordinate' });
out.usable = U.map((d) => ({ d: S(d), r: !!K.moreUsable(d) }));
// --- buildMore
const build = [];
const mkh = (extra = {}) => {
  const list = [];
  const h = { out: list, line: (a, b, role) => list.push({ k: 'line', a, b, role }), arrow: (at, ang, role) => list.push({ k: 'arrow', at, ang, role }),
    text: (at, ang, ha, va, s) => list.push({ k: 'text', at, ang, ha, va, s }), s: '12.5', tw: 14, txt: 2.5, asz: 2.5, exe: 1.25, exo: 0.625, gap: 0.625, angularSweep, readable, ...extra };
  return { h, list };
};
for (const e of all) for (const x of [{}, { asz: 0.1, tw: 30 }, { fxl: 3 }, { fxl: 0 }, { fxl: null, exo: 0, exe: 0 }]) {
  const { h, list } = mkh(x);
  K.buildMore(e, h);
  build.push({ e: S(e), x, r: list });
}
out.build = build;
// cuttable
const parts = () => [
  { type: 'line', role: 'ext1', x1: 0, y1: 0, x2: 0, y2: 5, layer: '0', color: 0 }, { type: 'line', role: 'ext2', x1: 10, y1: 0, x2: 10, y2: 5, layer: '0', color: 0 },
  { type: 'line', role: 'dim1', x1: 0, y1: 4, x2: 4, y2: 4, layer: '0', color: 0 }, { type: 'line', role: 'dim2', x1: 6, y1: 4, x2: 10, y2: 4, layer: '0', color: 0 },
  { type: 'hatch', role: 'arrow1' }, { type: 'arc', role: 'dim', cx: 5, cy: 0, r: 3, a0: 0.5, a1: 2.5, layer: '0', color: 0 }, { type: 'arc', role: 'other', cx: 0, cy: 0, r: 1, a0: 0, a1: 1 },
  { type: 'line', role: 'ext1', x1: 20, y1: 0, x2: 20, y2: 5 }, { type: 'text', role: 'text', x: 5, y: 4.5, h: 2.5, rot: 0, s: '10', ha: 'center', va: 'bottom', layer: '0', color: 0 },
];
out.cuttable = [parts(), [], [{ type: 'line' }, { type: 'arc', role: 'dim' }, { type: 'line', role: 'ext2' }]].map((p) => ({ p, r: K.cuttable(p).map((x) => p.indexOf(x)) }));
// applyExtras
const ex = [];
const run = (e, p = parts(), txt = 2.5) => { const o = JSON.parse(JSON.stringify(p)); K.applyExtras(e, o, { txt }); ex.push({ e: S(e), p: S(p), txt, r: o }); };
run({ kind: 'linear' });
run({ kind: 'linear', brk: { au: [], man: [] } });
run({ kind: 'linear', brk: { au: [[0, 0.25, 0.5]], man: [] } });
run({ kind: 'linear', brk: { au: [[0, 0.5, 0.25], [0, 0.4, 0.7]], man: [[2, 0, 0.5], [2, 0.5, 1]] } });
run({ kind: 'linear', brk: { au: [[1, -1, 2]], man: [[3, 0.2, 0.2], [4, 0, 1], [5, 0.2, 0.4], [5, 0.6, 0.9], [99, 0, 1]] } });
run({ kind: 'linear', brk: { au: [[5, 0.9, 0.95], [5, 0.1, 0.3]], man: [['0', 0, 1], [1.5, 0, 1], [-1, 0, 1], [0, NaN, 1], [0, 0, 'a'], null, 5, [0], [6, 0, 1], [7, 0.1, 0.2]] } });
run({ kind: 'linear', brk: { man: [[5, 0, 1e-10], [5, 0.3, 0.3000000001], [5, 0.3, 0.3000000001]] } });
run({ kind: 'linear', brk: { au: 'ab', man: { length: 3 } } });
run({ kind: 'linear', brk: true });
run({ kind: 'angular', brk: { au: [[5, 0.1, 0.2]] } }, [{ type: 'arc', role: 'dim', cx: 0, cy: 0, r: 5, a0: 5.5, a1: 1.0 }, { type: 'arc', role: 'dim', cx: 0, cy: 0, r: 5, a0: 1, a1: 1 }]);
run({ kind: 'angular', brk: { au: [[0, 0.1, 0.2], [1, 0.3, 0.4]] } }, [{ type: 'arc', role: 'dim', cx: 0, cy: 0, r: 5, a0: 5.5, a1: 1.0 }, { type: 'arc', role: 'dim', cx: 0, cy: 0, r: 5, a0: 1, a1: 1 }]);
// jog
for (const jogf of [0, 0.5, 1, 0.49, 0.999, -3, 7, '0.5', NaN, null]) run({ kind: 'linear', jogf });
run({ kind: 'aligned', jogf: 0.5, jogh: 4 });
run({ kind: 'aligned', jogf: 0.5, jogh: -4 });
run({ kind: 'aligned', jogf: 0.5, jogh: 0 });
run({ kind: 'radius', jogf: 0.5 });
run({ kind: 'linear', jogf: 0.5 }, [{ type: 'line', role: 'ext1', x1: 0, y1: 0, x2: 1, y2: 1 }]);
run({ kind: 'linear', jogf: 0.5 }, [{ type: 'line', role: 'dim1', x1: 10, y1: 4, x2: 0, y2: 4 }]);
run({ kind: 'linear', jogf: 0.3 }, [{ type: 'line', role: 'dim1', x1: 0, y1: 0, x2: 3, y2: 4 }, { type: 'line', role: 'dim2', x1: 9, y1: 12, x2: 6, y2: 8 }]);
run({ kind: 'linear', jogf: 0.5 }, [{ type: 'line', role: 'dim1', x1: 0, y1: 0, x2: 3, y2: 4 }, { type: 'line', role: 'dim2', x1: 9, y1: 12, x2: 6, y2: 8 }]);
run({ kind: 'linear', jogf: 0.5 }, [{ type: 'line', role: 'dim', x1: 0, y1: 0, x2: 0, y2: 0 }]);
run({ kind: 'linear', jogf: 0.5 }, [{ type: 'line', role: 'dim', x1: 0, y1: 0, x2: 10, y2: 0 }], 0);
// inspection
const withText = (t) => [{ type: 'line', role: 'dim', x1: 0, y1: 0, x2: 10, y2: 0 }, { type: 'text', role: 'text', h: 2.5, rot: 0, s: '10.5', ha: 'center', va: 'bottom', x: 5, y: 1, ...t }];
for (const shape of ['round', 'angular', 'none', undefined, 'other']) for (const t of [{}, { ha: 'left', va: 'top' }, { ha: 'right', rot: 0.7, va: 'middle' }]) {
  run({ kind: 'linear', insp: { shape, label: 'A1', rate: '50%' } }, withText(t));
}
run({ kind: 'linear', insp: { shape: 'round' } }, withText({}));
run({ kind: 'linear', insp: { shape: 'round', label: '  X  ', rate: 5 } }, withText({ s: 'W' }));
run({ kind: 'linear', insp: { shape: 'round', label: null, rate: ' ' } }, withText({}));
run({ kind: 'linear', insp: { shape: 'angular', label: 'ÄÖ', rate: '' } }, withText({ s: '' }));
run({ kind: 'linear', insp: [] }, withText({}));
run({ kind: 'linear', insp: 'x' }, withText({}));
run({ kind: 'linear', insp: { shape: 'round' } }, [{ type: 'line', role: 'dim', x1: 0, y1: 0, x2: 10, y2: 0 }]);
run({ kind: 'linear', insp: { shape: 'none', label: 'Q' } }, withText({ rot: 6.5 }));
run({ kind: 'linear', brk: { au: [[0, 0.2, 0.4]] }, jogf: 0.5, insp: { shape: 'round', label: 'Z' } });
out.extras = ex;
process.stdout.write(JSON.stringify(out));

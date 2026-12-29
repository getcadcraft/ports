// Oracle for dims.rs wired to dimkinds.rs (dims.js 0.17.0: measure and geometry of ordinate / arc dimensions and of the extras):
//   node dims_kinds_wired_oracle.mjs <0.17.0 app dir> > data/dims_kinds_wired_oracle.json
const APP = process.argv[2];
const D = await import(APP + '/dims.js');
const P = (x, y) => ({ x, y });
const base = { type: 'dim', text: '', layer: '0' };
const cases = [
  { ...base, kind: 'ordinate', c: P(0, 0), p1: P(10, 5), loc: P(12, 20), axis: 'x', rot: 0 },
  { ...base, kind: 'ordinate', c: P(1, 2), p1: P(10, 5), loc: P(30, 8), axis: 'y', rot: 0.5 },
  { ...base, kind: 'ordinate', c: P(0, 0), p1: P(10, 5), loc: P(10, 5.0000001), axis: 'x' },
  { ...base, kind: 'ordinate', p1: P(-4, 7), loc: P(-9, -3), axis: 'y', text: 'X=<>' },
  { ...base, kind: 'arc', c: P(0, 0), p1: P(10, 0), p2: P(0, 10), loc: P(8, 8) },
  { ...base, kind: 'arc', c: P(0, 0), p1: P(10, 0), p2: P(0, 10), loc: P(-8, -8), text: 'L <>' },
  { ...base, kind: 'arc', c: P(3, 3), p1: P(13, 3), p2: P(13.001, 3), loc: P(20, 3) },
  { ...base, kind: 'jogged', c: P(0, 0), p1: P(10, 0), p2: P(5, 3), loc: P(7, 2) },
  { ...base, kind: 'linear', p1: P(0, 0), p2: P(40, 0), loc: P(20, 9), rot: 0, jogf: 0.5 },
  { ...base, kind: 'linear', p1: P(0, 0), p2: P(40, 0), loc: P(20, 9), rot: 0, jogf: 0.3, jogh: 4 },
  { ...base, kind: 'aligned', p1: P(0, 0), p2: P(30, 40), loc: P(10, 30), jogf: 0.7 },
  { ...base, kind: 'linear', p1: P(0, 0), p2: P(40, 0), loc: P(20, 9), rot: 0, insp: { shape: 'round', label: 'A', rate: '50%' } },
  { ...base, kind: 'linear', p1: P(0, 0), p2: P(40, 0), loc: P(20, 9), rot: 0, insp: { shape: 'angular', rate: '10' } },
  { ...base, kind: 'aligned', p1: P(0, 0), p2: P(40, 10), loc: P(20, 19), insp: { shape: 'none', label: 'L' } },
  { ...base, kind: 'linear', p1: P(0, 0), p2: P(40, 0), loc: P(20, 9), rot: 0, brk: { au: [[0, 0.2, 0.4]], man: [[2, 0.1, 0.3]] }, jogf: 0.5, insp: { shape: 'round' } },
  { ...base, kind: 'linear', p1: P(0, 0), p2: P(40, 0), loc: P(20, 9), rot: 0, brk: { au: [[0, 0.2, 0.4]], man: [] } },
  { ...base, kind: 'linear', p1: P(0, 0), p2: P(40, 0), loc: P(20, 9), rot: 0, jogf: 'x', insp: 0 },
  { ...base, kind: 'ordinate', c: P(0, 0), p1: P(10, 5), loc: P(12, 20), axis: 'x', st: { scale: 2, fxlon: true, fxl: 3 } },
];
const fx = (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v);
const J = (o) => JSON.parse(JSON.stringify(o, fx));
console.log(JSON.stringify(cases.map((e) => ({ e: J(e), measure: J(D.dimMeasure(e)), text: D.dimText(e), geo: J(D.dimGeometry(e)) }))));

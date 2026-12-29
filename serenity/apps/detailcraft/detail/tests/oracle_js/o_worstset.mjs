// node --import ./reg.mjs o_worstset.mjs ../data/worstset_oracle.json   (DC_APP = the DetailCraft 0.17.0 app folder; DC_KEYONLY=1)
// foundation.js worstSet of 0.17.0 on footings (rebar.js cleanFooting) of several sizes and concretes, with sets of column loads: service and strength, with and
// without a soil capacity, with sets that lift the footing, tied ratios, one set, no sets, and a concrete the f'c of which cannot be read.
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const Fo = await import(path.join(A, 'foundation.js'));
const R = await import(path.join(A, 'rebar.js'));
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const foot = (o) => { const r = R.cleanFooting({ ...R.FOOTING_DEFAULTS, ...o }); if (!r.ok) throw new Error(r.error); return r.footing; };
const footings = [foot({}), foot({ L: 2400, B: 1800, H: 500 }), foot({ concrete: 'nonsense' }), foot({ concrete: '4000 psi', L: 3000, B: 3000, H: 700 }), foot({ concrete: 'C30/37', L: 1500, B: 1500, H: 400 })];
const col = (S, St, x = 0, y = 0) => ({ x, y, cx: 400, cy: 400, service: { P: S, Vx: 0, Vy: 0, Mx: 0, My: 0 }, strength: { P: St, Vx: 0, Vy: 0, Mx: 0, My: 0 } });
const setsList = [
  [[col(500, 700)], [col(900, 1300)], [col(700, 1000)]],
  [[col(500, 700), col(300, 400, 800, 0)], [col(900, 1300)], [col(200, -100)], [col(400, -500)]],
  [[col(300, -400)], [col(300, -200)]],
  [[col(600, 900)]],
  [],
  [[col(600, 900)], [col(600, 900)], [col(600, 900)]],
  [[{ ...col(500, 700), service: { P: 500, Vx: 40, Vy: 0, Mx: 0, My: 90 } }], [{ ...col(500, 700), service: { P: 500, Vx: 0, Vy: 30, Mx: 120, My: 0 } }], [col(520, 700)]],
  [[col(2500, 3500)], [col(100, 140)], [col(1200, 1700)]],
];
const soils = [{}, { qa: 200, mu: 0.5 }, { qa: 120 }, { mu: 0.4, fsSlide: 2 }, undefined];
const cases = [];
for (const [fi, f] of footings.entries()) for (const [si, sets] of setsList.entries()) for (const [oi, soil] of soils.entries()) for (const kind of ['service', 'strength']) {
  if ((fi + si + oi) % 3 && kind === 'strength' && si > 1) continue;
  cases.push({ f: fi, sets: si, soil: oi, kind, r: J(Fo.worstSet(f, sets, soil, kind)) });
}
fs.writeFileSync(process.argv[2], JSON.stringify({ footings: J(footings), setsList, soils: soils.map((s) => (s === undefined ? '@undef' : s)), cases }));

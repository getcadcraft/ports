// Oracle for thermo.rs (process/thermo.js, data.js, eos.js, activity.js, CadCraft 0.17.0):
//   node tests/oracle_js/thermo_oracle.mjs <0.17.0 app dir> > tests/data/thermo_oracle.json
// Packages of every model (PR, SRK, ideal, NRTL, Wilson, UNIQUAC, with a Henry solute and a kij), and for each a list of calls (PT, PH, PS and
// PVF flashes, liquid-liquid, bubble and dew points at T and at P, phase, K-values, stability, Rachford-Rice, pure properties) with their results.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const { Thermo } = await imp('process/thermo.js');
const D = await imp('process/data.js');
const A = await imp('process/activity.js');
const E = await imp('process/eos.js');
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const tryit = (f) => { try { return fix(f()); } catch (e) { return { error: String(e.message) }; } };
const out = { data: {}, activity: {}, eos: {}, packages: [] };
out.data.normalise = Object.fromEntries(Object.keys(D.COMPONENTS).map((k) => { const n = D.normalise(D.COMPONENTS[k]); return [k, { Pc: n.Pc, MWkg: n.MWkg, antoineSI: n.antoineSI ?? null, cp: n.cp }]; }));
out.data.atoms = ['C2H6O', 'H2O', 'CH4', 'Fe2O3', '', 'NaCl', 'C6H12O6'].map((f) => [f, D.atoms(f)]);
const par2 = { a: [[0, 0.5], [-0.3, 0]], b: [[0, 120], [210, 0]], alpha: 0.3 };
out.activity.nrtl = [[0.3, 0.7], [0.5, 0.5], [0.05, 0.95]].map((x) => ({ x, T: 330, g: A.lnGammaNRTL(x, 330, par2) }));
out.activity.nrtlM = { g: A.lnGammaNRTL([0.2, 0.3, 0.5], 320, { a: [[0, 0.3, 0.1], [0.2, 0, 0.4], [0.1, 0.5, 0]], b: [[0, 50, 0], [60, 0, 80], [0, 20, 0]], alpha: [[0, 0.3, 0.2], [0.3, 0, 0.4], [0.2, 0.4, 0]] }) };
out.activity.wilson = [[0.3, 0.7], [0.9, 0.1]].map((x) => ({ x, g: A.lnGammaWilson(x, 340, { a: [[0, -0.4], [0.8, 0]], b: [[0, 100], [-150, 0]] }) }));
out.activity.uniquac = [[0.3, 0.7], [0.9, 0.1]].map((x) => ({ x, g: A.lnGammaUNIQUAC(x, 340, { a: [[0, -0.4], [0.2, 0]], b: [[0, 100], [-150, 0]], r: [2.1, 3.2], q: [1.9, 2.8] }) }));
out.activity.inf = [A.lnGammaInfinity('nrtl', 330, par2), A.lnGammaInfinity('wilson', 340, { a: [[0, -0.4], [0.8, 0]], b: [[0, 100], [-150, 0]] }), tryit(() => A.lnGammaInfinity('uniquac', 300, par2))];
out.activity.henry = [A.henry(1670, 300, 2400), A.henry(44000, 298.15, 0), A.henry(550, 350, -1200)];
for (const m of ['pr', 'srk']) for (const rr of [[[1, 0.2], [0.3, 4.5]]]) out.eos[m] = [];
for (const [model, ids, T, P] of [['pr', ['methane', 'propane'], 250, 2e6], ['srk', ['co2', 'nbutane'], 300, 5e6]]) {
  const e = new E.Cubic(ids.map((i) => D.normalise(D.COMPONENTS[i])), model, null);
  const y = [0.4, 0.6], r = e.roots(T, P, y);
  out.eos[model] = { roots: r.z, beta: r.beta, A: r.A, mix: r.mx, lnphiL: e.lnphi(T, P, y, r.z[0], r), lnphiV: e.lnphi(T, P, y, r.z[r.z.length - 1], r), dep: e.departure(T, P, y, r.z[0], r), ll: r.z.map((z) => e.liquidLike(z, r.beta)), gibbs: r.z.map((z) => e.gibbs(T, P, y, z, r)), psat: [e.psat(0, 200), e.psat(1, 300), e.psat(1, 1000)] };
}
out.eos.cubic = [[-1, 0.5, -0.05], [-3, 3, -1], [0, -3, 2], [1, 1, 1], [-2.5, 1.2, -0.1], [0, 0, 0]].map((c) => E.cubicRoots(...c));
const pkgs = [
  { name: 'pr_c1c3', opts: { components: ['methane', 'propane'], model: 'pr' }, z: [0.4, 0.6], T: [150, 200, 250, 300, 360], P: [1e5, 1e6, 3e6, 5e6] },
  { name: 'pr_hc3', opts: { components: ['nbutane', 'npentane', 'nhexane'], model: 'pr' }, z: [0.3, 0.3, 0.4], T: [300, 330, 360, 400], P: [1e5, 5e5, 2e6] },
  { name: 'pr_kij', opts: { components: ['co2', 'methane'], model: 'pr', kij: [[0, 0.1], [0.1, 0]] }, z: [0.3, 0.7], T: [230, 260, 300], P: [1e6, 4e6, 8e6] },
  { name: 'srk_c1c4', opts: { components: ['methane', 'nbutane'], model: 'srk' }, z: [0.5, 0.5], T: [250, 330, 400], P: [1e5, 2e6, 4e6] },
  { name: 'pr_pure', opts: { components: ['propane'], model: 'pr' }, z: [1], T: [200, 280, 340, 400], P: [1e5, 1e6, 3e6, 8e6] },
  { name: 'srk_water', opts: { components: ['water'], model: 'srk' }, z: [1], T: [350, 400, 500], P: [1e5, 5e5, 1e7] },
  { name: 'ideal_bt', opts: { components: ['benzene', 'toluene'], model: 'ideal' }, z: [0.5, 0.5], T: [340, 360, 380], P: [5e4, 1e5, 2e5] },
  { name: 'ideal_pure', opts: { components: ['benzene'], model: 'ideal' }, z: [1], T: [340, 400], P: [5e4, 1e5, 2e5] },
  { name: 'nrtl_ew', opts: { components: ['ethanol', 'water'], model: 'nrtl', params: { a: [[0, -0.8], [3.5, 0]], b: [[0, 250], [-600, 0]], alpha: 0.3 } }, z: [0.4, 0.6], T: [340, 355, 372], P: [5e4, 1e5, 2e5] },
  { name: 'wilson_ma', opts: { components: ['methanol', 'acetone'], model: 'wilson', params: { a: [[0, -0.2], [0.1, 0]], b: [[0, 120], [-100, 0]] } }, z: [0.5, 0.5], T: [320, 340], P: [5e4, 1e5] },
  { name: 'uniquac_ew', opts: { components: ['ethanol', 'water'], model: 'uniquac', params: { a: [[0, 0.3], [-0.2, 0]], b: [[0, -80], [60, 0]], r: [2.1055, 0.92], q: [1.972, 1.4] } }, z: [0.3, 0.7], T: [340, 360], P: [1e5] },
  { name: 'henry', opts: { components: ['co2', 'water'], model: 'wilson', params: { a: [[0, 0.2], [0.1, 0]], b: [[0, 50], [50, 0]] }, henry: { co2: { H298bar: 1670, dlnHdInvT: 2400 } } }, z: [0.02, 0.98], T: [300, 330], P: [1e5, 5e5, 2e6] },
  { name: 'lle', opts: { components: ['water', 'nhexane'], model: 'nrtl', params: { a: [[0, 4.5], [4.5, 0]], b: [[0, 0], [0, 0]], alpha: 0.2 } }, z: [0.5, 0.5], T: [300, 320], P: [1e5], lle: true },
];
for (const p of pkgs) {
  const th = new Thermo(p.opts);
  const rec = { name: p.name, calls: [] };
  const add = (call, f) => rec.calls.push({ call, result: tryit(f) });
  add(['index', p.opts.components[0]], () => th.index(p.opts.components[0]));
  add(['index', 'nope'], () => th.index('nope'));
  add(['mwMix', p.z], () => th.mwMix(p.z));
  add(['cpIgMix', p.z, 320], () => th.cpIgMix(p.z, 320));
  add(['psatIdeal0', 330], () => th.psatIdeal(0, 330));
  add(['dHvap0', 300], () => th.dHvap(0, 300));
  add(['vLiq0', 300], () => th.vLiq(0, 300));
  add(['rr'], () => th.rachfordRice(p.z, p.z.map((_, i) => 3 - 2.4 * i / Math.max(1, p.z.length - 1))));
  for (const T of p.T) for (const P of p.P) {
    add(['phaseL', T, P, p.z], () => th.phase(T, P, p.z, 'L'));
    add(['phaseV', T, P, p.z], () => th.phase(T, P, p.z, 'V'));
    add(['lnK', T, P, p.z], () => th.lnK(T, P, p.z, p.z));
    if (th.eos && th.n > 1) add(['stability', T, P, p.z], () => th.stability(T, P, p.z));
    add(['flashPT', T, P, p.z, !!p.lle], () => th.flashPT(T, P, p.z, p.lle ? { phases: 'LLE' } : {}));
  }
  if (!p.lle) {
    for (const P of p.P.slice(0, 2)) {
      add(['bubbleT', P, p.z], () => th.bubbleT(p.z, P));
      add(['dewT', P, p.z], () => th.dewT(p.z, P));
      add(['bubbleT_guess', P, p.z], () => th.bubbleT(p.z, P, 300));
      const f = tryit(() => th.flashPT(p.T[1], P, p.z));
      if (f && f.H !== undefined) {
        add(['flashPH', P, f.H, p.z, p.T[1]], () => th.flashPH(P, f.H, p.z, p.T[1]));
        add(['flashPS', P, f.S, p.z, p.T[1]], () => th.flashPS(P, f.S, p.z, p.T[1]));
      }
      add(['flashPVF', P, 0.4, p.z], () => th.flashPVF(P, 0.4, p.z));
      add(['flashPVF', P, 0, p.z], () => th.flashPVF(P, 0, p.z));
    }
    for (const T of p.T.slice(0, 2)) { add(['bubbleP', T, p.z], () => th.bubbleP(p.z, T)); add(['dewP', T, p.z], () => th.dewP(p.z, T)); }
    add(['pureProps', p.opts.components[0], p.T[1], p.P[1]], () => th.pureProps(p.opts.components[0], p.T[1], p.P[1]));
  }
  out.packages.push(rec);
}
out.errors = [tryit(() => new Thermo({ components: ['nope'] })), tryit(() => new Thermo({ components: ['methane'], model: 'bogus' })), tryit(() => new Thermo({ components: ['methane', 'propane'], model: 'pr' }).flashLL(300, 1e5, [0.5, 0.5]))];
console.log(JSON.stringify(out));

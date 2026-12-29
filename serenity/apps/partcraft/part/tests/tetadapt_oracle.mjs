// Node oracle for tetadapt.js (0.17.0): markForRefinement, refineTets and the adaptive loop (with a stand-in solve whose error is a
// fixed function of the element's place, so the loop is the thing checked).
//   node tests/tetadapt_oracle.mjs <partcraft-0.17.0>/app > tests/data/tetadapt_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const TA = await import(url('tetadapt.js')), TF = await import(url('tetfea.js'));
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : ArrayBuffer.isView(v) ? Array.from(v) : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, name, input, fn) => cases.push({ op, name, input: J(input), out: run(fn) });
const S = (a) => { const v = Array.from(a); let sum = 0, w = 0; v.forEach((x, i) => { sum += x; w += x * ((i % 7) + 1); }); return { n: v.length, sum, wsum: w, first: v.slice(0, 6), last: v.slice(-6) }; };
const boxMesh = (a, b, c) => {
  const P = [], I = [], T = [];
  const v = [[0, 0, 0], [a, 0, 0], [a, b, 0], [0, b, 0], [0, 0, c], [a, 0, c], [a, b, c], [0, b, c]];
  const quads = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [2, 3, 7, 6], [1, 2, 6, 5], [3, 0, 4, 7]];
  v.forEach((p) => P.push(...p));
  quads.forEach((q, f) => { I.push(q[0], q[1], q[2], q[0], q[2], q[3]); T.push(f, f); });
  const segs = []; [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6], [6, 7], [7, 4], [0, 4], [1, 5], [2, 6], [3, 7]].forEach(([i, j]) => segs.push(...v[i], ...v[j]));
  return { positions: P, indices: I, triFace: T, edgeSegs: segs };
};
const boxFaces = (a, b, c) => [
  { type: 'plane', n: [0, 0, -1], o: [0, 0, 0], area: a * b }, { type: 'plane', n: [0, 0, 1], o: [0, 0, c], area: a * b }, { type: 'plane', n: [0, -1, 0], o: [0, 0, 0], area: a * c },
  { type: 'plane', n: [0, 1, 0], o: [0, b, 0], area: a * c }, { type: 'plane', n: [1, 0, 0], o: [a, 0, 0], area: b * c }, { type: 'plane', n: [-1, 0, 0], o: [0, 0, 0], area: b * c }];
const cylMesh = (r, hgt, n) => {
  const P = [], I = [], T = [];
  for (let i = 0; i < n; i++) { const a = 2 * Math.PI * i / n; P.push(r * Math.cos(a), r * Math.sin(a), 0, r * Math.cos(a), r * Math.sin(a), hgt); }
  P.push(0, 0, 0, 0, 0, hgt);
  const c0 = 2 * n, c1 = 2 * n + 1;
  for (let i = 0; i < n; i++) { const j = (i + 1) % n; I.push(2 * i, 2 * j, 2 * j + 1, 2 * i, 2 * j + 1, 2 * i + 1); T.push(0, 0); I.push(c0, 2 * j, 2 * i); T.push(1); I.push(c1, 2 * i + 1, 2 * j + 1); T.push(2); }
  return { positions: P, indices: I, triFace: T };
};
const cylFaces = (r, hgt) => [{ type: 'cylinder', axis: { o: [0, 0, 0], d: [0, 0, 1] }, r, area: 2 * Math.PI * r * hgt }, { type: 'plane', n: [0, 0, -1], o: [0, 0, 0], area: Math.PI * r * r }, { type: 'plane', n: [0, 0, 1], o: [0, 0, hgt], area: Math.PI * r * r }];
const jobs = {
  box: () => ({ mesh: boxMesh(10, 6, 4), faces: boxFaces(10, 6, 4), h: 2.5, material: 'steel' }),
  slab: () => ({ mesh: boxMesh(12, 8, 3), faces: boxFaces(12, 8, 3), h: 2, material: 'steel' }),
  cyl: () => ({ mesh: cylMesh(4, 8, 24), faces: cylFaces(4, 8), h: 2, material: 'steel' }),
};
const centroids = (tm) => { const c = []; for (let e = 0; e < tm.tets.length / 4; e++) { const s = [0, 0, 0]; for (let k = 0; k < 4; k++) for (let a = 0; a < 3; a++) s[a] += tm.nodes[3 * tm.tets[4 * e + k] + a] / 4; c.push(s); } return c; };
const errOf = (tm) => Float64Array.from(centroids(tm), (c) => 0.2 * (1 + c[0] / 10 + 0.5 * c[2] / 4));
const stats = (s) => ({ ...s, ms: undefined });
const meshOut = (m) => ({ nodes: S(m.nodes), tets: S(m.tets), btri: S(m.btri), bface: S(m.bface), parent: S(m.parent), nTets: m.tets.length / 4, nNodes: m.nodes.length / 3, quality: m.quality, stats: stats(m.stats), vol: m.stats.volume });
for (const [nm, mk] of Object.entries(jobs)) {
  const job = mk();
  K('mark', nm, { job }, () => {
    const { tm } = TF.meshJob(job), err = errOf(tm), sq = err.reduce((a, b) => a + b * b, 0);
    const out = [];
    for (const o of [{}, { target: 1 }, { target: 20 }, { theta: 0.9 }, { maxFraction: 0.05 }, { p: 1 }, { theta: 0 }]) { const r = TA.markForRefinement(tm, err, 123.5, sq, o); out.push({ target: S(Array.from(r.target, (x) => (Number.isFinite(x) ? x : -1))), marked: r.marked, share: r.share, n: r.target.length }); }
    out.push(TA.markForRefinement(tm, err.map(() => 0), 1, 0, {}).marked);
    return out;
  });
  for (const [rn, opts, pick] of [['left half', {}, (c) => c[0] < 5], ['everything', {}, () => true], ['one corner', {}, (c) => c[0] < 2 && c[1] < 2], ['limit rounds', { rounds: 2 }, (c) => c[2] > 1], ['max tets', { maxTets: 40 }, () => true]]) {
    K('refine', nm + ' ' + rn, { job, opts }, () => {
      const { tm, bvh, faces } = TF.meshJob(job), cs = centroids(tm), target = Float64Array.from(cs, (c, e) => (pick(c) ? 0.5 * TA_longest(tm, e) : Infinity));
      const r = TA.refineTets(tm, job.mesh, faces, bvh, target, opts);
      return meshOut(r);
    });
  }
  K('refine', nm + ' nothing to do', { job }, () => { const { tm, bvh, faces } = TF.meshJob(job); return meshOut(TA.refineTets(tm, job.mesh, faces, bvh, new Float64Array(tm.tets.length / 4).fill(Infinity))); });
  // the loop
  const loopCase = (name, adaptive, opts = {}) => K('adaptive', nm + ' ' + name, { job: { ...job, adaptive }, opts }, () => {
    let pass = 0;
    const solve = (cur) => {
      const i = pass++;
      if (opts.failAt === i) throw new Error('boom');
      const err = errOf(cur.tm), sq = err.reduce((a, b) => a + b * b, 0);
      return { summary: { elements: cur.model.tets10.length / 10, nodes: cur.model.n, dofs: cur.model.N, quality: cur.tm.quality ? { minDihedral: cur.tm.quality.minDihedral } : null }, errorPct: (opts.pct ?? 30) / (i + 1) ** 1.2, err, energy: 500, errSq: sq, maxVm: { value: 10 + i }, maxDisp: { value: 0.1 * (i + 1) }, maxT: opts.heat ? 20 + i : undefined, freqs: opts.freqs ? [1, 2, 3, 4, 5, 6, 7, 8] : undefined };
    };
    const r = TA.adaptiveTet({ ...job, adaptive }, solve, { cancelled: opts.cancelAt === undefined ? null : () => pass > opts.cancelAt });
    return { result: { errorPct: r.result.errorPct, summary: r.result.summary, n: r.result.err.length }, passes: r.adaptive.passes.map((p) => ({ ...p, ms: undefined })), stop: r.adaptive.stop, converged: r.adaptive.converged, message: r.adaptive.message, target: r.adaptive.target, calls: pass };
  });
  const small = nm === 'box';
  if (small) loopCase('default', {}, { pct: 12 });
  if (small) loopCase('target 1, 2 passes', { target: 1, passes: 2 });
  loopCase('target met at once', { target: 50 });
  if (small) loopCase('one pass', { target: 1, passes: 1 });
  loopCase('element limit', { target: 1, passes: 6, maxElements: 700 });
  loopCase('failing second pass', { target: 1, passes: 4 }, { failAt: 1 });
  loopCase('failing first pass', { target: 1, passes: 4 }, { failAt: 0 });
  loopCase('cancelled', { target: 1, passes: 4 }, { cancelAt: 0 });
  if (small) loopCase('heat, freqs', { target: 8, passes: 3 }, { heat: true, freqs: true });
  if (small) loopCase('passes clamped', { target: 0.0001, passes: 99, maxElements: 3000 });
}
function TA_longest(tm, e) { let l = 0; for (const [i, j] of [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]]) { const a = 3 * tm.tets[4 * e + i], b = 3 * tm.tets[4 * e + j]; l = Math.max(l, (tm.nodes[a] - tm.nodes[b]) ** 2 + (tm.nodes[a + 1] - tm.nodes[b + 1]) ** 2 + (tm.nodes[a + 2] - tm.nodes[b + 2]) ** 2); } return Math.sqrt(l); }
console.log(JSON.stringify({ cases }));

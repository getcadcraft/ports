// The Node oracle for mep/duct-fan.js (BimCraft 0.17.0). Writes <out-dir>/duct_fan_oracle.json.
//   node tests/oracle_js/duct_fan.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { imp, write } from './pure.mjs';
const F = await imp(process.argv[3], 'mep/duct-fan.js');
const strip = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'function' ? undefined : x)));
const curveOut = (c) => (c ? { qMin: c.qMin, qMax: c.qMax, kind: c.kind, peak: c.peak, points: c.points, samples: [0, 0.1, 0.25, 0.5, 0.75, 0.9, 1, 1.2, -0.1].map((f) => { const q = c.qMin + (c.qMax - c.qMin) * f; return [q, c.p(q)]; }) } : null);
const fans = [
  { points: [[0, 500], [1000, 400]] }, { shutoffPa: 600, points: [[800, 450]], effPct: 65 }, { points: [[0, 500], [500, 450], [1000, 300]], effPct: 70 }, { points: [[200, 520], [600, 480], [1000, 400], [1400, 220]], shutoffPa: 560, effPct: 62.5 },
  { points: [[0, 600], [300, 640], [600, 600], [900, 480], [1200, 300], [1500, 80]], effPct: 75 }, { points: [[100, 300], [200, 250], [300, 180], [400, 100], [500, 20]] },
  { points: [[0, 500], [500, 450], [1000, 600]] }, { points: [[0, 500]] }, { points: [] }, {}, null, 5, 'x', [], { points: [[1, 5], [1, 4]] }, { points: [[0, 0], [10, 0]] }, { points: [[5, 50], [10, 20]] }, { points: [[0, 50], [10, 60]] },
  { points: [[0, 50], [10, 60], [20, 30], [30, 0]], shutoffPa: 70 }, { points: [['0', '500'], ['500', '450']], effPct: '80' }, { points: [[0, 500], [500, 450], null, 7, '12', ['x', 3], [-1, 4], [1e8, 3], [5]], shutoffPa: 'abc' },
  { points: Array.from({ length: 70 }, (_, i) => [i * 20, 500 - i * i * 0.1]) }, { points: [[0, 500], [1000, 400]], effPct: 150 }, { points: [[0, 500], [1000, 400]], effPct: -5, shutoffPa: 2e6 }, { points: [[0, 400], [700, 200], [1400, 50], [2000, 0]] },
  { points: [[0, 700], [200, 720], [400, 600], [600, 650], [800, 400], [1000, 100]] }, { points: [[0, 300], [100, 320], [200, 250], [300, 100]], shutoffPa: 300 },
];
const designs = [{ qLps: 500, pPa: 200 }, { qLps: 800, pPa: 380 }, { qLps: 1000, pPa: 100 }, { qLps: 200, pPa: 1000 }, { qLps: 2000, pPa: 50 }, { qLps: 0, pPa: 100 }, { qLps: 100, pPa: -1 }, null, { qLps: 300, pPa: 150 }, { qLps: 1500, pPa: 900 }];
const tr = (f) => { try { return f(); } catch (e) { return { threw: String(e.message).slice(0, 40) }; } };
const out = { clean: [], curve: [], meet: [], wp: [], cmp: [], bal: [] };
for (const f of fans) {
  out.clean.push({ in: f, out: tr(() => F.cleanFan(f)) });
  out.curve.push({ in: f, out: tr(() => curveOut(F.fanCurve(f))) });
  const c = tr(() => F.fanCurve(f)); if (c && c.threw) continue;
  if (c) for (const k of [0, 1e-5, 4e-4, 2e-4, 1e-3, 1e-2, 1]) out.meet.push({ fan: f, k, out: F.meet(c, k) });
  for (const d of designs.slice(0, 5)) out.wp.push({ fan: f, design: d, out: strip(F.workingPoint(f, d)) });
}
out.curveRaw = [{ in: { points: [[0, 500], [10, 400]] }, out: curveOut(F.fanCurve({ points: [[0, 500], [10, 400]] })) }, { in: { points: [[3, 5], [1, 9], [2, 4]] }, out: curveOut(F.fanCurve({ points: [[3, 5], [1, 9], [2, 4]] })) }, { in: { points: [[0, 5], [1, 9], [2, 4], [3, 3], [4, 9]] }, out: curveOut(F.fanCurve({ points: [[0, 5], [1, 9], [2, 4], [3, 3], [4, 9]] })) }];
const lists = [[fans[0], fans[2], fans[3], fans[4]], [fans[1], { ...fans[3], name: 'B' }, { ...fans[4], name: 7 }, { name: null, ...fans[5] }, fans[7], { ...fans[2], name: 'x' }, fans[0]], [], null, 'abc', [fans[6], fans[7]]];
for (const l of lists) for (const d of [designs[0], designs[1], designs[5], designs[7]]) out.cmp.push({ list: l, design: d, out: strip(F.compareFans(l, d)) });
// balance: hand-made analyzeDucts results
const mkTree = (root, segs) => { const children = new Map(), segOf = new Map(); for (const s of segs) { segOf.set(s.id, s); if (!children.has(s.a)) children.set(s.a, []); children.get(s.a).push(s.id); } return { root, children, segOf }; };
const net1 = () => {
  const segs = [{ id: 's1', a: 'R', b: 'N1' }, { id: 's2', a: 'N1', b: 'N2' }, { id: 's3', a: 'N1', b: 'N3' }, { id: 's4', a: 'N2', b: 'N4' }, { id: 's5', a: 'N2', b: 'N5' }];
  const sg = [{ id: 's1', flow: 0.5, dp: 40, inline: [{ kind: 'damper-volume', pa: 5 }, { kind: 'x', pa: 99 }] }, { id: 's2', flow: 0.3, dp: 30 }, { id: 's3', flow: 0.2, dp: 10, inline: [] }, { id: 's4', flow: 0.2, dp: 20 }, { id: 's5', flow: 0.1, dp: 8 }];
  const t = [{ key: 't1', node: 'N4', label: 'T one', lps: 200, dp: 90, damperPa: 0 }, { key: 't2', node: 'N5', lps: 100, dp: 78, damperPa: 12 }, { key: 't3', node: 'N3', label: 'T three', lps: 200, dp: 50, damperPa: 40 }, { key: 't4', node: 'N3', lps: 0, dp: 0 }, { key: 't5', node: 'N9', lps: 50, dp: 0, reached: false, label: 'far' }];
  t[0].path = ['s1', 's2', 's4']; t[1].path = ['s1', 's2', 's5']; t[2].path = ['s1', 's3']; t[3].path = []; t[4].path = [];
  return { tree: mkTree('R', segs), segs: sg, terminals: t, critical: { key: 't1' }, opts: { equipDp: 50 } };
};
const cases = [];
const a = net1(); cases.push([a, {}]); cases.push([a, { termDpPa: 25 }]); cases.push([a, { fan: fans[3], termDpPa: 10 }]); cases.push([a, { fan: fans[0] }]); cases.push([a, { fan: fans[6] }]); cases.push([a, { fan: { points: [[0, 100], [500, 80], [1000, 10]] }, termDpPa: 5 }]);
const b = net1(); b.terminals[0].termPa = 30; b.terminals[1].termPa = 15; cases.push([b, { termDpPa: 5 }]); cases.push([b, { fan: fans[4] }]);
const c = net1(); c.opts = {}; cases.push([c, {}]); const d = net1(); d.critical = null; cases.push([d, {}]); const e = net1(); e.terminals = e.terminals.map((t) => ({ ...t, reached: false })); cases.push([e, {}]);
const f2 = net1(); f2.segs = f2.segs.map((s) => ({ ...s, flow: 0 })); cases.push([f2, {}]);
const g = net1(); g.terminals[1].key = 'a0'; g.terminals[2].damperPa = 12; cases.push([g, { termDpPa: -4 }]); cases.push([g, { termDpPa: 'abc' }]);
for (const [res, o] of cases) out.bal.push({ res: { segs: res.segs, terminals: res.terminals, critical: !!res.critical, equipDp: res.opts?.equipDp ?? null, tree: { root: res.tree.root, segs: [...res.tree.segOf.values()] } }, opt: o, out: strip(F.balance(res, o)) });
write(process.argv[2] || '.', 'duct_fan_oracle.json', out);

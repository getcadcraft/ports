// Oracle for anno_scale_lists.rs and anno_viewport.rs (anno-scale-cad.js; CadCraft 0.17.0):
//   node anno_scale_lists_oracle.mjs <0.17.0 app dir> > data/anno_scale_lists_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const { Doc } = await import(path.join(APP, 'doc.js'));
const A = await import(path.join(APP, 'anno-scale-cad.js'));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? null : x === undefined ? null : x)));
const dim = (extra) => ({ type: 'dim', kind: 'lin', p1: { x: 0, y: 0 }, p2: { x: 10, y: 0 }, loc: { x: 5, y: 3 }, ...extra });
const ents = [
  { type: 'text', x: 0, y: 0, h: 2.5, s: 'a', ann: true, as: 50 },
  { type: 'text', x: 1, y: 0, h: 3, s: 'b', ann: true, as: 100, ww: 40 },
  { type: 'text', x: 2, y: 0, h: 3, s: 'c', ann: true },
  { type: 'text', x: 3, y: 0, h: 4, s: 'd' },
  dim({ ann: true, as: 50, st: { scale: 2, txt: 3 }, block: '*D1' }),
  dim({ ann: true, as: 20 }),
  { type: 'tolerance', x: 0, y: 5, s: 'x', ann: true, as: 50, asl: [50, 100] },
  { type: 'text', x: 4, y: 0, h: 2, s: 'e', ann: true, as: 50, asl: [25, 50, 'x', -1, 50.0000001, null, 0.001, 1e9, 200] },
  { type: 'text', x: 5, y: 0, h: 2, s: 'f', ann: true, as: 'abc' },
  { type: 'line', x1: 0, y1: 0, x2: 1, y2: 1, ann: true },
  { type: 'text', x: 6, y: 0, h: 2, s: 'g', ann: true, as: 50, asl: [100, 200], ww: 10 },
  dim({ ann: true, as: 100, st: { scale: -3, txt: 'x' } }),
  { type: 'text', x: 7, y: 0, h: 'big', s: 'h', ann: true, as: 10 },
  { type: 'text', x: 8, y: 0, s: 'i', ann: true, as: 10 },
];
const layouts = [
  { name: 'S1', paper: { w: 420, h: 297, unit: 'mm' }, entities: [{ type: 'viewport', x: 0, y: 0, w: 100, h: 100, cx: 0, cy: 0, s: 0.02 }, { type: 'viewport', x: 0, y: 0, w: 100, h: 100, cx: 0, cy: 0, s: 0.01 }, { type: 'viewport', x: 0, y: 0, w: 100, h: 100, cx: 0, cy: 0, s: 0.5 }] },
  { name: 'S2', paper: { w: 17, h: 11, unit: 'in' }, entities: [{ type: 'viewport', x: 0, y: 0, w: 5, h: 5, cx: 0, cy: 0, s: 0.0007 }] },
];
const mk = () => { const d = new Doc(); d.load({ entities: ents, layouts, meta: { units: 'mm', lunits: 2, annoScale: 25 } }); return d; };
const KEYS = ['id', 'type', 'h', 'ww', 's', 'ann', 'as', 'asl', 'st', 'block'];
const pick = (e) => Object.fromEntries(KEYS.filter((k) => e[k] !== undefined).map((k) => [k, e[k]]));
const doc = mk();
const ids = [...doc.model.values()].map((e) => e.id);
const vps = doc.layouts.flatMap((l) => [...l.entities.values()].map((v) => ({ id: v.id, s: v.s, lay: l.name })));
const snap = (d) => ({ ents: [...d.model.values()].map(pick), annoScale: d.meta.annoScale ?? null, annoAll: d.meta.annoAll ?? null });
const out = { ents, layouts, ids, vps, steps: [] };
const step = (name, r) => out.steps.push({ name, r: fix(r ?? null), snap: fix(snap(doc)), multi: A.annoMulti.on });
const query = () => ids.map((id) => { const e = doc.get(id); return { id, list: A.scaleListOf(doc, e), lists: [25, 50, 100, 33, 1].map((n) => A.listsScale(doc, e, n)), paper: A.paperSizeOf(doc, e), hidden: A.annoHidden(doc, e), as: A.annoScaleOf(doc), showAll: A.annoShowAll(doc), with1: pick(A.withAnnotative(doc, e, true)), with0: pick(A.withAnnotative(doc, e, false)) }; });
const views = () => {
  const r = {};
  const f = A.annoView(doc, null);
  r.model = f ? ids.map((id) => { const e = doc.get(id); const v = f(e); return v === e ? 'same' : v === null ? 'hidden' : pick(v); }) : null;
  r.vp = vps.map((vp) => {
    const key = A.annoVpKey(vp);
    const g = A.annoView(doc, key ? { anno: key } : null);
    return { key, scale: A.viewportScale(doc, vp), view: g ? ids.map((id) => { const e = doc.get(id); const v = g(e); return v === e ? 'same' : v === null ? 'hidden' : pick(v); }) : null };
  });
  r.noKey = [A.annoVpKey(null), A.annoVpKey({ id: 1, s: 0 }), A.annoVpKey({ s: 1 }), A.annoVpKey({ id: 4, s: 2 })];
  r.vs = [A.viewportScale(doc, null), A.viewportScale(doc, { id: 999, s: 0.02 }), A.viewportScale(doc, { id: 999, s: -1 }), A.viewportScale(doc, { id: 999, s: 1e-9 }), A.viewportScale(doc, {s: 0.02})];
  return r;
};
step('init', null);
out.clean = [undefined, null, 5, [], [50, 50, 25], [100, 'x', -1, null, 25, 25.00001, 0.01, 100000, 100001], Array.from({ length: 50 }, (_, i) => i + 1), [3, 2, 1]].map((l) => ({ in: fix(l ?? null), out: A.cleanScaleList(l) }));
out.same = [[1, 1], [1, 1.0000001], [1, 1.1], [0, 0], [1e6, 1e6 + 1], [-1, 1]].map(([a, b]) => ({ a, b, r: A.sameScale(a, b) }));
// hooks (annoMulti is still off)
const hook = (ops) => { A.annoHook(doc, ops); return A.annoMulti.on; };
out.hooks = [];
const resetHook = (ops) => out.hooks.push({ ops: fix(ops), on: hook(ops) });
// annoHook only turns the rule on; run the order that shows each case
out.hookCases = [];
step('query0', query());
step('views0', views());
out.hookCases.push({ ops: [{ after: { type: 'text' } }, { meta: true, after: { annoAll: true } }, {}], on: hook([{ after: { type: 'text' } }, { meta: true, after: { annoAll: true } }, {}]) });
out.hookCases.push({ ops: [{ after: { asl: 'x' } }], on: A.annoMulti.on });
out.hookCases.push({ ops: [{ after: { asl: [1] } }], on: hook([{ after: { asl: [1] } }]) });
A.annoMulti.on = false;
out.hookCases.push({ ops: [{ after: { annoAll: false } }], on: hook([{ after: { annoAll: false } }]) });
A.annoMulti.on = false;
out.hookCases.push({ ops: [{ meta: true, after: { annoAll: false } }], on: hook([{ meta: true, after: { annoAll: false } }]) });
A.annoMulti.on = false;
for (const to of [NaN, 0, -5, 25, 50, 100, 1, 1e6, 0.01, 25]) step('setAnnoScale ' + to, A.setAnnoScale(doc, to));
step('query1', query());
for (const [n, sel] of [[100, ids], [50, ids], [33, [ids[0], ids[1], 999, ids[3]]], [0, ids], [NaN, ids], [25, ids], [200, [ids[6], ids[10]]]]) step(`add ${n}`, A.addObjectScale(doc, sel, n));
for (let n = 1; n <= 40; n++) A.addObjectScale(doc, [ids[0]], 1000 + n);
step('add many', A.addObjectScale(doc, [ids[0]], 5000));
step('query2', query());
for (const [n, sel] of [[100, ids], [50, [ids[0], ids[1]]], [1, [ids[2]]], [33, ids], [7, ids], [NaN, ids], [200, ids], [25, ids]]) step(`remove ${n}`, A.removeObjectScale(doc, sel, n));
step('query3', query());
step('views3', views());
step('showAll off', A.setAnnoShowAll(doc, false));
step('showAll off again', A.setAnnoShowAll(doc, false));
step('query4', query());
step('views4', views());
step('setAnnoScale 50 hidden', A.setAnnoScale(doc, 50));
step('views5', views());
step('showAll on', A.setAnnoShowAll(doc, true));
step('showAll on again', A.setAnnoShowAll(doc, true));
step('views6', views());
step('query5', query());
out.dim = [{}, { ann: true }, { ann: true, scale: 2 }, { ann: true, scale: -1 }, { ann: 0, scale: 5 }, { ann: 1, scale: 'x', txt: 3 }, { ann: true, scale: Infinity }].map((st) => ({ st: fix(st), r: fix(A.newDimAnno(doc, st)) }));
doc.meta.annoScale = 40; out.dim.push({ st: { ann: true, scale: 1.5 }, r: fix(A.newDimAnno(doc, { ann: true, scale: 1.5 })), as: 40 });
console.log(JSON.stringify(out));

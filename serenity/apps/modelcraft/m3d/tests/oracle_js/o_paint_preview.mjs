// MC_APP=<modelcraft-0.17.0>/app node o_paint_preview.mjs <out.json>
// paint-preview-plan.js (0.17.0) on a model of boxes: a root with a coloured box, a group G (one placement, coloured faces) holding a group H (placed twice,
// one hidden) holding a box, and a component C placed twice; selections of faces and placements, paths into the groups, a bad path, nothing selected,
// a face that is not there, and sizes that go over the limit. The model is kept as its file text; the plan is digested (the placements down the path as their
// definitions and colours, the faces and placements taken, the definitions whose own colours the click takes, the count).
import fs from 'node:fs';
import path from 'node:path';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const M = await import(path.resolve(A + 'model.js'));
const P = await import(path.resolve(A + 'paint-preview-plan.js'));
const fix = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const I = (x = 0) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, 0, 0, 1];
const box = (m, def, x0 = 0) => { M.addPolygon(def, [[x0, 0, 0], [x0 + 100, 0, 0], [x0 + 100, 100, 0], [x0, 100, 0]]); const f = [...def.faces.keys()].pop(); M.pushPull(def, f, 100); };
const m = new M.Model(M.emptyState ? undefined : undefined);
const ids = {};
m.change('build', () => {
  box(m, m.root);
  const g = m.newDef('group', 'G'), h = m.newDef('group', 'H'), c = m.newDef('component', 'C');
  box(m, h); box(m, c); box(m, g, 300);
  for (const f of g.faces.values()) f.color = '#ff0000';
  ids.g = m.place(m.root, g.id, I(1000));
  ids.h1 = m.place(g, h.id, I(0)); ids.h2 = m.place(g, h.id, I(500)); g.insts.get(ids.h2).hidden = true;
  ids.c1 = m.place(m.root, c.id, I(2000)); ids.c2 = m.place(m.root, c.id, I(3000));
  m.root.insts.get(ids.g).color = '#00ff00';
  g.insts.get(ids.h1).color = '#0000ff';
  ids.gdef = g.id; ids.hdef = h.id; ids.cdef = c.id;
});
const text = JSON.stringify(m.toJSON());
const faces = (d) => [...d.faces.keys()];
const rootF = faces(m.root), gF = faces(m.def(ids.gdef)), hF = faces(m.def(ids.hdef));
const sel = (list) => list.map(([t, id]) => ({ t, id }));
const digest = (r) => (r === null ? null : r.over !== undefined ? { over: r.over } : { c: r.c, def: r.def.id, chain: r.chain.map((i) => [i.def, i.color ?? null]), dflt: r.dflt, faces: r.faces, insts: r.insts, own: [...r.own], n: r.n });
const cases = [];
const run = (name, p, s, c, max) => cases.push({ name, path: p, sel: s, c: c ?? null, max: max ?? null, r: fix(digest(max === undefined ? P.paintPreviewPlan(m, p, s, c) : P.paintPreviewPlan(m, p, s, c, max))) });
run('root faces', [], sel(rootF.slice(0, 2).map((f) => ['f', f])), '#123456');
run('root faces, no color', [], sel(rootF.map((f) => ['f', f])), null);
run('root faces, empty color', [], sel(rootF.map((f) => ['f', f])), '');
run('a group', [], sel([['i', ids.g]]), '#abcdef');
run('a component', [], sel([['i', ids.c1]]), '#abcdef');
run('both components', [], sel([['i', ids.c1], ['i', ids.c2]]), '#abcdef');
run('mixed', [], sel([['i', ids.c1], ['f', rootF[0]], ['i', ids.g]]), '#abcdef');
run('inside the group', [ids.g], sel(gF.map((f) => ['f', f])), '#101010');
run('inside the group, a placement', [ids.g], sel([['i', ids.h1]]), '#101010');
run('inside the group, hidden placement', [ids.g], sel([['i', ids.h2]]), '#101010');
run('two deep', [ids.g, ids.h1], sel(hF.map((f) => ['f', f])), '#202020');
run('nothing', [], [], '#abcdef');
run('a face that is not there', [], sel([['f', 99999]]), '#abcdef');
run('a placement that is not there', [], sel([['i', 99999]]), '#abcdef');
run('other kinds', [], sel([['e', rootF[0]], ['v', 1]]), '#abcdef');
run('a path that is not there', [99999], sel([['f', 1]]), '#abcdef');
run('a path through a missing placement', [ids.g, 99999], sel([['f', 1]]), '#abcdef');
run('over at once', [], sel([['i', ids.g]]), '#abcdef', 3);
run('over from faces', [], sel(rootF.map((f) => ['f', f])), '#abcdef', 2);
run('over on the second', [], sel([['i', ids.c1], ['i', ids.c2]]), '#abcdef', 8);
run('just enough', [], sel([['i', ids.c1]]), '#abcdef', 6);
run('nothing allowed', [], sel([['i', ids.c1]]), '#abcdef', 0);
fs.writeFileSync(process.argv[2], JSON.stringify(fix({ text, ids, rootF, gF, hF, cases })));

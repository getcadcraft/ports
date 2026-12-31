// MC_APP=<modelcraft-0.17.0>/app node o_shelf_cut.mjs <out.json>
// shapes-shelf-cut.js (0.17.0) on real Models: isCutter for every shelf shape id, markCutter on a placed cutter and on a plain shape, and
// cutSplit on four selections (a cutter and a solid; a cutter alone; solids only; the cutter's shape unknown).
import fs from 'node:fs';
import path from 'node:path';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const { Model } = await import(path.resolve(A + 'model.js'));
const SS = await import(path.resolve(A + 'shapes-shelf.js'));
const B = await import(path.resolve(A + 'beginner.js'));
const C = await import(path.resolve(A + 'shapes-shelf-cut.js'));
const ids = SS.SHAPES ? SS.SHAPES.map((s) => s.id) : [...SS.shapeIds()];
const out = { ids: ids.map((id) => [id, SS.isCutter(id)]), nope: SS.isCutter('nothing') };
const m = new Model();
const ctx = m.defs.get('root');
const mk = (id, shapeId, at) => {
  let iid;
  m.change('s', () => { const d = B.buildShape(m, 'box', id); if (shapeId) d.shape = { id: shapeId, sizes: {}, sig: '' }; iid = m.place(ctx, d.id, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, at, 0, 0, 1]); });
  return iid;
};
const cut = mk('c', 'studHoles', 0), under = mk('u', 'studUnder', 1), solid = mk('s', 'box', 2), brick = mk('b', 'studBrick', 3);
const holes = () => [cut, under, solid, brick].map((i) => B.isHole(m, ctx.insts.get(i)));
out.before = holes();
m.change('s', () => { C.markCutter(m, ctx, solid, 'box'); C.markCutter(m, ctx, brick, 'studBrick'); });
out.afterPlain = holes();
m.change('s', () => { C.markCutter(m, ctx, cut, 'studHoles'); C.markCutter(m, ctx, under, 'studUnder'); });
out.afterCutters = holes();
const split = (s) => { const r = C.cutSplit(m, ctx, s.map((i) => [cut, under, solid, brick][i])); return r ? { solids: r.solids.length, holes: r.holes.length } : null; };
out.split = [[0, 2], [0], [2, 3], [1, 3], [0, 1, 2], [3]].map((s) => [s, split(s)]);
fs.writeFileSync(process.argv[2], JSON.stringify(out));
console.log(JSON.stringify(out).slice(0, 600));

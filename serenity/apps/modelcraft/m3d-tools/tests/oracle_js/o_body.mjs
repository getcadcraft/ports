// MC_APP=<modelcraft-0.17.0>/app node o_body.mjs <out.json>   (writes data/render_mc_body_017_oracle.json)
// render-mc.js bodyClosed of ModelCraft 0.17.0. The file imports three.js, so its two lines are run as written here, on the real model.js (meshDef, solidProblems):
//   bodyClosed(def) = def.mesh ? def.rendered.info().closed : (p = solidProblems(def), !p.holes.length && !p.extra.length)
// seven bodies made by meshDef: closed, a face short, a face on an edge that has two, two boxes, a box and an open one, a lone square.
import fs from 'node:fs';
import path from 'node:path';
const APP = path.resolve(process.env.MC_APP || './app');
const M = await import(path.join(APP, 'model.js'));
const bodies = [{"name":"closed","quads":[[[0,0,0],[0,1,0],[1,1,0],[1,0,0]],[[0,0,1],[1,0,1],[1,1,1],[0,1,1]],[[0,0,0],[1,0,0],[1,0,1],[0,0,1]],[[0,1,0],[0,1,1],[1,1,1],[1,1,0]],[[0,0,0],[0,0,1],[0,1,1],[0,1,0]],[[1,0,0],[1,1,0],[1,1,1],[1,0,1]]]},{"name":"one face short","quads":[[[0,0,1],[1,0,1],[1,1,1],[0,1,1]],[[0,0,0],[1,0,0],[1,0,1],[0,0,1]],[[0,1,0],[0,1,1],[1,1,1],[1,1,0]],[[0,0,0],[0,0,1],[0,1,1],[0,1,0]],[[1,0,0],[1,1,0],[1,1,1],[1,0,1]]]},{"name":"top missing","quads":[[[0,0,0],[0,1,0],[2,1,0],[2,0,0]],[[0,0,0],[2,0,0],[2,0,1],[0,0,1]],[[0,1,0],[0,1,1],[2,1,1],[2,1,0]],[[0,0,0],[0,0,1],[0,1,1],[0,1,0]],[[2,0,0],[2,1,0],[2,1,1],[2,0,1]]]},{"name":"three faces on an edge","quads":[[[0,0,0],[0,1,0],[1,1,0],[1,0,0]],[[0,0,1],[1,0,1],[1,1,1],[0,1,1]],[[0,0,0],[1,0,0],[1,0,1],[0,0,1]],[[0,1,0],[0,1,1],[1,1,1],[1,1,0]],[[0,0,0],[0,0,1],[0,1,1],[0,1,0]],[[1,0,0],[1,1,0],[1,1,1],[1,0,1]],[[0,0,0],[1,0,0],[1,-1,-1],[0,-1,-1]]]},{"name":"two boxes","quads":[[[0,0,0],[0,1,0],[1,1,0],[1,0,0]],[[0,0,1],[1,0,1],[1,1,1],[0,1,1]],[[0,0,0],[1,0,0],[1,0,1],[0,0,1]],[[0,1,0],[0,1,1],[1,1,1],[1,1,0]],[[0,0,0],[0,0,1],[0,1,1],[0,1,0]],[[1,0,0],[1,1,0],[1,1,1],[1,0,1]],[[3,0,0],[3,2,0],[4,2,0],[4,0,0]],[[3,0,1],[4,0,1],[4,2,1],[3,2,1]],[[3,0,0],[4,0,0],[4,0,1],[3,0,1]],[[3,2,0],[3,2,1],[4,2,1],[4,2,0]],[[3,0,0],[3,0,1],[3,2,1],[3,2,0]],[[4,0,0],[4,2,0],[4,2,1],[4,0,1]]]},{"name":"a box and an open one","quads":[[[0,0,0],[0,1,0],[1,1,0],[1,0,0]],[[0,0,1],[1,0,1],[1,1,1],[0,1,1]],[[0,0,0],[1,0,0],[1,0,1],[0,0,1]],[[0,1,0],[0,1,1],[1,1,1],[1,1,0]],[[0,0,0],[0,0,1],[0,1,1],[0,1,0]],[[1,0,0],[1,1,0],[1,1,1],[1,0,1]],[[3,0,0],[3,2,0],[4,2,0],[4,0,0]],[[3,0,1],[4,0,1],[4,2,1],[3,2,1]],[[3,0,0],[4,0,0],[4,0,1],[3,0,1]],[[3,2,0],[3,2,1],[4,2,1],[4,2,0]],[[3,0,0],[3,0,1],[3,2,1],[3,2,0]]]},{"name":"a lone square","quads":[[[0,0,0],[0,1,0],[1,1,0],[1,0,0]]]}];
const model = new M.Model();
const out = bodies.map((b) => {
  let closed;
  model.change('x', (m) => { const def = M.meshDef(m, b.quads, b.name, 'group', []); const p = M.solidProblems(def); closed = !p.holes.length && !p.extra.length; });
  return { name: b.name, quads: b.quads, closed };
});
fs.writeFileSync(process.argv[2], JSON.stringify(out));

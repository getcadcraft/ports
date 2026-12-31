// DC_APP=<0.17.0 app folder> DC_KEYONLY=1 node --import ./reg.mjs o_recog2.mjs <out.json> <cases.json>   (cases.json: the file to be remade, or any array of {name, text})
// loose-joints.js looseJoints and recognize.js recognizeJoints of 0.17.0 on frames of moment connections (flange plates and a web tab, level and sloped), shear
// tabs on a column's web and at sloped beams, and tubes with a plate in their end bolted to a gusset, taken apart into plates, holes and bolts. The models are
// the `text` of each case (the step that took the connections apart is not kept: its result is the input here); `joints` and `recog` are made fresh.
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const M = await import(path.join(A, 'model.js'));
const { build } = await import(path.join(A, 'build.js'));
const { markParts } = await import(path.join(A, 'marks.js'));
const { looseJoints } = await import(path.join(A, 'loose-joints.js'));
const { recognizeJoints } = await import(path.join(A, 'recognize.js'));
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const cases = JSON.parse(fs.readFileSync(process.argv[3], 'utf8'));
const out = cases.map((c) => {
  const m = new M.Model(M.emptyState('x'));
  m.load(c.text);
  const built = build(m.state), marks = markParts(built, { tol: 1 });
  const joints = looseJoints(built, marks).map((j) => ({ id: j.id, type: j.type, parts: j.parts.map((p) => p.id), plates: j.plates.map((p) => p.id), bolts: j.bolts.map((b) => ({ loose: b.loose, grip: b.grip, d: b.d, length: b.length, head: b.head })) }));
  return { name: c.name, text: c.text, joints, recog: recognizeJoints(m.state, built, marks) };
});
fs.writeFileSync(process.argv[2], JSON.stringify(J(out)));

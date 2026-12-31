// DC_APP=<0.17.0 app folder> DC_TMP=<scratch folder> DC_KEYONLY= node --import ./reg.mjs o_draw_helpers.mjs <out.json> ../data/solidview_017_a.json ../data/solidview_017_b.json ../data/solidview_017_c.json
// drawings.js of 0.17.0 (wsz, weldLook, weldWords, rolledBand: not exported, the file is copied with its names exported; holeSpot) for every part and weld of the ten models
// of the three solidview files. i18n is the echo stub (key#[["name","value"]]); the mark of a part is `M` and its place in the build; rolledBand is seen in plan and
// in elevation, over the whole part and over the stretch from a fifth to seven tenths of it (a rolled part only).
import fs from 'node:fs';
import path from 'node:path';
import { expose } from './expose.mjs';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const M = await import(path.join(A, 'model.js'));
const { build } = await import(path.join(A, 'build.js'));
const H = await import(path.join(A, 'drawings.js'));
const D = await expose('drawings.js', ['wsz', 'weldLook', 'weldWords', 'rolledBand'], 'drawh');
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const cases = process.argv.slice(3).flatMap((f) => JSON.parse(fs.readFileSync(f, 'utf8')));
const out = cases.map((c) => {
  const m = new M.Model(M.emptyState('x'));
  m.load(c.text);
  const built = build(m.state);
  const marks = { partMark: new Map(built.parts.map((p, i) => [p.id, 'M' + (i + 1)])) };
  const spots = [];
  let nHoles = 0;
  for (const p of built.parts) p.holes.forEach((h, i) => { spots.push({ part: p.id, i, spot: H.holeSpot(p.profile, h) }); nHoles++; });
  const welds = built.welds.map((w) => ({ look: D.weldLook(w), words: D.weldWords(w, marks), size: D.wsz(w.size) }));
  const bands = [];
  for (const p of built.parts) {
    if (!p.curve) continue;
    for (const view of ['plan', 'elev']) {
      const P = view === 'plan' ? (q) => [q[0], q[1]] : (q) => [q[0], q[2]];
      for (const [a, b] of [[0, p.length], [p.length * 0.2, p.length * 0.7]]) bands.push({ part: p.id, view, a, b, band: D.rolledBand(p, a, b, P) });
    }
  }
  return { name: c.name, text: c.text, spots, welds, bands, nHoles };
});
fs.writeFileSync(process.argv[2], JSON.stringify(J(out)));

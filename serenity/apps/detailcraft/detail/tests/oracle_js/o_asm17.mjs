// DC_APP=<0.17.0 app folder> DC_TMP=<a scratch folder> [DC_FULL=<file for every sheet's items>] node --import ./reg.mjs o_asm17.mjs ../data/drawings_asm17_oracle.json
// (with DC_EN=<0.17.0 app>/lang/en.json and DC_LANG_DIRS=<the en.json files of the Rust catalogs, joined by :>, as o_views17.mjs)
// assemblySheet of drawings.js of 0.17.0 on the models of the 0.17 oracle data (marks_017, conn_017, gusset_017: their saved texts), each assembly of each model
// on a sheet whose paper, dimension style, units, edge welds and asmDims / asm3d / hiddenLines change from sheet to sheet. Per sheet: the number of items, a
// hash of all of them at 1/1000 mm, sums of their coordinates, every text, the welds and the extents; for a spread sample the items themselves.
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/')) + '/';
const L = (f) => import(A + f);
// drawings.js with its module settings made reachable
const src = fs.readFileSync(A + 'drawings.js', 'utf8');
const fixed = src.replace(/(from\s+|import\s*\(\s*)(['"])(\.{1,2}\/[^'"]+)\2/g, (m, a, q, p) => a + q + path.resolve(A, p) + q);
const out = path.join(path.resolve(process.env.DC_TMP || './tmp-expose'), 'asm17__drawings.js');
fs.mkdirSync(path.dirname(out), { recursive: true });
fs.writeFileSync(out, fixed + '\nexport function setAsm(d, a3, h) { ASM_DIMS = d; ASM_3D = a3; HIDDEN = h; }\nexport { usePaper };\n');
const D = await import(out + '?v=' + Math.random());
const { readModel } = await L('model.js'); const { build } = await L('build.js'); const { markParts } = await L('marks.js');
const { withDims } = await L('dim-style.js'); const U = await L('sheet-units.js'); const { cleanEdgeWeld } = await L('edge-weld.js');
const here = path.dirname(new URL(import.meta.url).pathname);
const data = (f) => JSON.parse(fs.readFileSync(path.join(here, '..', 'data', f)));
const models = [
  ...data('marks_017_oracle.json').map((c) => ['marks:' + c.name, c.text]),
  ...data('conn_017_oracle.json').map((c, i) => ['conn' + i + ':' + c.name, c.text]),
  ...data('gusset_017_oracle.json').map((c, i) => ['gusset' + i + ':' + c.name, c.text]),
];
const num = (v) => (Number.isFinite(v) ? v : String(v));
const q3 = (v) => (Number.isFinite(v) ? Math.round(v * 1000) / 1000 + 0 : String(v));
let h32 = 0x811c9dc5;
const mix = (s) => { for (let i = 0; i < s.length; i++) { h32 ^= s.charCodeAt(i); h32 = Math.imul(h32, 0x01000193) >>> 0; } };
function digest(items) {
  h32 = 0x811c9dc5;
  let sx = 0, sy = 0; const texts = [];
  const comp = items.map((it) => {
    if (it.k === 'text') { texts.push(it.s); if (!it.ref) { sx += it.x; sy += it.y; } return ['t', it.s, q3(it.x), q3(it.y), q3(it.h), it.align, q3(it.rot), it.bold ? 1 : 0, ...(it.ref ? ['r'] : [])]; }
    if (it.k === 'circle') { if (!it.ref) { sx += it.c[0]; sy += it.c[1]; } return ['c', q3(it.c[0]), q3(it.c[1]), q3(it.r), q3(it.w), it.dash ? it.dash.map(q3) : 0, it.fill ? 1 : 0, ...(it.ref ? ['r'] : [])]; }
    if (!it.ref) for (const p of it.pts) { sx += p[0]; sy += p[1]; }
    return ['p', it.pts.flatMap((p) => [q3(p[0]), q3(p[1])]), q3(it.w), it.dash ? it.dash.map(q3) : 0, it.closed ? 1 : 0, it.fill ? 1 : 0, ...(it.ref ? ['r'] : [])];
  });
  // the 3D view (the items marked ref) apart: its lines come from solidview.js, hidden-line removal at 1/1000 mm
  const flat = comp.filter((c) => c[c.length - 1] !== 'r'), view = comp.filter((c) => c[c.length - 1] === 'r');
  for (const c of flat) mix(JSON.stringify(c));
  const hash = h32; h32 = 0x811c9dc5;
  for (const c of view) mix(JSON.stringify(c));
  return { n: items.length, nref: view.length, hash, hash3d: h32, sx: num(sx), sy: num(sy), texts, comp };
}
const sheets = [], full = [];
const variants = [
  { paper: 'A3', units: 'mm' }, { paper: 'A3', units: 'mm' },
  { paper: 'A1', units: 'mm', plates: true }, { paper: 'A4', units: 'mm', dims: { style: 'running' } },
  { paper: 'A3', units: 'mm', edge: true }, { paper: 'A2', units: 'ftin', no3d: true, nohidden: true, dims: { holes: false, h: 3 } },
  { paper: 'A3', units: 'mm', dims: { edges: false, heights: false, overall: false } },
];
let counter = 0;
for (const [name, text] of models) {
  let state; try { state = readModel(text).state; } catch (e) { continue; }
  let built, marks;
  try { built = build(state); marks = markParts(built); } catch (e) { continue; }
  const plates = built.parts.filter((p) => p.type === 'plate' || p.profile?.kind === 'PL').map((p) => p.id);
  const edgeRaw = plates.slice(0, 6).flatMap((id, k) => [{ on: id, edge: k % 4, from: 0, length: 40 + 10 * k, size: 6, side: k % 2 ? 'far' : 'near' }, { on: id, edge: 0, from: 5, length: 30, size: 5, side: 'near' }]);
  const edgeWelds = edgeRaw.map(cleanEdgeWeld).filter(Boolean).map((w, k) => ({ id: 'e' + k, ...w }));
  for (const [i, row] of marks.assemblies.entries()) {
    const v = variants[counter++ % variants.length];
    U.setSheetUnits(v.units); D.usePaper(v.paper, 'corner'); D.setAsm(v.plates ? 'plates' : 'all', !v.no3d, !v.nohidden);
    let res = { name, i, mark: row.mark, v, edge: v.edge ? edgeWelds.length : 0 };
    try {
      const run = () => D.assemblySheet(built, marks, row, i, v.edge ? edgeWelds : []);
      const sh = v.dims ? withDims(v.dims, run) : run();
      const dg = digest(sh.S.items);
      const G = sh.asm;
      Object.assign(res, { id: sh.id, title: sh.title, scale: sh.scale, ...dg, comp: undefined, welds: sh.S.welds.length, dims: sh.S.dims.length, regions: sh.S.regions.length, groups: sh.S.track.groups.length, taken: sh.S.taken.length,
        ext: G.ext.map((e) => e.map(q3)), boxes: G.boxes.length, holes: G.holes.length, edgeN: G.edge.length, face: G.face ? 1 : 0, labels: sh.S.labels.length });
      if (process.env.DC_PICK === name + '|' + i) fs.writeFileSync(process.env.DC_PICK_OUT, JSON.stringify(dg.comp));   // one sheet's items, for finding what differs
      if (counter % 29 === 1) full.push({ name, i, v, items: dg.comp, labels: sh.S.labels, welds: sh.S.welds.map((w) => [q3(w.x), q3(w.y), w.size]) });
    } catch (e) { res.error = String(e.message).slice(0, 200); }
    sheets.push(res);
  }
}
U.setSheetUnits('mm'); D.setAsm('all', true, true);
fs.writeFileSync(process.argv[2], JSON.stringify({ sheets, full }));
if (process.env.DC_FULL) fs.writeFileSync(process.env.DC_FULL, JSON.stringify(sheets));
console.log(sheets.length, 'sheets', sheets.filter((s) => s.error).length, 'errors', full.length, 'full');

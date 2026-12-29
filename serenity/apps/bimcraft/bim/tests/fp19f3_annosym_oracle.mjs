// The Node oracle for the 0.17 parts of plan-annos.js / plan-annos-items.js that stand on dim-ends.js and anno-symbols.js: a symbol annotation
// (annoGeometry: a `paper` primitive of its family's drawing), annoItems with `paper` primitives and the project's dimension ends on angle
// dimensions, annoCurves with the paper marks at a ratio.
//   node tests/fp19f3_annosym_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const PA = await imp('plan-annos.js'), DE = await imp('dim-ends.js'), FM = await imp('family-model.js'), H = await imp('anno-heads.js'), READY = await imp('anno-symbols-ready.js');
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const line = (id, x0, y0, x1, y1) => ({ id, kind: 'line', x0: String(x0), y0: String(y0), x1: String(x1), y1: String(y1) });
const poly = (id, pts, closed, fill = 'none') => ({ id, kind: 'poly', pts: pts.map((p) => p.map(String)), closed, fill });
const circle = (id, cx, cy, r, fill = 'none') => ({ id, kind: 'circle', cx: String(cx), cy: String(cy), r: String(r), fill });
const words = (id, x, y, h, text, rot) => ({ id, kind: 'text', x: String(x), y: String(y), h: String(h), text, ...(rot !== undefined ? { rot: String(rot) } : {}) });
const rec = (key, name, category, parts, params = []) => ({ format: 'cadcraft-family', version: 1, key, name, kind: 'generic', host: 'none', base: '', category, params, solids: [], booleans: [], symbol: { mode: 'symbol', parts } });
const recipes = {};
for (const s of READY.READY_SETS[0].symbols) recipes[s.key] = READY.readyRecipe(s, (k) => k);
recipes.hd = rec('hd', 'Hd', 'annotation_head', [circle('r', 0, 0, 4), words('w', 0, 0, 3, '{Label}', 30), line('s', 4, 0, 9, 0)]);
recipes.gen = rec('gen', 'Gen', 'generic', [circle('c', 0, 0, 3)]);
recipes.txt = rec('txt', 'Txt', 'annotation_symbol', [words('a', 1, 1, 2, 'h\u00e9llo {Text}'), poly('p', [[0, 0], [2, 0], [2, 2]], false)], [{ key: 'Text', kind: 'text', value: 'dflt', instance: true }]);
const symbolGeom = (key, text) => { const r = recipes[key]; if (!r) return null; const f = FM.readFamily(r); if (!f.ok) return null; return H.headGeometry(f.family, text ? { Text: text } : {}); };
const ctx = { storey: 1, levels: [{ id: 1, name: 'Level 1', elevation: 0 }], walls: [], openings: [], columns: [], grids: [], symbolGeom };
const V = 'plan:L1', P = (p) => ({ k: 'p', p });
const base = { version: 1, view: V, storey: 1 };
const cases = [];
const sym = (extra) => ({ ...base, kind: 'symbol', p: [1000, 2000], rot: 0, family: 'ready-str-two-way', ...extra });
const specs = [sym({}), sym({ rot: 30 }), sym({ rot: -90 }), sym({ rot: 725 }), sym({ family: 'ready-str-deck-tag', text: 'Deck 150' }), sym({ family: 'ready-str-bar-mark', rot: 45, text: 'T12' }), sym({ family: 'hd', rot: 200 }), sym({ family: 'gen' }), sym({ family: 'missing' }),
  sym({ family: 'txt' }), sym({ family: 'txt', text: 'caf\u00e9' }), sym({ family: 'txt', text: '', rot: 15 }), sym({ family: 'ready-str-one-way', p: [-5.5, 0.25] })];
const opts = [{ view: V, ratio: 50, units: 'mm' }, { view: V, ratio: 100, units: 'mm', turn: 90 }, { view: V, ratio: 0, units: 'mm', turn: -45 }, { view: V, ratio: 50, units: 'mm', turn: NaN }];
const geoms = [];
for (const o of opts) for (const s of specs) { let out; try { out = clean(PA.annoGeometry(s, ctx, o)); } catch (e) { out = { $throws: true }; } cases.push({ fn: 'annoGeometry', rec: s, o: clean(o), out }); if (out && out.prims) geoms.push(out); }
// the item lists: paper primitives at a few scales, and an angle dimension with every end of the project
const ang = (r, extra = {}) => ({ ...base, kind: 'angle', mode: 'pts', refs: [P([0, 0]), P([1000, 0]), P([0, 1000])], r, ...extra });
const angGeoms = [ang(300), ang(600, { refs: [P([0, 0]), P([1000, 0]), P([-500, 800])] }), ang(400, { refs: [P([0, 0]), P([0, 1000]), P([1000, 0])] })].map((s) => PA.annoGeometry(s, ctx, { view: V, ratio: 50, units: 'mm' }));
const ENDS = [undefined, { ends: { kind: 'tick', size: 2 } }, { ends: { kind: 'arrow', size: 3 } }, { ends: { kind: 'dot' } }];
const mapOf = (sc, ox, oy, f) => (p) => [p[0] * sc + ox, f * p[1] * sc + oy];
const items = [];
for (const [ei, e] of ENDS.entries()) {
  DE.setActiveDrawing(e);
  for (const [gi, g] of [...geoms.filter((_, i) => i % 7 === 0), ...angGeoms].entries()) for (const [sc, ox, oy, fl] of [[0.02, 10, 200, -1]]) for (const paper of [undefined, 2.5]) {
    const out = clean(PA.annoItems(g.prims, mapOf(sc, ox, oy, fl), sc, paper === undefined ? {} : { paper }));
    items.push({ ends: e ?? null, prims: clean(g.prims), sc, ox, oy, fl, paper: paper ?? null, out });
  }
  for (const [gi, g] of [...geoms.filter((_, i) => i % 9 === 1), ...angGeoms].entries()) for (const ratio of [undefined, 20]) cases.push({ fn: 'annoCurves', ends: e ?? null, g: clean(g), ratio: ratio ?? null, out: clean(ratio === undefined ? PA.annoCurves(g) : PA.annoCurves(g, ratio)) });
}
DE.setActiveDrawing(undefined);
fs.writeFileSync(path.resolve(process.argv[2]), JSON.stringify({ recipes: clean(recipes), cases, items }));
console.log(cases.length, items.length, geoms.length, angGeoms.filter(Boolean).length);

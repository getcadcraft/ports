// The Node oracle for wall-adopt.js and wall-adopt-shape.js (BimCraft 0.16.0): runs the JavaScript on the fixture of the
// release's own tests/tools/bimcraft-test/wall-adopt-fixture.mjs, on edited copies of it, on its private helpers and on plain
// numbers, and writes tests/data/wall_adopt_{oracle,private_oracle,shape_oracle,write_oracle}.json. Run from anywhere:
//   node tests/wall_adopt_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.16.0 release folder>
// (the scratch folder receives one generated module, a copy of wall-adopt.js that also exports its private helpers)
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[4]);
const APP = path.join(REL, 'app');
const { adoptFixture, GUID } = await import(pathToFileURL(path.join(REL, 'tests/tools/bimcraft-test/wall-adopt-fixture.mjs')).href);
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const quiet = (fn) => { const l = console.log, w = console.warn, e = console.error; console.log = console.warn = console.error = () => {}; try { return fn(); } finally { console.log = l; console.warn = w; console.error = e; } };
(await imp('i18n.js')).init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const WebIFC = await imp('ifc/api.js');
const { IfcModel } = await imp('ifc-model.js');
const { IfcEditor } = await imp('ifc-edit.js');
const { ModelWriter } = await imp('model-write.js');
const A = await imp('wall-adopt.js');
const SH = await imp('wall-adopt-shape.js');
const out = process.argv[2];
fs.mkdirSync(out, { recursive: true });

// the private functions of wall-adopt.js: a copy with absolute imports and an export line
{
  let src = fs.readFileSync(path.join(APP, 'wall-adopt.js'), 'utf8').replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(APP, f)).href}'`);
  src += '\nexport { tidy, samePlan, sameLayers, keyOfGuid, hash, profilePoints, axisEnds };\n';
  fs.writeFileSync(path.join(process.argv[3] || '.', '_adopt_priv.mjs'), src);
}
const P = await import(pathToFileURL(path.resolve(process.argv[3] || '.', '_adopt_priv.mjs')).href);

const load = async (text) => { const eng = await IfcModel.create(WebIFC, null); quiet(() => eng.load(new TextEncoder().encode(text))); await 0; return new IfcEditor(WebIFC, eng); };
const num = (v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v);
const clean = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));

// ---------------------------------------------------------------------------------------- 1. adoptable on fixtures
const base = adoptFixture(), butt = adoptFixture({ butt: true }), tops = adoptFixture({ tops: true });
const R = (from, to) => ({ op: 'replace', from, to }), D = (contains) => ({ op: 'drop', contains });
const apply = (text, edits) => edits.reduce((t, e) => {
  if (e.op === 'drop') return t.split('\n').filter((l) => !l.includes(e.contains)).join('\n');
  if (!t.includes(e.from)) throw new Error('mutation did nothing: ' + e.from);
  return t.replace(e.from, e.to);
}, text);
const wallLine = (text, key) => text.split('\n').find((l) => l.includes("IFCWALL('") && l.includes(",'" + key + "',"));
const idOf = (line) => line.slice(1, line.indexOf('='));
const END = 'ENDSEC;\nEND-ISO';
const wa = idOf(wallLine(tops, 'W-A')), wb = idOf(wallLine(tops, 'W-B')), N = 90000;
const variants = [
  ['base', 'base', []], ['butt', 'butt', []], ['tops', 'tops', []],
  ['thin-layer', 'tops', [R(',200.,$,$,$,$,$)', ',150.,$,$,$,$,$)')]],
  ['usage-negative', 'tops', [R('.AXIS2.,.POSITIVE.,-100.,$', '.AXIS2.,.NEGATIVE.,100.,$')]],
  ['usage-axis1', 'tops', [R('.AXIS2.,.POSITIVE.,-100.,$', '.AXIS1.,.POSITIVE.,-100.,$')]],
  ['material-unnamed', 'tops', [R("IFCMATERIAL('Concrete',$,$)", "IFCMATERIAL('  ',$,$)")]],
  ['storey-not-containing', 'tops', [D('IFCRELCONTAINEDINSPATIALSTRUCTURE')]],
  ['zero-extrusion-direction', 'tops', [R('IFCDIRECTION((0.,0.,1.))', 'IFCDIRECTION((0.,0.,0.))')]],
  ['opening-trapezoid', 'tops', [R('IFCCARTESIANPOINT((900.,-200.))', 'IFCCARTESIANPOINT((950.,-200.))')]],
  ['metre-units', 'tops', [R('.MILLI.,.METRE.', '$,.METRE.')]],
  ['no-material-assoc', 'tops', [D('IFCRELASSOCIATESMATERIAL')]],
  ['not-isexternal-text', 'tops', [R("IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.T.),$)", "IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCLABEL('T'),$)")]],
  ['no-wallcommon', 'tops', [D("'Pset_WallCommon'")]],
  ['pinned', 'tops', [R(END, `#${N}=IFCPROPERTYSINGLEVALUE('Pinned',$,IFCBOOLEAN(.T.),$);\n#${N + 1}=IFCPROPERTYSET('0Pin0000000000000001',$,'CadCraft_Pin',$,(#${N}));\n#${N + 2}=IFCRELDEFINESBYPROPERTIES('0Pin0000000000000002',$,$,$,(#${wa}),#${N + 1});\n${END}`)]],
  ['aggregates', 'tops', [R(END, `#${N}=IFCRELAGGREGATES('0Agg00000000000000001',$,$,$,#${wa},(#${wb}));\n${END}`)]],
];
const texts = { base, butt, tops };
const walls = [1, 2, 3, 21, 22, 23, 24, 25, 26, 27, 28].map(GUID);
const guids = [...walls, GUID(11), GUID(12), GUID(31), GUID(33), GUID(99), '', 'nope'];
const cases = [];
for (const [name, from, edits] of variants) {
  const text = apply(texts[from], edits);
  const ed = await load(text), w = new ModelWriter(WebIFC, ed.api, ed.mid);
  const results = [];
  for (const g of guids) { let r; try { r = quiet(() => A.adoptable(w, g)); } catch (e) { r = { threw: String(e.message).slice(0, 80) }; } results.push({ guid: g, out: clean(r) }); }
  cases.push({ name, from, edits, results });
}
fs.writeFileSync(path.join(out, 'wall_adopt_oracle.json'), JSON.stringify({ texts, guids, cases }));

// ------------------------------------------------------------------------------------ 2. private functions on numbers
const polys = [
  [[0, 0], [10, 0], [10, 5], [0, 5]], [[0, 0], [5, 0], [10, 0], [10, 5], [0, 5]], [[0, 0], [0, 0], [10, 0], [10, 5], [0, 5], [0, 5]],
  [[0, 0], [10, 0], [10, 5], [0, 5], [0, 2.5]], [[0, 0], [10, 0], [5, 0.001]], [[0, 0], [1, 0]], [], [[0, 0], [0, 0], [0, 0], [0, 0]],
  [[0, 0], [10, 0], [10, NaN], [0, 5]], [[-5, -5], [5, -5], [5, 5], [-5, 5], [0, 5], [0, -5]],
];
const same = [];
for (const a of polys) for (const b of polys) same.push({ a, b, out: P.samePlan(a, b) });
const tidyCases = polys.map((p) => ({ in: p, out: clean(P.tidy(p)) }));
const keys = ['0AdoptFixture000000001', 'a-b c', '', 'x'.repeat(100), 'é😀z', 'ID_9', '1$2'].map((g) => ({ in: g, out: P.keyOfGuid(g) }));
const hashes = ['', 'a', '[[{"mat":"Concrete","t":200}],true]', 'é😀', 'x'.repeat(50)].map((s) => ({ in: s, out: P.hash(s) }));
const L = (m, t) => ({ mat: m, t });
const layerSets = [[[L('a', 1)], [L('a', 1)]], [[L('a', 1)], [L('a', 1.005)]], [[L('a', 1)], [L('a', 1.02)]], [[L('a', 1)], [L('b', 1)]], [[L('a', 1), L('b', 2)], [L('a', 1)]], [[], []], [[L('a', NaN)], [L('a', NaN)]]];
const sl = layerSets.map(([a, b]) => ({ a, b, out: P.sameLayers(a, b) }));
fs.writeFileSync(path.join(out, 'wall_adopt_private_oracle.json'), JSON.stringify(clean({ same, tidy: tidyCases, keys, hashes, sameLayers: sl })));

// ------------------------------------------------------------------------------------------- 3. wall-adopt-shape.js
const foot6 = [[0, -100], [6000, -100], [6000, 100], [0, 100]], foot6m = [[0, -100], [6100, -100], [5900, 100], [0, 100]];
const gab = (o, n, poly = null) => ({ o, n, poly });
const clipCases = [
  { foot: foot6, y0: -100, y1: 100, base: 0, top: 4000, clips: [gab([0, 0, 2500], [-0.5, 0, 1]), gab([6000, 0, 2500], [0.5, 0, 1])] },
  { foot: foot6m, y0: -100, y1: 100, base: 0, top: 4000, clips: [gab([0, 0, 2500], [-0.5, 0, 1], [[-500, -500], [3000, -500], [3000, 500], [-500, 500]]), gab([6000, 0, 2500], [0.5, 0, 1], [[3000, -500], [6500, -500], [6500, 500], [3000, 500]])] },
  { foot: foot6, y0: -100, y1: 100, base: 0, top: 4000, clips: [gab([0, 0, 2500], [0, 0, 1], [[-200, -500], [2000, -500], [2000, 500], [-200, 500]]), gab([0, 0, 3200], [0, 0, 1], [[2000, -500], [4000, -500], [4000, 500], [2000, 500]])] },
  { foot: foot6, y0: -100, y1: 100, base: 0, top: 4000, clips: [gab([0, 0, 3000], [0, -0.5, 1])] },
  { foot: foot6, y0: -100, y1: 100, base: 0, top: 3000, clips: [gab([5000, 0, 0], [1, 0, 0])] },
  { foot: foot6, y0: -100, y1: 100, base: 0, top: 3000, clips: [gab([0, 0, 1000], [0, 0, -1])] },
  { foot: foot6, y0: -100, y1: 100, base: 0, top: 3000, clips: [gab([0, 0, 5], [0.1, 0, 1])] },
  { foot: foot6, y0: -100, y1: 100, base: 0, top: 3000, clips: [] },
  { foot: foot6, y0: -100, y1: 100, base: 0, top: 3000, clips: [gab([0, 0, 2000], [-0.3, 0, 1]), gab([0, 0, 2400], [0.1, 0, 1])] },
  { foot: foot6, y0: -100, y1: 100, base: 200, top: 3000, clips: [gab([3000, 0, 2500], [-0.2, 0, 1], [[1000, -50], [5000, -50], [5000, 50], [1000, 50]])] },
  { foot: foot6, y0: -100, y1: 100, base: 0, top: 3000, clips: [gab([3000, 0, 2500], [NaN, 0, 1])] },
  { foot: foot6, y0: -100, y1: 100, base: 0, top: 3000, clips: [gab([3000, 0, 2500], [-0.5, 0, 1], [[0, 0], [1, 1]])] },
  { foot: [[0, -100], [3000, -100], [3000, 100], [3000.4, 100], [6000, 100], [6000, -100]], y0: -100, y1: 100, base: 0, top: 3500, clips: [gab([3000, 0, 3000], [0.3, 0, 1])] },
];
const outlineCases = [
  [[0, 0], [6000, 0], [6000, 2400], [4000, 2400], [4000, 3000], [3000, 3800], [0, 2400]],
  [[0, 0], [6000, 0], [6000, 2400], [0, 2400]], [[0, 0], [0.5, 0], [0.5, 100], [0, 100]],
  [[0, 0], [6000, 0], [6000, 3000], [3000, 1000], [0, 3000]], [[0, 0], [6000, 0], [6000, 5], [0, 5]],
  [[0, 0], [2000, 0], [2000, 1000], [4000, 1000], [4000, 0], [6000, 0], [6000, 3000], [0, 3000]],
  [[0, 0], [6000, 0], [3000, 3000]], [[0, 0], [1, 1]], [], [[0, 0], [6000, 0], [6000, 2000], [0, 2500]],
  [[0, 0], [3000, 0], [3000.5, 500], [3001, 0], [6000, 0], [6000, 3000], [0, 3000]],
  [[0, 0], [6000, 0], [6000, NaN], [0, 3000]],
];
const clipRes = clipCases.map((c) => ({ in: c, out: clean(quiet(() => { try { return SH.clippedLines(c); } catch (e) { return { threw: 1 }; } })) }));
const outRes = outlineCases.map((c) => ({ in: c, out: clean(quiet(() => { try { return SH.outlineLines(c); } catch (e) { return { threw: 1 }; } })) }));
fs.writeFileSync(path.join(out, 'wall_adopt_shape_oracle.json'), JSON.stringify(clean({ clipped: clipRes, outline: outRes })));

// ------------------------------------------------------------------------------ 4. the writing helpers, line by line
{
  const norm = (v) => (v === null || v === undefined ? null : Array.isArray(v) ? v.map(norm) : typeof v === 'object'
    ? (v.type === 5 && 'value' in v ? { h: v.value } : 'value' in v ? { t: v.name ?? null, v: norm(v.value) } : { o: 1 }) : v);
  const lineJson = (api, mid, id, fresh) => {
    let l; try { quiet(() => { l = api.GetLine(mid, id, false); }); } catch { return null; }
    if (!l) return null;
    const o = { c: l.constructor.name };
    for (const k of Object.keys(l)) if (k !== 'expressID' && k !== 'type') o[k] = k === 'GlobalId' && fresh ? '<guid>' : norm(l[k]);
    return o;
  };
  const snap = (api, mid) => { const m = new Map(); for (const id of api.GetAllLines(mid)) { const j = lineJson(api, mid, id, false); if (j) m.set(id, JSON.stringify(j)); } return m; };
  // the fixture has no FootPrint sub-context, and the first shape written makes one (see the report: the Rust writer's own
  // `sub` puts its six values in the first six places, which this file's derived attributes make wrong): give the file one
  const FP = R(END, `#${N - 1}=IFCGEOMETRICREPRESENTATIONSUBCONTEXT('FootPrint','Model',*,*,*,*,#12,$,.PLAN_VIEW.,$);\n${END}`);
  const base4 = apply(tops, [FP]);
  // a presentation layer on W-A's body representation, as a CAD export would write one
  const probe = await load(base4), pw = new ModelWriter(WebIFC, probe.api, probe.mid);
  const waId = pw.productByGuid(GUID(1)), bodyRep = A.reps(pw, probe.api.GetLine(probe.mid, waId, false)).find((r) => r.ident === 'Body').id;
  const LAYER = R(END, `#${N}=IFCPRESENTATIONLAYERASSIGNMENT('A-WALL',$,(#${bodyRep}),$);\n${END}`);
  const layered = apply(base4, [LAYER]);
  const ops = [];
  const run = async (name, text, fn) => {
    const ed = await load(text), w = new ModelWriter(WebIFC, ed.api, ed.mid);
    const before = snap(ed.api, ed.mid), top = ed.api.GetMaxExpressID(ed.mid);
    const result = quiet(() => fn(w, ed)) ?? null;
    if (result?.journal) result.journal = { created: result.journal.created, before: [...(result.journal.before?.keys?.() ?? [])] };
    const after = snap(ed.api, ed.mid), changed = {}, deleted = [];
    for (const [id, j] of after) if (before.get(id) !== j) changed[id] = id > top ? JSON.parse(j.replace(/"GlobalId":\{[^}]*\}/, '"GlobalId":"<guid>"')) : JSON.parse(j);
    for (const id of before.keys()) if (!after.has(id)) deleted.push(id);
    ops.push({ name, text: text === base4 ? 'plain' : 'layered', result: clean(result), changed, deleted: deleted.sort((a, b) => a - b) });
  };
  const idByGuid = (w, n) => w.productByGuid(GUID(n));
  const box = (id) => [[0, -100], [6000, -100], [6000, 100], [0, 100]];
  await run('sharing', base4, (w) => { const s = A.sharing(w); return { shapes: [...s.shapes].sort((a, b) => a[0] - b[0]), reps: [...s.reps].sort((a, b) => a[0] - b[0]) }; });
  await run('unshare-common', base4, (w) => w.run((w) => { A.unshare(w, idByGuid(w, 1), 'Pset_WallCommon'); }));
  await run('unshare-single-user', base4, (w) => w.run((w) => { A.unshare(w, idByGuid(w, 1), 'Maker_Data'); }));
  await run('unshare-none', base4, (w) => w.run((w) => { A.unshare(w, idByGuid(w, 1), 'Qto_WallBaseQuantities'); }));
  for (const [tag, text] of [['plain', base4], ['layered', layered]]) {
    await run('release-dress-wall-' + tag, text, (w) => w.run((w) => {
      const id = idByGuid(w, 1), line = w.api.GetLine(w.mid, id, false), item = A.reps(w, line).find((r) => r.ident === 'Body').line.Items[0].value;
      const shared = A.sharing(w), was = A.release(w, id, item, shared, [item]);
      w.setShape(id, [w.rep('body', 'Body', 'SweptSolid', [w.extrude(w.profile([[0, -100], [6000, -100], [6000, 100], [0, 100]]), 0, 3000)])]);
      A.dress(w, id, was);
      return { layers: [...was.layers], styles: was.styles.length };
    }));
  }
  await run('release-dress-opening', base4, (w) => w.run((w) => {
    const holes = [...w.hostIndex().voids.get(idByGuid(w, 1))], id = holes[0], line = w.api.GetLine(w.mid, id, false);
    const item = A.reps(w, line).find((r) => r.ident === 'Body').line.Items[0].value;
    const was = A.release(w, id, item, A.sharing(w), [item]);
    w.setShape(id, [w.rep('body', 'Body', 'SweptSolid', [w.extrude(w.profile([[0, -200], [900, -200], [900, 200], [0, 200]]), 0, 2100)])]);
    A.dress(w, id, was);
  }));
  await run('release-only-shared-shape', base4, (w) => w.run((w) => {   // two products on one shape: the shape stays
    const a = idByGuid(w, 1), b = idByGuid(w, 2), la = w.touch(b), shapeA = w.api.GetLine(w.mid, a, false).Representation;
    la.Representation = shapeA; w.write(la);
    const item = A.reps(w, w.api.GetLine(w.mid, a, false)).find((r) => r.ident === 'Body').line.Items[0].value;
    A.release(w, a, item, A.sharing(w), [item]);
  }));
  await run('hang-window-under-wall-b', base4, (w) => w.run((w) => {
    const win = w.api.GetLine(w.mid, idByGuid(w, 12), false).ObjectPlacement.value, parent = w.api.GetLine(w.mid, idByGuid(w, 2), false).ObjectPlacement.value;
    const M = Array.from(w.api.GetWorldTransformMatrix(w.mid, win)); M[12] *= w.unitMm; M[13] *= w.unitMm; M[14] *= w.unitMm;
    A.hang(w, win, parent, M);
    return { win, parent, M };
  }));
  fs.writeFileSync(path.join(out, 'wall_adopt_write_oracle.json'), JSON.stringify({ texts: { plain: { from: 'tops', edits: [FP] }, layered: { from: 'tops', edits: [FP, LAYER] } }, ops }));
}
console.log('ok', cases.length, 'variants');

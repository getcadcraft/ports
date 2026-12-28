// The Node oracle for the 0.17 additions to wall-adopt.js (BimCraft 0.17.0): sharing's shared placements, typePlan, joinCheck and
// adoptPlan (with model-walls.js readWalls / readJoinRecords on the walls the tools made). Writes tests/data/wall_adopt_more_oracle.json.
//   node tests/wall_adopt_more_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet, R, D, apply, END } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp, load, ModelWriter, fixtures } = B;
const { adoptFixture, GUID } = fixtures;
const A = await imp('wall-adopt.js'), MW = await imp('model-walls.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
// the private functions of wall-adopt.js: a copy with absolute imports and an export line
import { pathToFileURL } from 'node:url';
{
  const src = fs.readFileSync(path.join(B.APP, 'wall-adopt.js'), 'utf8').replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(B.APP, f)).href}'`) + '\nexport { writeType, typePlan, joinCheck, thicker };\n';
  fs.writeFileSync(path.join(process.argv[3], '_adopt_priv17.mjs'), src);
}
const P = await import(pathToFileURL(path.resolve(process.argv[3], '_adopt_priv17.mjs')).href);

const texts = { base: adoptFixture(), butt: adoptFixture({ butt: true }), tops: adoptFixture({ tops: true }) };
// a copy of `text` with the walls `guids` adopted by the 0.17 code itself (the file as the tools leave it)
const adopted = async (text, guids) => {
  const ed = await load(text), w = new ModelWriter(B.WebIFC, ed.api, ed.mid);
  const r = quiet(() => w.run((w) => A.adoptWallsIn(w, guids, { allowNone: true })));
  if (!r.converted.length) console.error('NOT ADOPTED', guids.length, JSON.stringify(r.refused));
  if (!r.converted.length) return text;   // (nothing came out of the join check: the file stays as it was)
  return new TextDecoder().decode(ed.save());
};
const idOfLine = (text, key) => { const l = text.split('\n').find((x) => x.includes("IFCWALL('") && x.includes(",'" + key + "',")); return l.slice(1, l.indexOf('=')); };
const edits = {
  thin: [R(',200.,$,$,$,$,$)', ',150.,$,$,$,$,$)')],
  typeless: [D('IFCRELDEFINESBYTYPE')],
  usageNeg: [R('.AXIS2.,.POSITIVE.,-100.,$', '.AXIS2.,.NEGATIVE.,100.,$')],
  nonExterior: [R("IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.T.),$)", "IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.F.),$)")],
};
const T = { ...texts };
T.baseAB = await adopted(texts.base, [GUID(1), GUID(2)]);
T.buttA = await adopted(texts.butt, [GUID(1)]);
T.buttB = await adopted(texts.butt, [GUID(2)]);
T.topsG = await adopted(texts.tops, [GUID(21), GUID(22), GUID(23)]);
T.topsST = await adopted(texts.tops, [GUID(24), GUID(25)]);
// the files that are a small edit of another are stored as that edit
const D2 = {};   // name → { from, edits }
const derive = (name, from, list) => { D2[name] = { from, edits: list }; T[name] = apply(T[from], list); };
derive('topsGthin', 'topsG', edits.thin);
derive('baseTypeless', 'base', edits.typeless);
T.baseTypelessAB = await adopted(T.baseTypeless, [GUID(1), GUID(2)]);
derive('baseABthin', 'baseAB', edits.thin);
derive('baseAnonExt', 'base', edits.nonExterior);
derive('baseNeg', 'base', edits.usageNeg);
derive('baseABneg', 'baseAB', edits.usageNeg);
derive('topsTypeless', 'tops', edits.typeless);
const typePset = (hasProps) => [R("'Concrete 200',$,$,$,$,$,$,.STANDARD.)", "'Concrete 200',$,$,(#95001),$,$,$,.STANDARD.)"), R(END, `#95001=IFCPROPERTYSET('0TypePs0000000000001',#4,'CadCraft_WallType',$,(${hasProps}));\n${END}`)];
derive('topsTypePset', 'tops', typePset(''));
T.topsTypelessG = await adopted(T.topsTypeless, [GUID(21), GUID(22)]);
// a join record the file holds (our own name), and ones another program wrote
const wa = '#' + idOfLine(T.baseAB, 'W-A'), wb = '#' + idOfLine(T.baseAB, 'W-B');
const joinRec = (name) => R(END, `#95000=IFCRELCONNECTSPATHELEMENTS('0Join0000000000000001',#4,'${name}',$,$,${wa},${wb},(),(),.ATSTART.,.ATSTART.);\n${END}`);
derive('baseJoinStyle', 'baseAB', [joinRec('CadCraft join L butt 2')]);
derive('baseForeignJoin', 'baseAB', [joinRec('Other')]);
derive('baseStale', 'baseAB', [R(joinRec('x').from, joinRec('CadCraft join T').to.replace('.ATSTART.,.ATSTART.', '.ATPATH.,.ATSTART.'))]);
// rows the readers handle that the fixture's own walls never carry: a taper, a bulge, switched-off ends, options, stacks, a host tie, a half wall
{
  let n = 96000;
  const psetLine = (text, wallId) => { const l = text.split('\n').find((x) => x.includes("'CadCraft_Wall',$,(") ); return l; };
  const wallPset = (text, key) => {   // the CadCraft_Wall pset of the wall `key` and its line
    const rel = text.split('\n').find((x) => x.includes('IFCRELDEFINESBYPROPERTIES') && x.includes('(' + '#' + idOfLine(text, key) + ')'));
    const sets = text.split('\n').filter((x) => x.includes("'CadCraft_Wall',$,("));
    for (const l of sets) { const id = l.slice(0, l.indexOf('=')); if (text.split('\n').some((x) => x.includes('IFCRELDEFINESBYPROPERTIES') && x.includes('#' + idOfLine(text, key) + ',') === false && x.includes(id + ')') && x.includes('(#' + idOfLine(text, key) + ')'))) return l; }
    throw new Error('no CadCraft_Wall of ' + key + String(rel));
  };
  const v = (x) => (typeof x === 'number' ? `IFCREAL(${Number.isInteger(x) ? x + '.' : x})` : `IFCLABEL('${x}')`);
  const props = (rows) => rows.map(([k, x]) => { const id = '#' + (++n); return [id, `${id}=IFCPROPERTYSINGLEVALUE('${k}',$,${v(x)},$);`]; });
  // more rows on the wall's own CadCraft_Wall set
  const widen = (text, key, rows) => {
    const l = wallPset(text, key), ps = props(rows);
    return [R(l, l.replace(/\)\);$/, ',' + ps.map((p) => p[0]).join(',') + '));')), R(END, ps.map((p) => p[1]).join('\n') + '\n' + END)];
  };
  // a new set on a wall
  const fresh = (name, owner, rows, onProject = false) => {
    const ps = props(rows), setId = '#' + (++n), relId = '#' + (++n);
    return [R(END, ps.map((p) => p[1]).join('\n') + `\n${setId}=IFCPROPERTYSET('0P${String(n).padStart(20, '0')}',#4,'${name}',$,(${ps.map((p) => p[0]).join(',')}));\n${relId}=IFCRELDEFINESBYPROPERTIES('0R${String(n).padStart(20, '0')}',#4,$,$,(${owner}),${setId});\n` + END)];
  };
  const A = '#' + idOfLine(T.baseAB, 'W-A'), Bw = '#' + idOfLine(T.baseAB, 'W-B'), PROJ = '#' + T.baseAB.split('\n').find((x) => x.includes('=IFCPROJECT(')).slice(1).split('=')[0];
  derive('wallsTaper', 'baseAB', [...widen(T.baseAB, 'W-A', [['ThicknessStart', 150], ['ThicknessEnd', 250], ['TaperFixed', 'right']]), ...widen(T.baseAB, 'W-B', [['ThicknessStart', 5], ['ThicknessEnd', 250]])]);
  derive('wallsBulge', 'baseAB', [...widen(T.baseAB, 'W-A', [['Bulge', 0.5]]), ...widen(T.baseAB, 'W-B', [['ThicknessStart', 150], ['ThicknessEnd', 250], ['Bulge', -0.3]])]);
  derive('wallsMisc', 'baseAB', [...widen(T.baseAB, 'W-A', [['JoinOff', 'ab'], ['Justification', 'left'], ['Profile', '{"top":[[0,1000]]}'], ['AttachTop', 'abc'], ['ShowOn', 'all'], ['ShowAs', 'lighter']]),
    ...widen(T.baseAB, 'W-B', [['JoinOff', 'a'], ['Justification', 'bogus']]),
    ...fresh('CadCraft_DesignOption', A, [['Set', 'S1'], ['Option', 'A']]), ...fresh('CadCraft_DesignOption', Bw, [['Set', 'S1'], ['Option', 'B']]),
    ...fresh('CadCraft_DesignOptions', PROJ, [['S1', '{"options":["A","B"],"primary":"B"}']]),
    ...fresh('CadCraft_HalfWall', Bw, [['Run', 'x'], ['RoomBounding', 'true'], ['Cap', 'T'], ['CapThickness', 50]]),
    ...fresh('CadCraft_Keynote', A, [['Key', '03 30 00']]),
    ...fresh('CadCraft_FinishWall', Bw, [['Host', GUID(1)], ['HostSide', 1], ['HostGap', 20], ['HostStart', 10], ['HostDir', -1]])]);
  derive('wallsStack', 'baseAB', [...fresh('CadCraft_WallStack', A, [['Stack', 's1'], ['Type', 'x'], ['Step', 0], ['Steps', 2]]), ...fresh('CadCraft_WallStack', Bw, [['Stack', 's1'], ['Type', 'x'], ['Step', 1], ['Steps', 2]])]);
  derive('wallsStackPart', 'baseAB', [...fresh('CadCraft_WallStack', A, [['Stack', 's1'], ['Type', 'x'], ['Step', 0], ['Steps', 2]])]);
}
// a shared placement: two walls on one
{
  const plOf = (t, key) => { const l = t.split('\n').find((x) => x.includes("IFCWALL('") && x.includes(",'" + key + "',")); return l.split(',')[5]; };
  const pa = plOf(texts.base, 'W-A'), pb = plOf(texts.base, 'W-B');
  derive('baseSharedPl', 'base', [R(`'W-B',$,$,${pb},`, `'W-B',$,$,${pa},`)]);
}

for (const f of ['baseAB', 'wallsMisc', 'wallsStack', 'wallsTaper', 'wallsBulge']) derive(f + 'NoJoin', f, [D('IFCRELCONNECTSPATHELEMENTS')]);
// syncJoins, one change on each
const syncNames = ['baseAB', 'baseABNoJoin', 'wallsMiscNoJoin', 'wallsMisc', 'wallsStackNoJoin', 'wallsStack', 'wallsTaperNoJoin', 'wallsBulgeNoJoin', 'baseStale', 'baseForeignJoin', 'baseJoinStyle', 'topsG', 'baseSharedPl'];
const syncOps = [];
for (const n of syncNames) syncOps.push(await B.runOp('sync-' + n, T[n], (w) => MW.syncJoins(w, MW.readWalls(w)), { text: n }));

// writeType: the plan's walls, one after the other in one change
const typeOps = [];
for (const [n, gs] of [['base', [1, 2]], ['butt', [1, 2]], ['tops', [21, 22, 23]], ['tops', [24, 25]], ['topsTypeless', [21, 22, 24]], ['topsTypelessG', [24]], ['topsG', [24]], ['baseNeg', [1, 2]], ['baseAnonExt', [1, 2]], ['topsTypePset', [21]]]) {
  typeOps.push(await B.runOp('type-' + n + '-' + gs.join('.'), T[n], (w) => { const p = A.adoptPlan(w, gs.map(GUID)); return { keys: p.convert.map((c) => P.writeType(w, c)), n: p.convert.length }; }, { text: n, guids: gs.map(GUID) }));
}
// thicker: a converted wall made another thickness
const thickOps = [];
for (const n of ['baseAB', 'topsG', 'topsTypelessG', 'base', 'wallsTaper', 'baseTypelessAB']) {
  const ed = await load(T[n]), w = new ModelWriter(B.WebIFC, ed.api, ed.mid);
  const guids = [...MW.readWalls(w).map((x) => x.guid), GUID(3), 'nope'];
  for (const g of guids) for (const mm of [250, 200, 200.04, 150, 1999.96, 2000.04, 2001, 10, 199.9, 1000.55, NaN]) {
    thickOps.push(await B.readOp('thick-' + n, T[n], (w) => P.thicker(w, g, mm), { text: n, guid: g, mm: Number.isNaN(mm) ? 'nan' : mm }));
  }
}

const all = [1, 2, 3, 21, 22, 23, 24, 25, 26, 27, 28].map(GUID);
const proj = (p) => ({
  convert: p.convert.map((c) => ({ guid: c.guid, id: c.id, name: c.name, storey: c.storey, a: c.a, b: c.b, len: c.len, t: c.t, height: c.height, base: c.base, foot: c.foot, extSide: c.extSide, justification: c.justification, exterior: c.exterior, typeId: c.typeId ?? null,
    set: c.set ?? null, lp: c.lp, itemId: c.itemId, items: c.items, layers: c.layers, profile: c.profile ?? null, off: c.off, type: { key: c.type.key, have: !!c.type.have, typeId: c.type.typeId ?? null, recipe: c.type.recipe ?? null } })),
  refused: p.refused, already: p.already,
});
const walls17 = (rows) => rows.map((x) => ({ guid: x.guid, storey: x.storey, a: x.a, b: x.b, len: x.len, t: x.t, z: x.z, bulge: x.bulge, justification: x.justification, joinOff: x.joinOff, ts: x.ts ?? null, te: x.te ?? null, fix: x.fix ?? null, height: x.height, typeKey: x.typeKey, extSide: x.extSide, mark: x.mark ?? null,
  referenceIssue: x.referenceIssue, hasAssembly: !!x.assembly, opt: x.opt ?? null, stackMark: x.stackMark ?? null, hostTie: x.hostTie ?? null, joins: x.joins ?? null, half: x.half ?? null, shape: x.shape ?? null, keynote: x.keynote ?? null, taperIssue: x.taperIssue ?? null, showOn: x.showOn ?? null, showAs: x.showAs ?? null }));
const cases = [];
for (const [name, text] of Object.entries(T)) {
  const ed = await load(text), w = new ModelWriter(B.WebIFC, ed.api, ed.mid);
  const run = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message).slice(0, 120) }; } };
  const c = { name, plans: [], walls: run(() => walls17(MW.readWalls(w))), records: run(() => MW.readJoinRecords(w).map(({ relId, ...r }) => r)) };
  const sh = run(() => { const s = A.sharing(w); return { shapes: [...s.shapes].sort((x, y) => x[0] - y[0]), reps: [...s.reps].sort((x, y) => x[0] - y[0]), placements: [...s.placements].sort((x, y) => x - y) }; });
  c.sharing = sh;
  const sets = [all, ...[1, 2, 3, 21, 24, 26].map((n) => [GUID(n)]), [GUID(1), GUID(1), GUID(2), 'nope', ''], [GUID(22), GUID(23)], [GUID(99)], []];
  for (const g of sets) c.plans.push({ guids: g, out: run(() => proj(A.adoptPlan(w, g))) });
  cases.push(c);
}
fs.writeFileSync(path.join(out, 'wall_adopt_more_oracle.json'), JSON.stringify({ texts: Object.fromEntries(Object.entries(T).map(([k, v]) => [k, D2[k] ?? v])), cases, syncOps, typeOps, thickOps }));
const reasons = {};
for (const c of cases) for (const p of c.plans) for (const r of p.out.ok?.refused ?? []) reasons[r.reason] = (reasons[r.reason] || 0) + 1;
const conv = cases.flatMap((c) => c.plans.flatMap((p) => p.out.ok?.convert ?? [])); console.log('convert', conv.length, 'have', conv.filter((c) => c.type.have).length, 'recipe', conv.filter((c) => c.type.recipe).length, 'typeId', conv.filter((c) => c.type.typeId).length, 'off', conv.filter((c) => c.off.a || c.off.b).length);
console.log('texts', Object.keys(T).length, 'bytes', fs.statSync(path.join(out, 'wall_adopt_more_oracle.json')).size, JSON.stringify(reasons));
console.log(JSON.stringify(cases.map((c) => [c.name, c.walls.threw ?? c.walls.ok?.length, c.sharing.threw ?? 'ok', c.plans.filter((p) => p.out.threw).length])));

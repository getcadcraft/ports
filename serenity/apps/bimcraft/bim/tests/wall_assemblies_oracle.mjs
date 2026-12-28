// The Node oracle for wall-assemblies.js and the modules it stands on (record-contract.js, project-materials.js, through-show.js
// cleaners, walls/lod.js isLod, roof-eaves.js cleanEaves, res-gutters-set.js, quantities/typedata.js cleanTypeData), BimCraft 0.17.0.
// Writes tests/data/wall_assemblies_oracle.json. Run from anywhere:
//   node tests/wall_assemblies_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet, R, D, apply, END } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp, runOp, readOp, fixtures } = B;
const A = await imp('wall-assemblies.js'), PM = await imp('project-materials.js'), TS = await imp('through-show.js'), LOD = await imp('walls/lod.js');
const EV = await imp('roof-eaves.js'), GS = await imp('res-gutters-set.js'), TD = await imp('quantities/typedata.js'), RC = await imp('record-contract.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const tryit = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message), issue: e.recordIssue ?? null }; } };

// ------------------------------------------------------------------------------------------------ 1. validateAssembly
const L = (mat, t, fn = 'finish', more = {}) => ({ mat, t, function: fn, ...more });
const good = { key: 'wall-t1', name: 'Test wall', layers: [L('gypsum', 12.7), L('studs', 139.7, 'structure', { core: true }), L('osb', 12.7, 'substrate')] };
const mut = (o) => ({ ...good, ...o });
const GU = '0123456789abcdefghij_$';
const validateInputs = [
  good, mut({ exterior: true, mayVary: false, lod: 300 }), mut({ lod: 250 }), mut({ lod: '300' }), mut({ version: 1 }), mut({ version: 2 }), mut({ version: 3 }), mut({ version: '1' }), mut({ version: null }),
  null, [], 'x', 5, {}, mut({ key: 'wall-' }), mut({ key: 'sofa-1' }), mut({ key: 'wall-a b' }), mut({ key: 'wall-' + 'x'.repeat(80) }), mut({ key: 'wall-' + 'x'.repeat(81) }), mut({ key: ['wall-arr'] }), mut({ key: 12 }),
  mut({ key: 'floor-f1', name: 'Floor' }), mut({ key: 'ceiling-c1', name: 'Ceiling' }), mut({ key: 'roof-r1', name: 'Roof', gutters: { on: true, width: 150, edges: [0, 1, 1, 2000, 'x'], outlets: [{ edge: 1, t: 0.123456 }, { edge: -1, t: 0.5 }] }, eaves: { overhang: 450.12345, rake: 300, fasciaHeight: 20000, soffit: true } }),
  mut({ key: 'roof-r2', name: 'Roof 2', gutters: '{"on":true,"profile":"box","to":"ground"}', eaves: { soffit: false } }), mut({ key: 'roof-r3', name: 'Roof 3', gutters: { on: false }, eaves: {} }), mut({ key: 'wall-g', gutters: { on: true }, eaves: { overhang: 5 } }),
  mut({ name: '' }), mut({ name: '   ' }), mut({ name: 'n'.repeat(100) }), mut({ name: 'n'.repeat(101) }), mut({ name: undefined }), mut({ name: '  Trim me  ' }), mut({ name: 5 }),
  mut({ layers: [] }), mut({ layers: 'x' }), mut({ layers: Array.from({ length: 32 }, () => L('gypsum', 10)) }), mut({ layers: Array.from({ length: 33 }, () => L('gypsum', 10)) }),
  mut({ layers: [null] }), mut({ layers: [5, 'x'] }), mut({ layers: [L('', 10)] }), mut({ layers: [L('m'.repeat(101), 10)] }), mut({ layers: [L('gypsum', -1)] }), mut({ layers: [L('gypsum', 2001)] }), mut({ layers: [L('gypsum', null)] }), mut({ layers: [L('gypsum', '10')] }),
  mut({ layers: [L('gypsum', 10, 'bogus')] }), mut({ layers: [L('gypsum', 10, undefined)] }), mut({ layers: [L('gypsum', 10, 'finish', { kind: 'solid' })] }), mut({ layers: [L('gypsum', 10, 'finish', { kind: 'material' })] }),
  mut({ layers: [L('air', 25, 'finish'), L('gypsum', 10)] }), mut({ layers: [L('air', 25, 'finish', { ventilation: 'ventilated' }), L('gypsum', 10)] }), mut({ layers: [L('air', 25, 'finish', { ventilation: 'bogus' }), L('gypsum', 10)] }), mut({ layers: [L('Gap', 25, 'finish', { kind: 'cavity', ventilation: 'unventilated' }), L('gypsum', 10)] }),
  mut({ layers: [L('gypsum', 10, 'finish', { priority: 5 })] }), mut({ layers: [L('gypsum', 10, 'finish', { priority: 0 })] }), mut({ layers: [L('gypsum', 10, 'finish', { priority: 999 })] }), mut({ layers: [L('gypsum', 10, 'finish', { priority: 1000 })] }), mut({ layers: [L('gypsum', 10, 'finish', { priority: 1.5 })] }), mut({ layers: [L('gypsum', 10, 'finish', { priority: '3' })] }), mut({ layers: [L('gypsum', 10, 'finish', { priority: null })] }),
  mut({ layers: [L('membrane', 0, 'membrane'), L('gypsum', 10)] }), mut({ layers: [L('membrane', 0, 'finish'), L('gypsum', 10)] }), mut({ layers: [L('air', 0, 'membrane'), L('gypsum', 10)] }), mut({ layers: [L('membrane', 0, 'membrane')] }),
  mut({ layers: [L('concrete', 1000), L('concrete', 1001)] }), mut({ layers: [L('concrete', 1000), L('concrete', 1000)] }),
  mut({ layers: [L('gypsum', 10, 'finish', { core: true }), L('studs', 10, 'structure'), L('osb', 10, 'substrate', { core: true })] }), mut({ layers: [L('membrane', 0, 'membrane', { core: true }), L('gypsum', 10)] }), mut({ layers: [L('gypsum', 10, 'finish', { core: 'yes' })] }), mut({ layers: [L('gypsum', 10, 'finish', { core: true }), L('studs', 10, 'structure', { core: true })] }),
  mut({ layers: [L('brick', 90, 'finish', { masonry: true }), L('gypsum', 10, 'finish', { masonry: true }), L('air', 20, 'finish', { masonry: true })] }), mut({ layers: [L('gypsum', 10, 'finish', { materialId: 'material-osb' })] }), mut({ layers: [L('gypsum', 10, 'finish', { materialId: 'bogus-id' })] }), mut({ layers: [L('café', 10, 'finish')] }),
  mut({ showOn: 'home' }), mut({ showOn: 'all' }), mut({ showOn: ' all ' }), mut({ showOn: ['a', 'a', 'b', ''] }), mut({ showOn: [] }), mut({ showOn: GU }), mut({ showOn: GU + ',' + GU }), mut({ showOn: 'nope' }), mut({ showOn: '' }), mut({ showOn: 5 }),
  mut({ showAs: 'cut' }), mut({ showAs: 'bogus' }), mut({ showAs: 'outline', showOn: 'home' }),
  mut({ takeoff: { unit: { name: 'Brick', length: 215, height: 65, width: 102.5, waste: 5 }, mortar: { name: 'M', joint: 10, extra: 3 }, rate: { amount: 12.5, currency: 'usd', basis: 'm2' } } }), mut({ takeoff: { unit: { name: '', length: 5 } } }), mut({ takeoff: { unit: { name: 'B', length: -1 } } }), mut({ takeoff: { unit: { name: 'B', length: 6000 } } }),
  mut({ takeoff: { unit: { name: 'B', waste: 101 } } }), mut({ takeoff: { mortar: { name: 'M', joint: 101 } } }), mut({ takeoff: { mortar: { name: 'M', joint: 0, extra: 0 } } }), mut({ takeoff: { mortar: { name: 'M', extra: 301 } } }), mut({ takeoff: { mortar: { joint: 5 } } }),
  mut({ takeoff: { rate: { amount: 1, currency: 'EURO', basis: 'm' } } }), mut({ takeoff: { rate: { amount: -1, currency: 'EUR', basis: 'm' } } }), mut({ takeoff: { rate: { amount: 1, currency: 'EUR', basis: 'yd' } } }), mut({ takeoff: { rate: { amount: 5, currency: 'EUR', basis: 'k' } } }), mut({ takeoff: { rate: { currency: 'EUR', basis: 'each' } } }),
  mut({ takeoff: 'x' }), mut({ takeoff: [] }), mut({ takeoff: {} }), mut({ takeoff: { unit: 5 } }), mut({ takeoff: { unit: [] } }), mut({ takeoff: { mortar: 'x', rate: 'y' } }), mut({ takeoff: { unit: { name: 'A\u0007B\u007fC ', length: 10 } } }), mut({ takeoff: null }),
];
const validate = validateInputs.map((input) => ({ input: clean(input), out: tryit(() => A.validateAssembly(input)) }));

// ------------------------------------------------------------------------------------------------ 2. the small cleaners
const showOnIn = ['home', 'all', ' home ', 'HOME', '', undefined, null, 5, [], ['a', 'b', 'a'], [1, 2], GU, GU + ',' + GU, GU + ',', 'a,b', { a: 1 }, true, [null, 'x', '']];
const showOn = showOnIn.map((v) => ({ in: clean(v === undefined ? '__undef__' : v), undef: v === undefined, clean: clean(TS.cleanShowOn(v)), text: TS.showOnText(v) }));
const showAs = ['lighter', 'cut', 'outline', 'x', '', null, 5, 'CUT'].map((v) => ({ in: v, out: TS.cleanShowAs(v) }));
const lods = [100, 200, 300, 350, 400, 500, 0, 250, '300', null, true, 300.5].map((v) => ({ in: v, out: LOD.isLod(v) }));
const eavesIn = [null, undefined, 5, 'x', [], {}, { overhang: 450 }, { overhang: 450.1236, rake: 0, fasciaHeight: 2000, soffit: true }, { overhang: 10001 }, { overhang: -1 }, { overhang: '5' }, { fasciaHeight: 2001 }, { soffit: 'yes' }, { soffit: false, overhang: 1e-4 }, { overhang: 5.0005 }];
const eaves = eavesIn.map((v) => ({ in: clean(v === undefined ? '__undef__' : v), undef: v === undefined, out: clean(EV.cleanEaves(v)) }));
const gutIn = [null, undefined, 5, 'x', '{', '{"on":true}', '{"on":false}', 'null', '[]', [], {}, { on: false }, { on: true, profile: 'box', width: 49, fall: 0.06, pipe: 'square', pipeSize: 250, to: 'L1' }, { width: '' }, { width: null }, { width: '150' }, { width: 400 },
  { fall: 0 }, { to: '' }, { to: 'x'.repeat(80) }, { to: 'x'.repeat(79) }, { to: 5 }, { edges: [0, 1, 1, 999, 1000, -1, 1.5, '2', 'x', null] }, { edges: 'all' }, { edges: [] }, { edges: 'x' },
  { outlets: [{ edge: 1, t: 0.5 }, { edge: 1.5, t: 0.5 }, { edge: 2, t: 1.00004 }, { edge: 2, t: 1 }, null, 5, { edge: '3', t: '0.25' }, { edge: 4 }] }, { outlets: Array.from({ length: 70 }, (_, i) => ({ edge: i, t: 0.5 })) }, { outlets: 'x' }];
const gutters = gutIn.map((v) => ({ in: clean(v === undefined ? '__undef__' : v), undef: v === undefined, clean: tryit(() => GS.cleanGutters(v)), type: tryit(() => GS.typeGutters(v)) }));
const tdIn = [null, undefined, 5, 'x', [], {}, { unit: { name: 'Block', length: 390, height: 190, width: 190 } }, { unit: { name: 'B', waste: 0 } }, { unit: {} }, { unit: { length: 5 } }, { unit: null }, { unit: 'x' }, { unit: [] }, { mortar: { name: 'M' } }, { mortar: { name: 'M', joint: 0 } }, { mortar: { joint: 10 } }, { mortar: [] },
  { rate: { amount: 0, currency: 'gbp', basis: 'ft2' } }, { rate: { amount: 1, currency: 'g', basis: 'ft' } }, { rate: { amount: 1e10, currency: 'GBP', basis: 'm' } }, { rate: { currency: 'GBP' } }, { rate: { amount: 5 } }, { rate: { amount: '5', currency: 'GBP', basis: 'm' } }, { rate: [] },
  { unit: { name: 'x'.repeat(101), length: 1 } }, { unit: { name: 'B', length: 5000 } }, { unit: { name: 'B', length: 5001, height: -2, width: 'a', waste: 200 } }, { unit: { name: 'B', length: '', height: null } }, { unit: { name: 42, length: 10 } }, { unit: { name: ' ', waste: 1 } },
  { mortar: { name: 'M', joint: 100.5, extra: 301 } }, { mortar: { name: 'M', extra: 12.5 } }, { mortar: { name: 'M', joint: '' } }, { unit: 5, mortar: 5, rate: 5 }];
const typedata = tdIn.map((v) => ({ in: clean(v === undefined ? '__undef__' : v), undef: v === undefined, out: clean(TD.cleanTypeData(v)) }));
const recordErrors = [['assembly', 'corrupt'], ['assembly', 'unsupported'], ['materials', 'corrupt'], ['materials', 'unsupported']].map(([k, r]) => ({ kind: k, reason: r, message: RC.recordError(k, r).message, issue: RC.recordError(k, r).recordIssue }));
const versions = [[{ version: 1 }, 'assembly', true], [{ version: 2 }, 'assembly', true], [{ version: 2 }, 'materials', true], [{}, 'assembly', true], [{}, 'materials', false], [{ version: 1 }, 'materials', false], [{ version: '1' }, 'assembly', true], [null, 'assembly', true], [[], 'assembly', true], ['x', 'assembly', true], [{ version: null }, 'assembly', true], [{ version: 3 }, 'assembly', true]]
  .map(([v, k, l]) => ({ value: v, kind: k, legacy: l, out: tryit(() => { RC.checkRecordVersion(v, k, l); return 'ok'; }) }));
const parseRec = [['{"version":1}', 'assembly', true], ['{', 'assembly', true], ['null', 'assembly', true], ['[1]', 'assembly', true], ['{"x":1}', 'assembly', true], ['{"x":1}', 'materials', false], ['{"version":2}', 'assembly', false]]
  .map(([r, k, l]) => ({ raw: r, kind: k, legacy: l, out: tryit(() => RC.parseRecord(r, k, l)) }));

// ------------------------------------------------------------------------------------------------ 3. project-materials pure parts
const layerIn = [{ mat: 'gypsum', t: 1 }, { mat: 'air', t: 1 }, { mat: 'air', t: 1, kind: 'material' }, { mat: 'Gap', t: 1, kind: 'cavity' }, { mat: 'Gap', t: 1, kind: 'cavity', ventilation: 'ventilated' }, { mat: 'x', t: 1, materialId: 'material-osb' }, { mat: 'café', t: 1 }, { mat: 'Floor finish', t: 1 }, { mat: 'flooring', t: 1 }, { mat: 'brick', t: 1, kind: null },
  { mat: 'm', t: 1, kind: 'material', ventilation: 'ventilated', materialId: 0 }, {}, { mat: 5 }, { mat: 'x', materialId: '' }];
const normalize = layerIn.map((l) => ({ in: l, out: clean(PM.normalizeLayer(l)) }));
const legacy = ['gypsum', 'studs', 'flooring', 'generic', 'Floor finish', 'café', '', 'aaaaa', 'x\u00e9\u{1F600}'].map((n) => ({ in: n, out: PM.legacyMaterialId(n) }));
const mat = (o) => ({ id: 'material-m1', name: 'M one', legacyName: 'm1', category: 'Cat', defaultThickness: 10, color: '#aabbcc', fill: 'solid', fillColor: '#555555', notes: '', ...o });
const matIn = [mat({}), mat({ id: 'bad' }), mat({ id: 'material-' }), mat({ id: 'material-' + 'x'.repeat(800) }), mat({ id: 'material-' + 'x'.repeat(801) }), mat({ id: 'material-a b' }), mat({ id: undefined }), mat({ name: '' }), mat({ name: ' ' }), mat({ name: 'n'.repeat(101) }), mat({ legacyName: undefined }), mat({ legacyName: 'l'.repeat(101) }),
  mat({ category: 'c'.repeat(101) }), mat({ notes: 'n'.repeat(2001) }), mat({ defaultThickness: -1 }), mat({ defaultThickness: 2001 }), mat({ defaultThickness: '5' }), mat({ defaultThickness: 0 }), mat({ color: 'red' }), mat({ color: '#ABCDEF' }), mat({ fillColor: '#12345' }), mat({ fill: 'dots' }), mat({ fill: 'none' }),
  mat({ pattern: 'ANSI31' }), mat({ pattern: 'bad name!' }), mat({ pattern: '' }), mat({ surfacePattern: 'diagonal' }), mat({ surfacePattern: 'cross', surfaceScale: 2.5555, surfaceColor: '#ABCDEF' }), mat({ surfacePattern: 'earth', surfaceScale: 1, surfaceColor: 'x' }), mat({ surfacePattern: 'earth', surfaceScale: 0.05 }), mat({ surfacePattern: 'earth', surfaceScale: 101 }),
  mat({ surfacePattern: 'pat:BRICK' }), mat({ surfacePattern: 'pat:bad name' }), mat({ surfacePattern: 'plaid' }), mat({ surfacePattern: 5 }), null, undefined, 5, mat({ name: 5, legacyName: 5 })];
const validateMat = matIn.map((m) => ({ in: clean(m === undefined ? '__undef__' : m), undef: m === undefined, out: tryit(() => PM.validateMaterial(m)) }));
const bgIn = [null, mat({ fill: 'none' }), mat({}), mat({ fill: 'diagonal' }), mat({ fill: 'crosshatch', fillColor: '#123456' }), mat({ fill: 'diagonal', patternLines: [{ angle: 0, x: 0, y: 0, dx: 0, dy: 5, dashes: [] }, { angle: 45, x: 1, y: 2, dx: 3, dy: 4, dashes: [3, -1] }] })];
const background = bgIn.map((m) => ({ in: clean(m), out: PM.materialBackground(m) }));

// ------------------------------------------------------------------------------------------------ 4. on a model
const tops = fixtures.adoptFixture({ tops: true });
const N = 90000, PROJECT = /#(\d+)=IFCPROJECT\(/.exec(tops)[1];
const esc = (s) => s.replace(/'/g, "''");
// a type with its record set, as a file might carry one: key, recipe text (null: none)
const typeLines = (n, { cls = 'IFCWALLTYPE', pset = 'CadCraft_WallType', guid, key, recipe, name = 'T' + n, predefined = '.STANDARD.' }) =>
  `#${n}=IFCPROPERTYSINGLEVALUE('Key',$,IFCIDENTIFIER('${esc(key)}'),$);\n` + (recipe === null ? '' : `#${n + 1}=IFCPROPERTYSINGLEVALUE('Recipe',$,IFCTEXT('${esc(recipe)}'),$);\n`)
  + `#${n + 2}=IFCPROPERTYSET('${guid}',$,'${pset}',$,(#${n}${recipe === null ? '' : `,#${n + 1}`}));\n#${n + 3}=${cls}('${guid.slice(0, 21)}Z',$,'${name}',$,$,(#${n + 2}),$,$,$,${predefined});\n`;
const rec = (o) => JSON.stringify({ version: 1, key: 'wall-a', name: 'A', exterior: false, custom: true, layers: [{ mat: 'gypsum', t: 10, function: 'finish', core: true, kind: 'material', materialId: 'material-gypsum' }], ...o });
const G = (i) => 'GuidAssembly0000000' + String(i).padStart(3, '0');
const withTypes = (...list) => R(END, list.map((t, i) => typeLines(N + i * 10, t)).join('') + END);
const lib = (obj) => R(END, `#${N}=IFCPROPERTYSINGLEVALUE('Library',$,IFCTEXT('${esc(typeof obj === 'string' ? obj : JSON.stringify(obj))}'),$);\n#${N + 1}=IFCPROPERTYSET('${G(50)}',$,'CadCraft_MaterialLibrary',$,(#${N}));\n#${N + 2}=IFCRELDEFINESBYPROPERTIES('${G(51)}',$,$,$,(#${PROJECT}),#${N + 1});\n${END}`);
const variants = [
  ['plain', []],
  ['one-sound', [withTypes({ guid: G(1), key: 'wall-a', recipe: rec({}) })]],
  ['two-sound-same-name', [withTypes({ guid: G(1), key: 'wall-a', recipe: rec({}) }, { guid: G(2), key: 'wall-b', recipe: rec({ key: 'wall-b' }) })]],
  ['unsupported', [withTypes({ guid: G(1), key: 'wall-a', recipe: rec({ version: 3 }) })]],
  ['unparsable', [withTypes({ guid: G(1), key: 'wall-a', recipe: '{nope' })]],
  ['key-mismatch', [withTypes({ guid: G(1), key: 'wall-a', recipe: rec({ key: 'wall-zzz' }) })]],
  ['invalid-recipe', [withTypes({ guid: G(1), key: 'wall-a', recipe: rec({ layers: [] }) })]],
  ['duplicate-key', [withTypes({ guid: G(1), key: 'wall-a', recipe: rec({}) }, { guid: G(2), key: 'wall-a', recipe: rec({}) })]],
  ['legacy-no-recipe', [withTypes({ guid: G(1), key: 'ext-2x6', recipe: null }, { guid: G(2), key: 'wall-b', recipe: rec({ key: 'wall-b' }) })]],
  ['custom-no-recipe', [withTypes({ guid: G(1), key: 'wall-c', recipe: null })]],
  ['floor-and-wall', [withTypes({ guid: G(1), key: 'wall-a', recipe: rec({}) }, { cls: 'IFCSLABTYPE', pset: 'CadCraft_FloorType', predefined: '.FLOOR.', guid: G(2), key: 'floor-f', recipe: rec({ key: 'floor-f', name: 'F' }) })]],
  ['floor-wrong-prefix', [withTypes({ cls: 'IFCSLABTYPE', pset: 'CadCraft_FloorType', predefined: '.FLOOR.', guid: G(1), key: 'wall-x', recipe: rec({ key: 'wall-x' }) })]],
  ['null-layer', [withTypes({ guid: G(1), key: 'wall-a', recipe: rec({ layers: [null] }) })]],
  ['ceiling-bad', [withTypes({ cls: 'IFCCOVERINGTYPE', pset: 'CadCraft_CeilingType', predefined: '.CEILING.', guid: G(1), key: 'ceiling-c', recipe: '[]' })]],
  ['dup-property', [R(END, `#${N}=IFCPROPERTYSINGLEVALUE('Key',$,IFCIDENTIFIER('wall-a'),$);\n#${N + 1}=IFCPROPERTYSINGLEVALUE('Key',$,IFCIDENTIFIER('wall-a'),$);\n#${N + 2}=IFCPROPERTYSINGLEVALUE('Recipe',$,IFCTEXT('${esc(rec({}))}'),$);\n#${N + 3}=IFCPROPERTYSET('${G(1)}',$,'CadCraft_WallType',$,(#${N},#${N + 1},#${N + 2}));\n#${N + 4}=IFCWALLTYPE('${G(1).slice(0, 21)}Z',$,'T',$,$,(#${N + 3}),$,$,$,.STANDARD.);\n${END}`)]],
  ['two-psets', [R(END, `#${N}=IFCPROPERTYSINGLEVALUE('Key',$,IFCIDENTIFIER('wall-a'),$);\n#${N + 1}=IFCPROPERTYSINGLEVALUE('Recipe',$,IFCTEXT('${esc(rec({}))}'),$);\n#${N + 2}=IFCPROPERTYSET('${G(1)}',$,'CadCraft_WallType',$,(#${N},#${N + 1}));\n#${N + 3}=IFCPROPERTYSET('${G(2)}',$,'CadCraft_WallType',$,(#${N},#${N + 1}));\n#${N + 4}=IFCWALLTYPE('${G(1).slice(0, 21)}Z',$,'T',$,$,(#${N + 2},#${N + 3}),$,$,$,.STANDARD.);\n${END}`)]],
];
const text = (edits) => apply(tops, edits);
const records = [];
for (const [name, edits] of variants) {
  const t = text(edits);
  for (const kind of ['wall', 'floor', 'roof', 'ceiling']) {
    records.push(await readOp('records-' + name + '-' + kind, t, (w) => ({ all: A.readAssemblyRecords(w, kind), sound: A.readAssemblies(w, kind) }), { variant: name, kind }));
  }
  records.push(await readOp('editable-' + name, t, (w) => { A.assertAssembliesEditable(w); return 'ok'; }, { variant: name }));
}
// writing
const calls = [];
const mask = (list) => list.map((r) => ({ ...r, guid: '<guid>' }));   // a fresh GlobalId is random
const WA = (w, input, guid = null) => { calls.push(clean({ input, guid })); return A.writeAssembly(w, input, guid); };
const wr = (input, guid = null) => (w) => { const r = WA(w, input, guid); return { id: r.id, set: r.set, type: r.type }; };
const roof = { key: 'roof-r1', name: 'Roof one', layers: [L('roofing', 20), L('plywood', 18, 'substrate')], eaves: { overhang: 450, rake: 300, fasciaHeight: 150, soffit: true }, gutters: { on: true, width: 150, edges: [0, 2], outlets: [{ edge: 0, t: 0.5 }] }, lod: 300 };
const writes = [
  ['write-new', 'plain', wr(good), { input: good }],
  ['write-new-fixed-guid', 'plain', wr(good, '0FixedGuid0000000001'), { input: good, guid: '0FixedGuid0000000001' }],
  ['write-lod-masonry-core', 'plain', wr(mut({ lod: 400, layers: [L('brick', 92.075, 'finish', { masonry: true }), L('air', 50), L('cmu', 193.675, 'structure', { core: true }), L('plaster', 10)] })), { input: 'lod' }],
  ['write-zero-membrane', 'plain', wr(mut({ layers: [L('membrane', 0, 'membrane'), L('gypsum', 10)] })), { input: 'membrane' }],
  ['write-floor', 'plain', wr({ key: 'floor-f1', name: 'Floor one', layers: [L('flooring', 15), L('screed', 50, 'substrate'), L('concrete', 150, 'structure', { core: true })] }), { input: 'floor' }],
  ['write-ceiling', 'plain', wr({ key: 'ceiling-c1', name: 'Ceiling one', layers: [L('ceilingtile', 15)] }), { input: 'ceiling' }],
  ['write-roof', 'plain', wr(roof), { input: 'roof' }],
  ['write-generic-extra', 'plain', wr(mut({ layers: [L('generic', 100)] })), { input: 'generic' }],
  ['write-missing-material', 'plain', wr(mut({ layers: [L('Unknown stuff', 10)] })), { input: 'missing' }],
  ['write-invalid', 'plain', wr(mut({ name: '' })), { input: 'invalid' }],
  ['write-twice-same-key', 'plain', (w) => { const a = WA(w, good); const b = WA(w, mut({ name: 'Renamed', layers: [L('gypsum', 20)] })); return { a: a.id, b: b.id, again: mask(A.readAssemblyRecords(w, 'wall')) }; }, { input: 'twice' }],
  ['write-twice-name-clash', 'plain', (w) => { WA(w, good); WA(w, mut({ key: 'wall-t2', name: 'TEST WALL' })); }, { input: 'clash' }],
  ['write-then-read-all', 'plain', (w) => { WA(w, good); WA(w, roof); WA(w, { key: 'floor-f1', name: 'F', layers: [L('flooring', 15)] }); return { w: mask(A.readAssemblies(w, 'wall')), r: mask(A.readAssemblies(w, 'roof')), f: mask(A.readAssemblies(w, 'floor')), c: mask(A.readAssemblies(w, 'ceiling')) }; }, { input: 'multi' }],
  ['write-update-existing', 'one-sound', wr(mut({ key: 'wall-a', name: 'A changed', layers: [L('gypsum', 20, 'finish', { core: true })] })), { input: 'update' }],
  ['write-update-existing-material-rel', 'one-sound', (w) => { WA(w, mut({ key: 'wall-a', name: 'A' })); WA(w, mut({ key: 'wall-a', name: 'A two' })); return null; }, { input: 'update2' }],
  ['write-name-clash-other-key', 'two-sound-same-name', wr(mut({ key: 'wall-a', name: 'b' })), { input: 'clash2' }],
  ['write-over-damaged', 'unsupported', wr(good), { input: 'damaged' }],
  ['write-over-duplicate', 'duplicate-key', wr(good), { input: 'dup' }],
  ['write-over-legacy', 'legacy-no-recipe', wr(good), { input: 'legacy' }],
  ['write-over-floor-damaged', 'ceiling-bad', wr(good), { input: 'ceiling-damaged' }],
];
const writesOut = [];
for (const [name, variant, fn, meta] of writes) { calls.length = 0; const r = await runOp(name, text(variants.find((v) => v[0] === variant)[1]), fn, { variant }); writesOut.push({ ...r, calls: [...calls] }); }
// the material library
const libTexts = [
  ['plain', []],
  ['lib-sound', [lib({ version: 1, materials: [mat({}), mat({ id: 'material-gypsum', name: 'Gypsum board', legacyName: 'gypsum' })] })]],
  ['lib-corrupt', [lib('{nope')]],
  ['lib-empty', [lib({ version: 1, materials: [] })]],
  ['lib-dup-id', [lib({ version: 1, materials: [mat({}), mat({})] })]],
  ['lib-version-2', [lib({ version: 2, materials: [mat({})] })]],
  ['lib-invalid-material', [lib({ version: 1, materials: [mat({ color: 'red' })] })]],
  ['lib-with-legacy-types', [withTypes({ guid: G(1), key: 'wall-a', recipe: rec({ layers: [{ mat: 'brick', t: 90, function: 'finish' }, { mat: 'Strange', t: 10, function: 'finish' }, { mat: 'flooring', t: 10, function: 'finish' }, { mat: 'air', t: 25, function: 'finish' }] }) })]],
];
const addl = [[], [{ mat: 'gypsum', t: 12.7 }], [{ mat: 'flooring', t: 15 }, { mat: 'Strange', t: 5 }, { mat: 'air', t: 20 }], [{ mat: 'brick', t: 5000 }, { mat: '', t: 1 }, { mat: 'x', t: -1 }, null, 5, { mat: 'membrane', t: 0 }]];
const libsOut = [];
for (const [name, edits] of libTexts) {
  const t = text(edits);
  for (let i = 0; i < addl.length; i++) libsOut.push(await readOp('read-materials-' + name + '-' + i, t, (w) => PM.readMaterials(w, addl[i]), { variant: name, additional: addl[i] }));
}
const matOps = [];
const matWrites = [
  ['write-materials-starters', 'plain', (w) => { PM.writeMaterials(w, PM.readMaterials(w)); }],
  ['write-materials-corrupt', 'lib-corrupt', (w) => { PM.writeMaterials(w, PM.readMaterials(w)); }],
  ['save-material-new', 'plain', (w) => ({ saved: PM.saveMaterial(w, mat({ id: 'material-new1', name: 'New one', legacyName: 'new1' })) })],
  ['save-material-clash', 'plain', (w) => PM.saveMaterial(w, mat({ id: 'material-new2', name: 'GYPSUM board' }))],
  ['save-material-change', 'plain', (w) => ({ saved: PM.saveMaterial(w, mat({ id: 'material-gypsum', name: 'Gypsum renamed', legacyName: 'zzz', color: '#101010' })) })],
  ['save-material-invalid', 'plain', (w) => PM.saveMaterial(w, mat({ color: 'red' }))],
  ['save-material-renames-ifc', 'plain', (w) => { const l = PM.writeMaterialLayers(w, [{ mat: 'gypsum', t: 10, function: 'finish' }]); const s = PM.saveMaterial(w, mat({ id: 'material-gypsum', name: 'Gypsum renamed', category: 'Newcat' })); return { l, s }; }],
  ['material-layers', 'plain', (w) => ({ ids: PM.writeMaterialLayers(w, [{ mat: 'gypsum', t: 10, function: 'finish' }, { mat: 'air', t: 25, function: 'finish', kind: 'cavity', ventilation: 'ventilated' }, { mat: 'air', t: 25, function: 'insulation', ventilation: 'unventilated' }, { mat: 'air', t: 25 }, { mat: 'membrane', t: 0, function: 'membrane' }, { mat: 'gypsum', t: 10 }]) })],
  ['material-layers-missing', 'plain', (w) => PM.writeMaterialLayers(w, [{ mat: 'Nope', t: 10 }])],
  ['material-entity-twice', 'plain', (w) => { const m = PM.readMaterials(w); const a = PM.materialEntity(w, m[0]), b = PM.materialEntity(w, m[0]), c = PM.materialEntity(w, m[1]); return { a, b, c }; }],
];
const matInputs = {
  'save-material-new': mat({ id: 'material-new1', name: 'New one', legacyName: 'new1' }), 'save-material-clash': mat({ id: 'material-new2', name: 'GYPSUM board' }), 'save-material-change': mat({ id: 'material-gypsum', name: 'Gypsum renamed', legacyName: 'zzz', color: '#101010' }),
  'save-material-invalid': mat({ color: 'red' }), 'save-material-renames-ifc': mat({ id: 'material-gypsum', name: 'Gypsum renamed', category: 'Newcat' }) };
for (const [name, variant, fn] of matWrites) matOps.push(await runOp(name, text(libTexts.find((v) => v[0] === variant)[1]), fn, { variant, input: matInputs[name] ?? null }));
fs.writeFileSync(path.join(out, 'wall_assemblies_oracle.json'), JSON.stringify(clean({ text: tops, variants, validate, showOn, showAs, lods, eaves, gutters, typedata, recordErrors, versions, parseRec, normalize, legacy, validateMat, background, records, writes: writesOut, libTexts, libs: libsOut, matOps })));
console.log('ok', validate.length, 'validate cases', records.length, 'record reads', writesOut.length, 'writes');

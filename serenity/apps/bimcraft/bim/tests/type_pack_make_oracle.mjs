// The Node oracle for type-pack.js 0.17.0 on a model: wallTypeChoices, packRecipe, typeLineId, makeTypePack, importTypesInto, importTypePack
// (without its families, which importFamilies runs in a second undo step) and the format check on packs that carry 0.17 families. Each
// scenario runs its steps in ONE change on a copy of a base model of data/wall_write_bases_oracle.json and records what every step returned
// or threw, and every line that changed.
//   node tests/type_pack_make_oracle.mjs <data dir> <scratch dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, modWith } from './fp21b3_lib.mjs';
let st = 1;
const mb = () => { st = (st + 0x6D2B79F5) >>> 0; const a = st; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return (t ^ (t >>> 14)) >>> 0; };
Object.defineProperty(globalThis, 'crypto', { value: { getRandomValues: (b) => { for (let i = 0; i < b.length; i++) b[i] = mb() & 255; return b; } }, configurable: true });
const B = await boot(process.argv[4]);
const out = process.argv[2], scratch = path.resolve(process.argv[3]); fs.mkdirSync(scratch, { recursive: true });
const bases = Object.fromEntries(Object.entries(JSON.parse(fs.readFileSync(path.join(out, 'wall_write_bases_oracle.json'), 'utf8')).info).map(([k, v]) => [k, v.text]));
const TP = await modWith(B, scratch, 'type-pack.js', ['packRecipe', 'typeLineId', 'mergeJ'], true);
const WA = await B.imp('wall-assemblies.js'), PM = await B.imp('project-materials.js'), CM = await B.imp('classify-model.js'), TV = await B.imp('type-values.js'), U = await B.imp('ifc-util.js'), FM = await B.imp('family-model.js');
const L = (mat, t, fn = 'finish', core = false, o = {}) => ({ mat, t, function: fn, core, ...o });
const W = (key, name, layers, o = {}) => ({ version: 1, key, name, exterior: false, layers, ...o });
const wallA = W('wall-a', 'Wall A', [L('gypsum', 12.5), L('studs', 90, 'structure', true), L('gypsum', 12.5)], { exterior: true });
const wallB = W('wall-b', 'Wall B', [L('OSB', 11, 'substrate', false, { kind: 'material', materialId: 'material-osb' }), L('concrete', 200, 'structure', true), L('Custom', 20, 'finish', false, { kind: 'material', materialId: 'material-custom-a' })]);
const floorA = W('floor-a', 'Floor A', [L('flooring', 20), L('concrete', 150, 'structure', true)]);
const roofA = W('roof-a', 'Roof A', [L('roofing', 20), L('studs', 200, 'structure', true)]);
const ceilA = W('ceiling-a', 'Ceiling A', [L('gypsum', 12.5, 'structure', true)]);
const customMat = { id: 'material-custom-a', name: 'Custom A', legacyName: 'custom a', category: 'Finish', defaultThickness: 20, color: '#aa5500', fill: 'solid', fillColor: '#ffffff', notes: 'a note' };
const scenarios = [];
const sc = async (name, base, steps) => {
  const o = await B.runOp(name, bases[base], (w) => {
    st = 1;
    const results = [], fixed = [];
    const wallIds = U.ids(w.api, w.mid, 'IFCWALL');
    for (const s of steps) {
      let r;
      try {
        switch (s.fn) {
          case 'addType': r = { id: WA.writeAssembly(w, s.recipe).id }; break;
          case 'writeMaterials': PM.writeMaterials(w, [...PM.readMaterials(w), ...s.mats]); r = true; break;
          case 'setCode': r = CM.setCode(w, TP.typeLineId(w, s.key), s.system, s.code, s.title ?? '', { edition: s.edition ?? '' }); break;
          case 'setValues': { const m = TV.readTypeValues(w); m.set(TV.typeValueId(s.kind, s.key), s.values); TV.writeTypeValues(w, m); r = true; break; }
          case 'setWallType': w.upsertPset(wallIds[s.wall], 'CadCraft_Wall', [['TypeKey', 'IFCIDENTIFIER', s.key]]); r = true; break;
          case 'writeRec': r = CM.writeProjectClassification(w, s.rec); break;
          case 'store': { const f = FM.readFamily(s.recipe); r = FM.storeFamily(w, f.family); break; }
          case 'choices': r = TP.wallTypeChoices(w); break;
          case 'packRecipe': r = TP.packRecipe(w, s.key, WA.readAssemblies(w)); break;
          case 'typeLineId': r = TP.typeLineId(w, s.key); break;
          case 'make': r = TP.makeTypePack(w, { ...s.opts, now: new Date('2026-12-30T10:00:00Z') }); break;
          case 'import': r = TP.importTypesInto(w, s.from !== undefined ? results[s.from].ok : s.pack, s.conflict, []); break;
          case 'importPack': r = TP.importTypesInto(w, s.pack, s.conflict, []); break;
          case 'importMain': r = TP.importTypePack(s.from !== undefined ? results[s.from].ok : s.input, { conflict: s.conflict })(w); break;
          case 'fixedTwice': { const pk = results[s.from].ok; const f = []; const a = TP.importTypesInto(w, pk, 'copy', f); r = { a, f: f.length, same: f.every((g) => typeof g === 'string') }; break; }
          default: throw new Error('step ' + s.fn);
        }
        results.push({ ok: clean(r) ?? null });
      } catch (e) { results.push({ threw: String(e.message) }); }
    }
    return { results };
  });
  scenarios.push({ name, base, steps, op: o });
};
const A = (recipe) => ({ fn: 'addType', recipe });
await sc('starters', 'open', [{ fn: 'choices' }, ...['ext-2x6', 'int-100', 'ext-2x6@200', 'ext-2x6@5', 'nope', 'wall-nope', 'floor-generic', 'floor-timber-joist', 'roof-timber', 'ceiling-suspended', 'floor-nope', '', 'cmu-8', 'brick-2x4'].map((key) => ({ fn: 'packRecipe', key })),
  ...['ext-2x6', 'wall-a', 'floor-generic', 'nope'].map((key) => ({ fn: 'typeLineId', key })),
  { fn: 'make', opts: { keys: ['ext-2x6'], name: ' Starters \u0001 only ' } }, { fn: 'make', opts: { keys: ['ext-2x6', 'ext-2x6', 'floor-generic', 'roof-timber', 'ceiling-gypsum'] } }, { fn: 'make', opts: {} }, { fn: 'make', opts: { keys: ['nope'] } }, { fn: 'make', opts: { keys: ['ext-2x6@200'] } },
  { fn: 'make', opts: { keys: [], name: 'x'.repeat(200) } }, { fn: 'make', opts: { families: 'all' } }, { fn: 'make', opts: { keys: ['ext-2x4'], families: ['fam-none'] } }]);
const REC = { systems: ['uniclass', 'omniclass'], defaults: false, schedules: false, defaultCodes: {}, editions: { uniclass: 'v1.40', omniclass: 'T21' } };
await sc('custom', 'open', [{ fn: 'writeMaterials', mats: [customMat] }, A(wallA), A(wallB), A(floorA), A(roofA), A(ceilA), { fn: 'writeRec', rec: REC }, { fn: 'choices' },
  { fn: 'setCode', key: 'wall-a', system: 'uniclass', code: 'Ss_25_10', title: 'Wall systems', edition: 'v1.40' }, { fn: 'setCode', key: 'wall-a', system: 'omniclass', code: '21-02 20 10', title: '' }, { fn: 'setCode', key: 'floor-a', system: 'uniformat', code: 'B1010', title: 'Floor' },
  { fn: 'setValues', kind: 'wall', key: 'wall-a', values: [{ name: 'Area', expr: 'length * height', unit: 'm' }, { name: 'Vol', expr: 'length * height * thickness', unit: 'mm' }] }, { fn: 'setValues', kind: 'door', key: 'door-x', values: [{ name: 'W2', expr: 'width * 2', unit: 'mm' }] }, { fn: 'setValues', kind: 'window', key: 'win-y', values: [{ name: 'H2', expr: 'height * 2', unit: 'mm' }] },
  { fn: 'typeLineId', key: 'wall-a' }, { fn: 'typeLineId', key: 'floor-a' }, { fn: 'typeLineId', key: 'wall-zzz' },
  { fn: 'packRecipe', key: 'wall-a' }, { fn: 'packRecipe', key: 'wall-b' }, { fn: 'packRecipe', key: 'floor-a' }, { fn: 'packRecipe', key: 'ceiling-a' }, { fn: 'packRecipe', key: 'roof-a' },
  { fn: 'make', opts: {} }, { fn: 'make', opts: { keys: ['wall-a', 'ext-2x6', 'floor-a', 'roof-a', 'ceiling-a', 'wall-b'], name: 'All of it' } }, { fn: 'make', opts: { values: 'all' } }, { fn: 'make', opts: { keys: ['wall-b'], values: ['door:door-x', 'window:nope'] } }, { fn: 'make', opts: { keys: [], values: 'all' } }, { fn: 'make', opts: { keys: ['floor-a'], values: ['window:win-y'] } },
  { fn: 'make', opts: { keys: ['wall-b', 'wall-zzz'] } }]);
const MAKE_ALL = { fn: 'make', opts: { keys: ['wall-a', 'wall-b', 'ext-2x6', 'floor-a', 'roof-a', 'ceiling-a', 'floor-generic'], values: 'all', name: 'Pack' } };
const dbg = (x) => { try { return TP.readTypePack(x); } catch (e) { return e.message; } };
const base2 = [{ fn: 'writeMaterials', mats: [customMat] }, A(wallA), A(wallB), A(floorA), A(roofA), A(ceilA), { fn: 'writeRec', rec: REC }, { fn: 'setCode', key: 'wall-a', system: 'uniclass', code: 'Ss_25_10', title: 'Wall systems' }, { fn: 'setCode', key: 'floor-a', system: 'omniclass', code: '21-04 10', title: 'Floors' },
  { fn: 'setValues', kind: 'wall', key: 'wall-a', values: [{ name: 'Area', expr: 'length * height', unit: 'm' }] }, { fn: 'setValues', kind: 'door', key: 'door-x', values: [{ name: 'W2', expr: 'width * 2', unit: 'mm' }] }, MAKE_ALL];
const MK = base2.length - 1;
// importing a pack back into the model it came from, and into a clean model
for (const conflict of ['skip', 'copy', 'replace']) await sc('import-same-' + conflict, 'open', [...base2, { fn: 'import', from: MK, conflict }, { fn: 'import', from: MK, conflict }, { fn: 'choices' }, { fn: 'make', opts: { keys: ['wall-a'], values: 'all' } }]);
for (const conflict of ['skip', 'copy', 'replace']) await sc('import-clean-' + conflict, 'room', [{ fn: 'importMain', input: { format: 'x' }, conflict }, { fn: 'importMain', input: { format: 'cadcraft-type-pack', version: 1, name: 'p', made: '2026-12-30', unit: 'mm', materials: [], types: [] }, conflict }, { fn: 'import', pack: { format: 'cadcraft-type-pack', version: 1, name: 'p', made: '2026-12-30', unit: 'mm', materials: [], types: [] }, conflict }]);
await sc('import-other-model', 'ab', [{ fn: 'writeMaterials', mats: [{ ...customMat, name: 'Renamed one' }] }, A(W('wall-b', 'Wall B', [L('concrete', 100, 'structure', true)])), A(W('wall-q', 'Wall A', [L('concrete', 100, 'structure', true)])), { fn: 'writeMaterials', mats: [{ ...customMat, id: 'material-taken', name: 'Custom A' }] },
  { fn: 'importPack', pack: { format: 'cadcraft-type-pack', version: 1, name: 'p', made: '2026-12-30', unit: 'mm', materials: [{ ...customMat }, { ...customMat, id: 'material-new', name: 'custom a' }, { ...customMat, id: 'material-new2', name: 'Custom A (pack)' }, { ...customMat, id: 'material-new3', name: 'N'.repeat(100) }], types: [] }, conflict: 'skip' }]);
for (const conflict of ['skip', 'copy', 'replace']) await sc('into-' + conflict, 'ab', [{ fn: 'writeMaterials', mats: [customMat] }, A(W('wall-a', 'Mine', [L('concrete', 100, 'structure', true)])), A(W('wall-x', 'Wall A', [L('concrete', 100, 'structure', true)])), A(W('floor-a', 'Mine floor', [L('concrete', 100, 'structure', true)])), { fn: 'setWallType', wall: 0, key: 'wall-a' },
  { fn: 'setValues', kind: 'wall', key: 'wall-a', values: [{ name: 'Area', expr: '1', unit: 'm' }] }, { fn: 'setValues', kind: 'door', key: 'door-x', values: [{ name: 'W2', expr: '2', unit: 'mm' }, { name: 'w2', expr: '3', unit: 'mm' }] },
  { fn: 'importPack', conflict, pack: { format: 'cadcraft-type-pack', version: 1, name: 'p', made: '2026-12-30', unit: 'mm', materials: [customMat], types: [
    { kind: 'wall', ifc: { class: 'IfcWallType', predefined: 'STANDARD' }, recipe: { ...wallA, name: 'Theirs', custom: true }, thickness: 115, classification: { uniclass: { code: 'Ss_25_10', title: 'Wall systems' } } },
    { kind: 'wall', ifc: { class: 'IfcWallType', predefined: 'STANDARD' }, recipe: W('wall-x', 'Wall A', [L('concrete', 120, 'structure', true)]), thickness: 120 },
    { kind: 'wall', ifc: { class: 'IfcWallType', predefined: 'STANDARD' }, recipe: W('wall-y', 'WALL A', [L('concrete', 130, 'structure', true)]), thickness: 130, classification: { omniclass: { code: '21-02 20 10', title: 'x' } } },
    { kind: 'floor', ifc: { class: 'IfcSlabType', predefined: 'FLOOR' }, recipe: W('floor-a', 'Their floor', [L('concrete', 90, 'structure', true)]), thickness: 90 },
    { kind: 'roof', ifc: { class: 'IfcSlabType', predefined: 'ROOF' }, recipe: W('roof-a', 'Their roof', [L('concrete', 90, 'structure', true)]), thickness: 90 }],
    typeValues: [{ kind: 'wall', key: 'wall-a', values: [{ name: 'Area', expr: '9', unit: 'm' }, { name: 'Other', expr: '8', unit: 'm' }] }, { kind: 'wall', key: 'wall-x', values: [{ name: 'Area', expr: '7', unit: 'm' }] }, { kind: 'door', key: 'door-x', values: [{ name: 'W2', expr: '99', unit: 'mm' }, { name: 'W3', expr: '5', unit: 'mm' }] }, { kind: 'window', key: 'win-z', values: [{ name: 'H1', expr: '1', unit: 'mm' }] }] } },
  { fn: 'choices' }, { fn: 'make', opts: { values: 'all', keys: ['wall-a', 'wall-x', 'floor-a'] } }, { fn: 'make', opts: { keys: ['wall-a', 'wall-x', 'floor-a', 'roof-a'], values: 'all', name: 'Back' } }, { fn: 'importMain', conflict, from: 10 },
  { fn: 'importMain', conflict, input: JSON.stringify({ format: 'cadcraft-type-pack', version: 1, types: 'nope' }) }, { fn: 'importMain', conflict, input: 'not json' }]);
await sc('fixed-guids', 'open', [...base2.slice(0, base2.length), { fn: 'fixedTwice', from: MK }]);
// mergeJ on the journals of two real changes (the lines the second saw first are the first's)
const merged = await (async () => {
  const ed = await B.load(bases.open), wr = new B.ModelWriter(B.WebIFC, ed.api, ed.mid);
  const j1 = wr.run((w) => { WA.writeAssembly(w, wallA); return { id: 1 }; }).journal, j2 = wr.run((w) => { WA.writeAssembly(w, floorA); PM.writeMaterials(w, PM.readMaterials(w)); return { id: 2 }; }).journal;
  const m = TP.mergeJ(j1, j2), only = (j) => ({ created: j.created, before: [...j.before.keys()] });
  return { recipes: [wallA, floorA], a: only(j1), b: only(j2), merged: only(m), none: [TP.mergeJ(null, j2) === j2, TP.mergeJ(j1, null) === j1] };
})();
// the format check on packs that carry 0.17 families (spans, panels, lofts, thin forms, voids, tables, shared parameters)
const sq = [['0', '0'], ['W', '0'], ['W', '100'], ['0', '100']];
const fam = (key, o = {}) => ({ format: 'cadcraft-family', version: 1, key, name: key, kind: 'generic', host: 'none', params: [{ key: 'W', kind: 'length', value: 100 }], solids: [{ id: 's1', op: 'box', style: 'solid', x0: '0', y0: '0', z0: '0', x1: 'W', y1: '300', z1: '400' }], booleans: [], ...o });
const pts = [{ name: 'A', at: [0, 0, 0] }, { name: 'B', at: [2000, 0, 0] }, { name: 'C', at: [2000, 0, 1200] }];
const fams = [fam('fam-plain'), fam('fam-points', { points: pts, solids: [{ id: 's1', op: 'span', style: 'solid', from: 1, to: 2, shape: 'rect', width: '50', height: '100' }, { id: 's2', op: 'panel', style: 'solid', pts: [1, 2, 3], thickness: '20', side: 'front' }] }),
  fam('fam-loft', { solids: [{ id: 's1', op: 'loft', style: 'solid', sections: [{ at: '0', profile: sq }, { at: '1', profile: sq }], path: [['0', '0', '0'], ['0', '0', '1000']] }] }), fam('fam-thin', { solids: [{ id: 's1', op: 'extrude', style: 'solid', plane: 'xy', at: '0', profile: sq.slice(0, 2), depth: '100', thin: { t: '5', side: 'left', ends: 'square' } }] }),
  fam('fam-void', { solids: [{ id: 's1', op: 'box', style: 'solid', x0: '0', y0: '0', z0: '0', x1: 'W', y1: '300', z1: '400' }, { id: 's2', op: 'box', style: 'solid', void: true, x0: '0', y0: '0', z0: '0', x1: 'W', y1: '300', z1: '400' }] }),
  fam('fam-table', { version: 8, tables: [{ name: 'Pipe', columns: [{ key: 'DN', kind: 'number' }, { key: 'OD', kind: 'length' }], rows: [[15, 21.3], [20, 26.9]] }], params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, lookup: { table: 'Pipe', read: 'OD', keys: [{ col: 'DN', param: 'DN' }], match: 'exact' } }] }),
  fam('fam-shared', { params: [{ key: 'W', kind: 'length', value: 600, min: 100, max: 2000, shared: { guid: 'a1b2c3d4-0000-4000-8000-000000000001', type: 'LENGTH' } }] }),
  fam('fam-bad-loft', { solids: [{ id: 's1', op: 'loft', style: 'solid', sections: [{ at: '0', profile: sq }], path: [['0', '0', '0'], ['0', '0', '1000']] }] }), { ...fam('fam-v9'), version: 9 }, fam('fam-pts-host', { host: 'wall', kind: 'door', points: pts })];
const packOf = (types, o = {}) => ({ format: 'cadcraft-type-pack', version: 1, name: 'p', made: '2026-12-30', unit: 'mm', materials: [], types, ...o });
const reads = [];
for (const [name, input, shown] of [['one family', packOf([], { families: [fams[0]] })], ['points', packOf([], { families: [fams[1]] })], ['loft', packOf([], { families: [fams[2]] })], ['thin', packOf([], { families: [fams[3]] })], ['void', packOf([], { families: [fams[4]] })], ['table', packOf([], { families: [fams[5]] })], ['shared', packOf([], { families: [fams[6]] })],
  ['all good', packOf([], { families: fams.slice(0, 7) })], ['bad loft', packOf([], { families: [fams[7]] })], ['version 9', packOf([], { families: [fams[8]] })], ['points on a door', packOf([], { families: [fams[9]] })], ['all', packOf([], { families: fams })], ['dup keys', packOf([], { families: [fams[0], fams[0]] })], ['not a family', packOf([], { families: [5, null, {}] })],
  ['too many', packOf([], { families: Array.from({ length: 300 }, (_, i) => fam('fam-' + i)) }), { $families: 300 }], ['as text', JSON.stringify(packOf([], { families: [fams[1], fams[2]] }))]]) {
  let o; try { o = clean(TP.readTypePack(input)); } catch (e) { o = { threw: String(e.message) }; }
  reads.push({ name, input: shown ?? (typeof input === 'string' ? { $text: input } : input), out: o });
}
// the stored families of a model: a pack made from it and read back
await sc('families', 'open', [{ fn: 'store', recipe: fams[0] }, { fn: 'store', recipe: fams[1] }, { fn: 'store', recipe: fams[2] }, { fn: 'store', recipe: fams[4] },
  { fn: 'make', opts: { keys: [], families: 'all' } }, { fn: 'make', opts: { keys: [], families: ['fam-points', 'fam-loft'] } }, { fn: 'make', opts: { keys: [], families: ['fam-none'] } }, { fn: 'make', opts: { keys: ['ext-2x6'], families: [] } }, { fn: 'make', opts: { keys: ['ext-2x6'], families: 'all', values: 'all' } }]);
const file = path.join(out, 'type_pack_make_oracle.json');
fs.writeFileSync(file, JSON.stringify({ scenarios, reads, merged }));
console.log('bytes', fs.statSync(file).size, 'scenarios', scenarios.length, 'reads', reads.length);
for (const s of scenarios) console.log(s.name, s.op.threw ?? '', JSON.stringify(s.op.result?.results?.map((r) => (r.threw ? 'T:' + r.threw : 'ok'))));

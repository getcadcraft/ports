// The Node oracle for classify/classify.js and classify-model.js (BimCraft 0.17.0): the pure rules (systemOf, codeLooksRight, effective, readPack, csv,
// packFromCsv, packToCsv, packIndex, readDefaults, defaultFor, cleanRecord) and the IFC side (the project record, setCode, codesOf, effectiveCodes,
// syncClassDefaults, the dictionary entries, anyByGuid) on the base models of data/wall_write_bases_oracle.json. Each model scenario runs its steps
// in ONE change and records what every step returned or threw and every line that changed.
//   node tests/classify_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean } from './wall_e_common.mjs';
let st = 1;
const mb = () => { st = (st + 0x6D2B79F5) >>> 0; const a = st; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return (t ^ (t >>> 14)) >>> 0; };
Object.defineProperty(globalThis, 'crypto', { value: { getRandomValues: (b) => { for (let i = 0; i < b.length; i++) b[i] = mb() & 255; return b; } }, configurable: true });
const B = await boot(process.argv[4]);
const { imp } = B;
const C = await imp('classify/classify.js'), CM = await imp('classify-model.js'), U = await imp('ifc-util.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const bases = Object.fromEntries(Object.entries(JSON.parse(fs.readFileSync(path.join(out, 'wall_write_bases_oracle.json'), 'utf8')).info).map(([k, v]) => [k, v.text]));
// ------------------------------------------------------------------------------------------------ the pure rules
const pure = [];
// a very long input is recorded as a marker the Rust test expands: { $repeat: [text, n] } or { $csv: rows }
const P = (fn, args, f, shown) => { let o; try { o = { ok: clean(f(...args)) }; } catch (e) { o = { threw: String(e.message) }; } pure.push({ fn, args: shown ?? args, out: o }); };
for (const n of ['Uniclass 2015', 'Uniclass2015 Ss', 'OmniClass Table 21', 'Uniformat II', 'UNIFORMAT 2010', 'OCCS Table 22', 'occs', 'IFC', '', null, undefined, 'Foo', 'uni class', 'Omni-Class', 12]) P('systemOf', [n], C.systemOf);
for (const s of ['  a\u0001b  c\u007f\u009fd ', 'x'.repeat(100), null, undefined, 12, ['a', 'b'], { a: 1 }, '\ufeffbom', 'tab\tand\nnewline']) { P('cleanCode', [s], C.cleanCode); P('cleanTitle', [s], C.cleanTitle); }
for (const [s, c] of [['uniclass', 'EF_25_10'], ['uniclass', 'EF'], ['uniclass', 'Ef_25_10_20_30_40'], ['uniclass', 'EF_25_10_20_30_40'], ['uniclass', 'EF_2_10'], ['uniclass', 'ef_25'], ['uniclass', 'E'], ['uniclass', 'EF_25_10_'],
  ['omniclass', '21-02 20 10'], ['omniclass', '21-02'], ['omniclass', '21-02 20'], ['omniclass', '21-02 20 10 10 10 10 10'], ['omniclass', '21-02 20 10 10 10 10'], ['omniclass', '21-02  20'], ['omniclass', '1-02 20'],
  ['uniformat', 'B2010'], ['uniformat', 'B'], ['uniformat', 'B20'], ['uniformat', 'B201'], ['uniformat', 'B2010.10'], ['uniformat', 'B2010.1234567'], ['uniformat', 'B2010.12345678'], ['uniformat', 'b2010'], ['uniformat', 'B20.10'],
  ['nope', 'x'], ['uniclass', ''], ['uniclass', null], ['uniformat', 'B2010..']]) P('codeLooksRight', [s, c], C.codeLooksRight);
P('effective', [{ uniclass: { code: 'A', title: 'a' } }, { uniclass: { code: 'B', title: 'b' }, omniclass: { code: 'O' } }, { uniformat: { code: 'F' }, omniclass: { code: 'Z', title: 'z' } }], C.effective);
P('effective', [{}, {}, {}], C.effective); P('effective', [undefined, undefined, undefined], C.effective); P('effective', [{ uniclass: { code: '' } }, { uniclass: { code: 'T' } }, {}], C.effective); P('effective', [null, null, { uniformat: { code: 'D', title: 'dd' } }], C.effective);
const pack = (o = {}) => ({ format: 'cadcraft-classification-pack', version: 1, system: 'uniclass', id: 'My Pack!', name: ' Mine ', edition: 'v1', publisher: 'NBS', source: { name: 'Source', url: 'https://x', other: 'dropped', licence: '' }, redistributable: true, rows: [['Ss_25_10', 'Walls'], ['Ss_25_20', 'Roofs']], ...o });
const packs = [pack(), pack({ table: 'T21', attribution: ' By me ', verified: true, id: undefined, name: undefined }), pack({ version: 2 }), pack({ format: 'x' }), pack({ system: 'nope' }), pack({ rows: 'x' }), pack({ rows: [] }), pack({ source: {} }), pack({ source: null }), pack({ source: { url: ' ' } }),
  pack({ rows: [['A', 'a'], ['A', 'again']] }), pack({ rows: [['A']] }), pack({ rows: [['', 'x']] }), pack({ rows: [['A', '<b>x']] }), pack({ rows: [['< / script', 'x']] }), pack({ rows: [['A', 'a < b']] }), pack({ rows: [['A', 'a <! b']] }), pack({ rows: [[1, 2]] }), pack({ rows: [['A', null]] }),
  pack({ redistributable: 'yes', verified: 1 }), pack({ source: { name: 'n', fetched: 12, newer: 'x'.repeat(500) } }), [], null, 'text', 5, pack({ id: '', name: '' }), pack({ id: '---', name: 'x' }), pack({ id: 'Ünï Çode 12', name: 'x' })];
for (const p of packs) P('readPack', [p], C.readPack);
P('readPack', [JSON.stringify(pack())], C.readPack); P('readPack', ['\ufeff' + JSON.stringify(pack())], C.readPack); P('readPack', ['{nope'], C.readPack); P('readPack', ['x'.repeat(6 * 1024 * 1024 + 1)], C.readPack, [{ $repeat: ['x', 6 * 1024 * 1024 + 1] }]);
for (const t of ['a,b\n"c,d",e\r\n\r\n,,\n"x ""q"" y",z', 'a;b;c\n1;2;3', 'a\tb\n1\t2', 'a;b,c;d\n1;2', '"multi\nline",x\n', '', '\ufeffCode,Title\nA,b', 'x', 'a,b\r', 'a,b\r\rc,d', '"a"b,c', ',\n,\nx,y', 'a\tb;c;d,e\n']) P('csvRows', [t], C.csvRows);
const O = { system: 'uniclass', name: 'Office', edition: 'v9', source: 'Mine', licence: 'Mine too' };
const csvs = ['Code,Title\nEF_25_10,Walls\nEF_25_20,Roofs\n', 'Title of the table\nDate\nCode,Title\nA,b\nC,d\n', 'Number;Name\n1;one\n2;two\n', 'No.,Description,Other\n1,one,x\n2,two,y\n', 'Identifier\tTitle\nI1\tt1\n', 'x,y\n1,one\n2,two\n', 'Code,Title\nA,b\nA,again\n=bad,x\n\'=ok,\'+t\n,empty\n<b>,x\nZ,<i>t\n', 'Code,Title\n', 'Level 1 Title,Level 2 Title,Code\nt1,t2,C1\n', 'Item Reference,Name\nR1,n1\n', 'OmniClass Number,OmniClass Title\n21-02 20 10,Walls\n', 'Code\nA\nB\n', 'Title,Title\nA,B\n', '', '   \n  \n'];
for (const t of csvs) P('packFromCsv', [t, O], C.packFromCsv);
P('packFromCsv', ['Code,Title\n' + Array.from({ length: 60001 }, (_, i) => 'C' + i + ',t').join('\n'), O], C.packFromCsv, [{ $csv: 60001 }, O]);
P('packFromCsv', ['Code,Title\n' + Array.from({ length: 60000 }, (_, i) => 'C' + i + ',t').join('\n'), O], (t, o) => { const r = C.packFromCsv(t, o); return { ok: r.ok, n: r.pack?.rows.length, skipped: r.skipped }; }, [{ $csv: 60000 }, O]);
P('packFromCsv', ['Code,Title\nA,b\n', { system: 'omniclass' }], C.packFromCsv); P('packFromCsv', ['Code,Title\nA,b\n', { system: 'nope' }], C.packFromCsv); P('packFromCsv', ['Code,Title\nA,b\n', { system: 'uniformat', name: 'Ünï 2020!', edition: 'e'.repeat(120) }], C.packFromCsv);
P('packFromCsv', [null, { system: 'uniclass' }], C.packFromCsv);
const good = C.readPack(pack({ rows: [['=cmd', 'x'], ['A,B', 'say "hi"'], ['-1', 'minus'], ['@x', 'at'], ['plain', 'multi\nline'], ['T\tab', 'x'], ['+1', '']] })).pack;
P('packToCsv', [good], C.packToCsv);
const ix = (list) => { const i = C.packIndex(list); return { has: (s) => i.has(s), count: (s) => i.count(s), find: (s, c) => i.find(s, c), search: (s, t, l) => i.search(s, t, l) }; };
const idxPacks = [C.readPack(pack({ id: 'a', rows: [['Ss_25_10', 'Wall systems'], ['Ss_25_20', 'Roof systems'], ['EF_25_10', 'Walls'], ['EF_25_11', 'Wall finishes'], ['Pr_20', 'Products wall']] })).pack, C.readPack(pack({ id: 'b', rows: [['ss_25_10', 'dup other pack'], ['Zz_1', 'Zed wall']] })).pack, C.readPack(pack({ system: 'omniclass', id: 'o', rows: [['21-02 20 10', 'Exterior walls']] })).pack, { system: 'uniformat' }, null];
for (const [fn, a] of [['has', ['uniclass']], ['has', ['omniclass']], ['has', ['uniformat']], ['count', ['uniclass']], ['count', ['nope']], ['find', ['uniclass', ' ss_25_10 ']], ['find', ['uniclass', 'nope']], ['find', ['omniclass', '21-02 20 10']], ['find', ['uniclass', null]],
  ['search', ['uniclass', 'ss', 30]], ['search', ['uniclass', 'wall', 30]], ['search', ['uniclass', 'wall', 2]], ['search', ['uniclass', 'EF_25', 1]], ['search', ['uniclass', '  ', 30]], ['search', ['nope', 'x', 30]], ['search', ['uniclass', 'wall   system', 30]], ['search', ['uniclass', 'ss_25_1', 30]], ['search', ['uniclass', null, 30]]]) P('index.' + fn, a, (...x) => ix(idxPacks)[fn](...x));
const defs = (o = {}) => ({ format: 'cadcraft-classification-defaults', version: 1, system: 'uniclass', pack: ' pack ', verified: true, note: ' a note ', classes: { IfcWall: 'Ss_25_10', 'IfcSlab.ROOF': 'Ss_30_10', 'IfcSlab.BASESLAB': ' Ss_30_20 ', Bad: 'x', 'ifcWall': 'x', 'IfcDoor.': 'x', 'IfcDoor.lower': 'x', IfcEmpty: '', IfcNum: 12, 'IfcWindow.A_B': 'Ss_32' }, ...o });
for (const d of [defs(), defs({ version: 2 }), defs({ system: 'x' }), defs({ classes: null }), defs({ classes: 'x' }), defs({ classes: [] }), defs({ verified: 'yes', pack: undefined, note: undefined }), null, [], { format: 'x' }, defs({ format: 'x' })]) P('readDefaults', [d], C.readDefaults);
const dd = C.readDefaults(defs());
for (const [c, p] of [['IfcSlab', 'ROOF'], ['IfcSlab', 'roof'], ['IfcSlab', 'FLOOR'], ['IfcSlab', ''], ['IfcWallStandardCase', ''], ['IfcWallElementedCase', 'X'], ['IfcWall', undefined], ['IfcNope', ''], ['', ''], [null, null], ['IfcSlab', 'BASESLAB'], ['IfcWindow', 'a_b']]) P('defaultFor', [dd, c, p], C.defaultFor);
P('defaultFor', [null, 'IfcWall', ''], C.defaultFor); P('defaultFor', [{}, 'IfcWall', ''], C.defaultFor);
const recs = [null, undefined, 5, 'x', [], {}, { systems: ['uniclass', 'nope', 'uniclass', 'omniclass', 5], defaults: true, schedules: 1, defaultCodes: { uniclass: { IfcWall: ['Ss_25_10', 'Walls'], 'IfcSlab.ROOF': 'Ss_30', Bad: ['x'], IfcEmpty: [''], IfcTitleless: ['T1'] }, nope: { IfcWall: 'x' }, omniclass: 'x', uniformat: {}, omni: [] },
  editions: { uniclass: ' v1.40 ', nope: 'x', omniclass: '', uniformat: 'e'.repeat(120) } }, { defaultCodes: [], editions: [] }, { defaultCodes: { uniclass: ['a'] } }, { defaultCodes: { uniclass: Object.fromEntries(Array.from({ length: 205 }, (_, i) => ['IfcT' + 'abcdefghij'[i % 10] + 'abcdefghijklmnopqrstuvwxyz'[Math.floor(i / 10) % 26] + 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'[Math.floor(i / 260)], 'C' + i])) } }];
for (const r of recs) P('cleanRecord', [r], CM.cleanRecord);
// ------------------------------------------------------------------------------------------------ the model
const scenarios = [];
const sc = async (name, base, steps, textOverride) => {
  const text = textOverride ?? bases[base];
  const o = await B.runOp(name, text, (w) => {
    st = 1;
    const guids = { walls: U.ids(w.api, w.mid, 'IFCWALL').map((i) => w.guidOf(i)), types: U.ids(w.api, w.mid, 'IFCWALLTYPE').map((i) => w.guidOf(i)), spaces: U.ids(w.api, w.mid, 'IFCSPACE').map((i) => w.guidOf(i)) };
    const any = CM.anyByGuid(w);
    const tid = (t) => (t.startsWith('w') ? any(guids.walls[+t.slice(1)]) : t.startsWith('t') ? any(guids.types[+t.slice(1)]) : t.startsWith('s') ? any(guids.spaces[+t.slice(1)]) : null);
    const gid = (id) => (id === null || id === undefined ? null : w.guidOf(id));
    const rowJ = (r) => ({ system: r.system, systemName: r.systemName, code: r.code, title: r.title, rel: r.rel, ref: r.ref, isDefault: r.isDefault, edition: r.edition ?? null, location: r.location ?? null });
    const dictJ = (m) => [...m.entries()].map(([id, v]) => [id, v]);
    const results = [];
    for (const s of steps) {
      let r;
      try {
        switch (s.fn) {
          case 'readRec': r = CM.readProjectClassification(w); break;
          case 'writeRec': r = CM.writeProjectClassification(w, s.rec); break;
          case 'index': { const ix = CM.classificationIndex(w); r = { byObject: [...ix.byObject.entries()].map(([id, rows]) => [id, rows.map(rowJ)]), typeOf: [...ix.typeOf.entries()] }; break; }
          case 'codes': { const c = CM.codesOf(w, tid(s.t)); r = { ...c, typeId: c.typeId }; break; }
          case 'setCode': r = CM.setCode(w, tid(s.t), s.system, s.code, s.title ?? '', { isDefault: !!s.isDefault, edition: s.edition ?? '', ...(s.fresh ? { ix: CM.classificationIndex(w) } : {}) }); break;
          case 'sync': r = CM.syncClassDefaults(w); break;
          case 'effective': r = [...CM.effectiveCodes(w, s.system).entries()]; break;
          case 'dictNames': r = CM.dictionaryNames(w); break;
          case 'dictCodes': r = dictJ(CM.dictionaryCodes(w, s.name)); break;
          case 'setDict': r = CM.setDictionaryCode(w, tid(s.t), s.dict, s.entry); break;
          case 'any': r = gid(any(s.guid ?? (s.t ? w.guidOf(tid(s.t)) : null))); break;
          default: throw new Error('step ' + s.fn);
        }
        results.push({ ok: clean(r) ?? null });
      } catch (e) { results.push({ threw: String(e.message) }); }
    }
    return { results };
  });
  scenarios.push({ name, base, steps, op: o });
};
const REC = { systems: ['uniclass', 'uniformat'], defaults: true, schedules: true, defaultCodes: { uniclass: { IfcWall: ['Ss_25_10', 'Wall systems'], 'IfcWall.STANDARD': ['Ss_25_11', 'Standard walls'], IfcSlab: ['Ss_30_10', 'Slabs'] }, uniformat: { IfcWall: ['B2010', 'Exterior walls'] } }, editions: { uniclass: 'v1.40' } };
const SC = (t, system, code, title, o = {}) => ({ fn: 'setCode', t, system, code, title, ...o });
await sc('record', 'open', [{ fn: 'readRec' }, { fn: 'writeRec', rec: REC }, { fn: 'readRec' }, { fn: 'writeRec', rec: { systems: ['uniclass', 'uniclass', 'x'], defaultCodes: { uniclass: ['x'] }, editions: { uniclass: ' e ' } } }, { fn: 'readRec' }, { fn: 'writeRec', rec: null }, { fn: 'readRec' }]);
await sc('set-own', 'open', [SC('w0', 'uniclass', 'Ss_25_10', 'Walls'), SC('w0', 'uniclass', 'Ss_25_10', 'Walls'), SC('w0', 'uniclass', 'Ss_25_10', ''), SC('w0', 'uniclass', 'Ss_25_10', 'Renamed'), { fn: 'codes', t: 'w0' }, SC('w0', 'omniclass', '21-02 20 10', 'Exterior', { edition: 'ed 2' }), SC('w0', 'uniformat', 'B2010', ''),
  { fn: 'codes', t: 'w0' }, { fn: 'index' }, SC('w0', 'uniclass', '', ''), SC('w0', 'uniclass', '', ''), { fn: 'codes', t: 'w0' }, { fn: 'index' }, SC('w0', 'omniclass', ' ', ''), { fn: 'effective', system: 'uniformat' }]);
await sc('set-shared', 'open', [SC('w0', 'uniclass', 'Ss_25_10', 'Walls'), SC('w1', 'uniclass', 'Ss_25_10', 'Walls'), SC('w2', 'uniclass', 'Ss_25_10', 'Other title'), { fn: 'index' }, SC('w0', 'uniclass', '', '', { fresh: true }), { fn: 'index' }, SC('w1', 'uniclass', '', ''), SC('w2', 'uniclass', '', ''), { fn: 'index' }, SC('w3', 'uniclass', 'A', '', { fresh: true }), SC('w3', 'uniclass', 'B', '', { fresh: true })]);
await sc('set-type', 'open', [SC('t0', 'uniclass', 'Ss_25_10', 'Walls'), { fn: 'codes', t: 'w0' }, { fn: 'codes', t: 'w6' }, SC('w0', 'uniclass', 'Ss_99', 'Own'), { fn: 'codes', t: 'w0' }, SC('w0', 'uniclass', '', ''), { fn: 'codes', t: 'w0' }, { fn: 'effective', system: 'uniclass' }, { fn: 'index' }]);
await sc('set-errors', 'open', [SC('w0', 'nope', 'X', 'x'), SC('w0', 'UNICLASS', 'X', 'x'), SC('w0', 'uniclass', 'X'.repeat(80), 'T'.repeat(300)), { fn: 'index' }, { fn: 'codes', t: 'w0' }]);
await sc('defaults', 'open', [{ fn: 'sync' }, { fn: 'writeRec', rec: REC }, { fn: 'sync' }, { fn: 'sync' }, { fn: 'index' }, SC('w0', 'uniclass', 'Ss_77', 'Own wins'), { fn: 'sync' }, { fn: 'codes', t: 'w0' }, { fn: 'codes', t: 'w1' }, SC('t1', 'uniformat', 'B3000', 'Type code'), { fn: 'sync' }, { fn: 'codes', t: 'w1' }, { fn: 'codes', t: 'w2' }, { fn: 'index' },
  { fn: 'writeRec', rec: { ...REC, defaultCodes: { uniclass: { IfcWall: ['Ss_25_12', 'Changed'] }, uniformat: {} } } }, { fn: 'sync' }, { fn: 'index' }, { fn: 'writeRec', rec: { ...REC, defaults: false } }, { fn: 'sync' }, { fn: 'index' }, { fn: 'sync' }, { fn: 'effective', system: 'uniclass' }]);
await sc('defaults-class', 'room', [{ fn: 'writeRec', rec: { systems: ['omniclass'], defaults: true, defaultCodes: { omniclass: { IfcWall: ['21-02 20 10', 'Walls'], IfcSpace: ['13-11 00', 'Spaces'], IfcNothing: ['x', 'y'] } } } }, { fn: 'sync' }, { fn: 'index' }, { fn: 'codes', t: 's0' }, { fn: 'effective', system: 'omniclass' }, { fn: 'sync' }]);
await sc('defaults-no-project-record', 'ab', [{ fn: 'sync' }, SC('w0', 'uniclass', 'A', 'a'), { fn: 'sync' }, { fn: 'readRec' }, { fn: 'index' }]);
const DICT = { name: 'bSDD', version: '1.0', organization: 'buildingSMART', uri: 'https://identifier.buildingsmart.org/uri/x' };
await sc('dictionary', 'open', [{ fn: 'setDict', t: 'w0', dict: DICT, entry: { code: 'wall-1', name: 'Wall', uri: 'https://x/wall-1' } }, { fn: 'setDict', t: 'w0', dict: DICT, entry: { code: 'wall-1', name: 'Wall', uri: 'https://x/wall-1' } }, { fn: 'setDict', t: 'w1', dict: DICT, entry: { code: 'wall-1', name: 'Wall', uri: 'https://x/wall-1' } },
  { fn: 'setDict', t: 'w0', dict: DICT, entry: { code: 'wall-2', name: 'Wall two', uri: 'https://x/wall-2' } }, { fn: 'setDict', t: 't0', dict: { ...DICT, version: '' }, entry: { code: 'type-1' } }, { fn: 'setDict', t: 'w2', dict: { name: 'Other' }, entry: { code: 'o1', uri: 'u'.repeat(300) } },
  { fn: 'dictNames' }, { fn: 'dictCodes', name: 'bSDD' }, { fn: 'dictCodes', name: 'Other' }, { fn: 'dictCodes', name: 'none' }, { fn: 'codes', t: 'w0' }, { fn: 'codes', t: 'w3' }, { fn: 'index' },
  { fn: 'setDict', t: 'w0', dict: DICT, entry: { code: '' } }, { fn: 'setDict', t: 'w0', dict: { name: ' ' }, entry: { code: 'x' } }, { fn: 'setDict', t: 'w0', dict: DICT, entry: { code: 'wall-2', name: 'x', uri: 'https://x/wall-2' } }, { fn: 'index' }]);
await sc('any-by-guid', 'room', [{ fn: 'any', t: 'w0' }, { fn: 'any', t: 't1' }, { fn: 'any', t: 's1' }, { fn: 'any', guid: 'nope' }, { fn: 'any', guid: null }]);
const v23 = bases.open.replace(/FILE_SCHEMA\(\('IFC4'\)\)/, "FILE_SCHEMA(('IFC2X3'))");
let v23ok = false; try { await B.load(v23); v23ok = true; } catch (e) { /* not loadable */ }
if (v23ok) await sc('ifc2x3', 'open', [SC('w0', 'uniclass', 'Ss_25_10', 'Walls', { edition: 'e1' }), SC('w1', 'omniclass', '21-02 20 10', ''), SC('t0', 'uniformat', 'B2010', 'Ext'), { fn: 'setDict', t: 'w2', dict: DICT, entry: { code: 'wall-1', name: 'Wall', uri: 'u' } }, { fn: 'index' }, { fn: 'writeRec', rec: REC }, { fn: 'sync' }, { fn: 'codes', t: 'w3' }, SC('w0', 'uniclass', '', '')], v23);
const file = path.join(out, 'classify_oracle.json');
fs.writeFileSync(file, JSON.stringify({ pure, idxPacks, scenarios, v23: v23ok }));
console.log('bytes', fs.statSync(file).size, 'pure', pure.length, 'scenarios', scenarios.length, 'v23', v23ok);
for (const s of scenarios) console.log(s.name, s.op.threw ?? '', JSON.stringify(s.op.result?.results?.map((r) => (r.threw ? 'T:' + r.threw : 'ok'))));

// Node oracle for model-beams.js (BimCraft 0.17.0) on the base model tests/data/fp21b3_base.ifc: reads, then writer steps in ONE change each, with
// the model-ops `op` replaced by "run the body in this writer" (no follow-ups; they are the host's).
//   node tests/fp21b3_beams_oracle.mjs <out-dir> <scratch-dir> <release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, modWith, scenario, thrown } from './fp21b3_lib.mjs';
const OUT = process.argv[2], SCR = process.argv[3], B = await boot(process.argv[4]);
const text = fs.readFileSync(path.join(OUT, 'fp21b3_base.ifc'), 'utf8'), info = JSON.parse(fs.readFileSync(path.join(OUT, 'fp21b3_base_info.json'), 'utf8'));
const BM = await modWith(B, SCR, 'model-beams.js', ['writeBeam', 'piecesFor', 'topOf', 'depthOf'], true);
const COLM = await B.imp('model-columns.js'), LV = await B.imp('model-levels.js');
const ed0 = await B.load(text), { ModelWriter } = B;
const out = { read: [], ops: [] };
const rd = (name, f) => out.read.push({ name, ...(() => { const w = new ModelWriter(B.WebIFC, ed0.api, ed0.mid); try { return { r: clean(f(w)) }; } catch (e) { return { threw: thrown(e) }; } })() });
rd('all', (w) => BM.readBeams(w)); rd('l1', (w) => BM.readBeams(w, info.levels[0].id)); rd('l2', (w) => BM.readBeams(w, info.levels[1].id)); rd('none', (w) => BM.readBeams(w, 9999));
rd('cuts', (w) => BM.readBeamCuts(w));
rd('columnsAt', (w) => BM.readBeams(w).map((b) => BM.columnsAt(w, b)));
rd('blockoutVolume', (w) => BM.readBeams(w).map((b) => BM.blockoutVolume(w, b)));
const lvl = (i) => info.levels[i].id;
const BEAMS = (w) => BM.readBeams(w);
const run = (w, s) => {
  switch (s.fn) {
    case 'write': {
      const base = s.beam === undefined ? { ...BM.BEAM_DEFAULTS, storey: lvl(s.lv ?? 0), a: [100, 100], b: [3100, 100], id: null } : { ...BEAMS(w)[s.beam] };
      const b = { ...base, ...s.over }; if (s.fresh) b.id = null;
      return { id: BM.writeBeam(w, b) };
    }
    case 'remake': return { id: BM.remakeBeam(w, { ...BEAMS(w)[s.beam], ...s.over }) };
    case 'writeIn': return { id: BM.writeBeamIn(w, { storey: lvl(s.lv ?? 0), a: [100, 100], b: [3100, 600], ...s.over }) };
    case 'place': { const r = BM.placeBeams({ ...s.spec, storey: info.levels[s.lv ?? 0].guid })(w); return { id: r.id, ids: r.ids, n: r.made.size }; }
    case 'change': { const r = BM.changeBeam(BEAMS(w)[s.beam].guid, s.ch)(w); return { id: r.id, ids: r.ids }; }
    case 'changeGone': { BM.changeBeam('nope', {})(w); return {}; }
    case 'remove': { BM.removeBeams(s.beams.map((i) => BEAMS(w)[i].guid))(w); return {}; }
    case 'sync': return { n: BM.syncBeams(w) };
    case 'syncCuts': return { n: BM.syncBeamCuts(w) };
    case 'setCuts': BM.setBeamCuts(s.ch)(w); return {};
    case 'poke': { const b = BEAMS(w)[s.beam]; w.upsertPset(b.id, 'CadCraft_Beam', [['UsedTop', 'IFCLENGTHMEASURE', 1]]); return {}; }
    case 'readAll': return { r: clean(BEAMS(w)) };
    default: throw new Error(s.fn);
  }
};
const sc = async (name, steps) => out.ops.push(await scenario(B, name, text, steps, run));
const L2G = info.levels[1].guid, L3G = info.levels[2].guid;
const BO = (o) => ({ along: 0, length: 0, width: 0, depth: 0, across: 0, down: 0, ...o });
const wn = [
  ['rect', {}], ['steel', { shape: 'steel', section: 'W12X26' }], ['steel heb', { shape: 'steel', section: 'HEB200', material: 'timber' }], ['profile', { shape: 'profile', profileId: info.profile }], ['curved', { bulge: 0.3 }], ['curved neg', { bulge: -0.8, b: [2100, 1100] }],
  ['sloped', { endRise: 300 }], ['sloped neg', { endRise: -400 }], ['too steep', { endRise: 4000 }], ['curved sloped', { bulge: 0.2, endRise: 100 }], ['short', { b: [150, 100] }], ['small', { width: 8 }], ['small depth', { depth: 5 }], ['huge bulge', { bulge: 3 }],
  ['radius', { b: [200, 100], bulge: 2, width: 600 }], ['top level', { topLevel: L2G, topOffset: 100 }], ['top level 3', { topLevel: L3G }], ['height', { height: 2500 }], ['cut a', { cutA: 'on', cutB: 'off' }], ['cut junk', { cutA: 'x' }],
  ['part', { part: true }], ['guid', { guid: '0BBBBBBBBBBBBBBBBBBBBB' }], ['at columns', { a: [0, 0], b: [6000, 0] }], ['at columns clear', { a: [0, 0], b: [6000, 0], blockouts: [BO({ along: 100, length: 600, width: 500 }), BO({ along: 5900, length: 600, width: 500 })] }],
  ['blockouts', { blockouts: [BO({ along: 1500, length: 300, width: 150 }), BO({ along: 2500, length: 200, width: 100, depth: 150, down: 50, across: 20 })] }], ['blockouts steel', { shape: 'steel', section: 'HEB200', blockouts: [BO({ along: 1500, length: 300, width: 100, depth: 0 })] }],
  ['blockouts curved', { bulge: 0.2, blockouts: [BO({ along: 1500, length: 300, width: 150 })] }], ['blockouts sloped', { endRise: 100, blockouts: [BO({ along: 1500, length: 300, width: 150 })] }], ['blockouts small', { blockouts: [BO({ along: 1500, length: 3, width: 150 })] }],
  ['blockouts outside', { blockouts: [BO({ along: 1500, length: 300, width: 100, across: 900 })] }], ['blockouts ends', { blockouts: [BO({ along: 9000, length: 300, width: 100 })] }], ['nan rise', { endRise: NaN }],
];
for (const [n, over] of wn) await sc('write.new ' + n, [{ fn: 'write', lv: 0, over, fresh: true }]);
for (const beam of [0, 2, 4]) for (const [n, over] of (beam === 4 ? wn.filter((x) => ['rect', 'steel', 'profile', 'sloped', 'top level', 'cut a', 'at columns', 'blockouts', 'huge bulge'].includes(x[0])) : wn.slice(0, 20).concat(wn.slice(22, 26)))) await sc(`write.old ${beam} ${n}`, [{ fn: 'write', beam, over }]);
await sc('write.old 1 mixed', [{ fn: 'write', beam: 1, over: { shape: 'rect' } }, { fn: 'write', beam: 3, over: { endRise: 100 } }]);
await sc('rewrite twice', [{ fn: 'write', beam: 0, over: {} }, { fn: 'write', beam: 0, over: {} }, { fn: 'write', beam: 0, over: { blockouts: [] } }]);
await sc('remake', [{ fn: 'remake', beam: 0, over: { width: 350 } }, { fn: 'remake', beam: 2, over: { a: [100, 3900] } }]);
await sc('writeIn', [{ fn: 'writeIn', over: {} }, { fn: 'writeIn', lv: 1, over: { shape: 'steel', section: 'W12X26' } }]);
await sc('place', [{ fn: 'place', spec: { segs: [{ a: [0, 500], b: [3000, 500] }, { a: [0, 900], b: [3000, 1400], bulge: 0.2 }], width: 250, depth: 400, height: 2800 } }, { fn: 'place', lv: 1, spec: { segs: [{ a: [0, 0], b: [4000, 0] }], shape: 'steel', section: 'W12X26', topLevel: L3G } }]);
await sc('place.empty', [{ fn: 'place', spec: { segs: [] } }]); await sc('place.short', [{ fn: 'place', spec: { segs: [{ a: [0, 0], b: [10, 0] }] } }]);
const ch = [['move', { a: [10, 20], b: [3000, 40] }], ['size', { width: 400, depth: 700 }], ['top', { topLevel: L3G }], ['topoff', { topOffset: 120 }], ['height', { height: 2900 }], ['steel', { shape: 'steel', section: 'HEB200' }], ['mat', { material: 'timber' }], ['bulge', { bulge: 0.25 }], ['rise', { endRise: 150 }], ['cut', { cutA: 'off' }], ['same', {}],
  ['blockouts', { blockouts: [{ along: 1500, length: 300, width: 150 }] }], ['blockouts keep', { blockouts: [{ along: 3000, length: 400, width: 200, depth: 0, across: 0, down: 0 }, { along: 1500, length: 300, width: 150, depth: 200, across: 20, down: 100 }] }], ['blockouts more', { blockouts: [{ along: 3000, length: 400, width: 200, depth: 0, across: 0, down: 0 }, { along: 1500, length: 300, width: 150, depth: 200, across: 20, down: 100 }, { along: 800, length: 100, width: 100 }] }],
  ['blockouts bad', { blockouts: [{ along: 3000, length: 2, width: 200 }] }], ['blockouts clear', { blockouts: [] }]];
for (const [n, c] of ch) for (const beam of [0, 2, 4].filter((b) => b !== 4 || ['move', 'steel', 'rise', 'blockouts', 'top'].includes(n))) await sc(`change ${beam} ${n}`, [{ fn: 'change', beam, ch: c }]);
await sc('change.gone', [{ fn: 'changeGone' }]);
await sc('remove', [{ fn: 'remove', beams: [0, 3] }]); await sc('remove.none', [{ fn: 'remove', beams: [] }]);
await sc('sync', [{ fn: 'sync' }]); await sc('sync poke', [{ fn: 'poke', beam: 0 }, { fn: 'poke', beam: 2 }, { fn: 'sync' }, { fn: 'readAll' }]);
await sc('syncCuts', [{ fn: 'syncCuts' }]); await sc('cuts off', [{ fn: 'setCuts', ch: { cut: false } }, { fn: 'syncCuts' }, { fn: 'readAll' }, { fn: 'setCuts', ch: { cut: true, gap: 60 } }, { fn: 'syncCuts' }, { fn: 'readAll' }]);
await sc('cuts gap', [{ fn: 'setCuts', ch: { gap: 5000 } }]); await sc('cuts gap neg', [{ fn: 'setCuts', ch: { gap: -1 } }]); await sc('cuts gap ok', [{ fn: 'setCuts', ch: { gap: 10 } }]);
const parts = []; let cur = [], size = 0;
for (const o of out.ops) { const n = JSON.stringify(o).length; if (size + n > 450000 && cur.length) { parts.push(cur); cur = []; size = 0; } cur.push(o); size += n; }
parts.push(cur);
fs.writeFileSync(path.join(OUT, 'fp21b3_beams_oracle.json'), JSON.stringify({ read: out.read, parts: parts.length }));
parts.forEach((l, i) => fs.writeFileSync(path.join(OUT, `fp21b3_beams_ops${i}.json`), JSON.stringify(l)));
console.log('ok', JSON.stringify(out).length, out.ops.length, out.ops.filter((o) => o.threw).map((o) => o.name + ':' + o.threw).join(' | '));

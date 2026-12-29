// Oracle for blockparams_parts.rs (bpParts, defaultParts, statesFor, refChoices, bpInsertMatrix, literal0 of blockparams.js; CadCraft 0.17.0):
//   node blockparams_parts_oracle.mjs <0.17.0 app dir> > data/blockparams_parts_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const B = await import(path.join(APP, 'blockparams.js'));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const ents = [
  { type: 'line', x1: 0, y1: 0, x2: 10, y2: 0, bpk: 1 },
  { type: 'line', x1: 0, y1: 0, x2: 0, y2: 10, bpk: 2 },
  { type: 'circle', cx: 5, cy: 5, r: 2, bpk: 3 },
  { type: 'arc', cx: 0, cy: 0, r: 4, a0: 0, a1: 1.5, bpk: 4 },
  { type: 'text', x: 1, y: 1, h: 2, s: 'T', rot: 0.5 },
  { type: 'poly', pts: [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 5 }], bpk: 5 },
  { type: 'line', x1: 0, y1: 0, x2: 1, y2: 1, bpk: 1.5 },
  { type: 'insert', block: 'X', x: 3, y: 3, rot: 0.2 },
];
const raws = {
  vis: { params: [{ name: 'W', expr: '600', list: [300, 600, 900] }, { name: 'H', expr: '2*W' }, { name: 'N', expr: '2', kind: 'count' }],
    vis: [{ name: 'Door', objects: [1, 2, 3], states: [{ name: 'Open', show: [1, 2], when: 600 }, { name: 'Shut', show: [3], when: 300 }, { name: 'Gone', show: [] }], expr: 'W', def: 'Shut' },
      { name: 'Trim', objects: [4, 5], states: [{ name: 'On', show: [4, 5] }, { name: 'Off', show: [] }] }],
    tables: [{ name: 'Sizes', cols: ['W', 'N'], rows: [{ name: 'S', vals: [300, 1] }, { name: 'M', vals: [600, 2] }, { name: 'L', vals: [900, 3] }] }],
    grips: [{ t: 'list', x: '0', y: '0', table: 'Sizes' }, { t: 'list', x: '0', y: '0', vis: 'Door' }, { t: 'list', x: '0', y: '0', param: 'W' }, { t: 'list', x: '0', y: '0', param: 'H' }, { t: 'list', x: '0', y: '0', param: 'nope' }, { t: 'list', x: '1', y: '0', vis: 'Trim' }] },
  acts: { params: [{ name: 'W', expr: '10' }, { name: 'A', expr: '30' }],
    vis: [{ name: 'V', objects: [3], states: [{ name: 'on', show: [3] }, { name: 'off', show: [] }], def: 'off' }],
    acts: [{ t: 'stretch', x0: '5', y0: '-1', x1: '20', y1: '20', dx: 'W - 10', dy: '0' }, { t: 'rotate', a: 'A', cx: '0', cy: '0', keys: [4, 5] }, { t: 'move', dx: '1', dy: '2', when: 'W > 5' }, { t: 'scale', s: '2', cx: '0', cy: '0', keys: [3] }, { t: 'mirror', x0: '0', y0: '0', x1: '1', y1: '1', keys: [1] }, { t: 'array', n: '3', dx: '4', dy: '0', keys: [2] }, { t: 'polar', n: '3', cx: '0', cy: '0', a: '90', keys: [5] }, { t: 'set', key: 3, f: { r: 'W / 2' } }, { t: 'label', key: 1, text: 'W={W}' }], k: 2 },
  plain: { params: [{ name: 'W', expr: '3' }] },
  novis: { params: [{ name: 'W', expr: '3' }], vis: [] },
};
const refs = [null, undefined, {}, { vals: { W: '900' } }, { vals: { W: '300', N: '3' }, vis: { Door: 'Gone' } }, { vis: { Door: 'Open', Trim: 'Off' } }, { vals: { W: 'bad(' } }, { vis: { Door: 'nope' } }, { vals: { A: '45', W: '20' } }, { vals: { A: '1e9' } }];
const blocks = {};
const out = { ents, raws, refs: fix(refs), cases: [], mats: [], lit: [] };
for (const [name, raw] of Object.entries(raws)) {
  const bp = B.cleanBp(raw);
  const blk = { name, base: { x: 1, y: 2 }, entities: ents, ...(bp ? { bp } : {}) };
  blocks[name] = blk;
  const c = { name, bp: fix(bp), parts: refs.map((r) => fix(B.bpParts(blk, r))), def: fix(B.defaultParts(blk)), states: [], choices: [] };
  if (bp) {
    for (const v of ['Door', 'Trim', 'nope']) c.states.push({ v, rows: refs.map((r) => fix(B.statesFor(bp, v, r))) });
    for (const g of bp.grips || []) c.choices.push({ g: fix(g), rows: refs.map((r) => { const ch = B.refChoices(bp, r, g); return ch ? { title: ch.title, rows: ch.rows.map((row) => { const p = row.pick(); return { name: row.name, current: row.current, ok: p.ok, bp: fix(p.bp ?? null), error: p.error ?? null }; }) } : null; }) });
    c.choices.push({ g: { t: 'list' }, rows: refs.map(() => fix(B.refChoices(bp, null, { t: 'list' }))) });
  }
  out.cases.push(c);
}
for (const e of [{ x: 3, y: 4 }, { x: 3, y: 4, rot: 0.7, sx: 2, sy: -1 }, { x: 0, y: 0, rot: 1e6 }, { x: 1, y: 1, rot: -3, sx: 0, sy: 1 }, { x: 1, y: 1, rot: Math.PI / 2 }]) for (const blk of [{ base: { x: 1, y: 2 } }, { base: { x: 0, y: 0 } }, null]) out.mats.push({ e, base: blk ? blk.base : null, m: fix(B.bpInsertMatrix(e, blk)) });
for (const s of ['3', ' 4.5 ', '2*3', '', 'x', '1e3', '0x10', '-2', '1/2']) out.lit.push({ s, r: fix(B.literal0(s)) });
console.log(JSON.stringify(out));

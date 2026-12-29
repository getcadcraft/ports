// Oracle for stdlib_cards.rs and stdlib_items.rs (stdlib.js: FAMILIES, standardCards, cardDefaults, cardItem, memberPolys,
// placeMember; shapes/items.js; CadCraft 0.17.0):
//   node stdlib_cards_oracle.mjs <0.17.0 app dir> > data/stdlib_cards_oracle.json
// The words come from the catalog's `std.*` strings, kept in the JSON for the Rust test. The UK sections (the Blue Book's rows)
// are another slice's rows in the Rust table, so the cases leave out the families that come from that table.
import path from 'node:path';
import fs from 'node:fs';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const I = await imp('i18n.js');
const en = JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8'));
const strings = Object.fromEntries(Object.entries(en).filter(([k, v]) => k.startsWith('std.') && typeof v === 'string'));
I.init({ locale: 'en', strings });
const S = await imp('stdlib.js');
const M = await imp('m3d/model.js');
const { findSection } = await imp('shapes/sections.js');
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const out = { strings, families: [], cards: [], items: [], members: [], finds: [] };
const NOUK = (f) => f.group !== 'sections' || !/^(UB|UC|PFC|EA|UEA|SHS|RHS|CHS|CFSHS|CFRHS|CFCHS)$/.test(f.id);
for (const f of S.FAMILIES) out.families.push({ key: f.key, group: f.group, id: f.id, label: f.label, source: f.source, options: f.options, units: f.units ?? null });
// cards
for (const f of S.FAMILIES.filter(NOUK)) {
  const r = S.standardCards(f.key, '', 100000);
  out.cards.push({ key: f.key, q: '', limit: 100000, total: r.total, n: r.cards.length, first: r.cards.slice(0, 3), last: r.cards.slice(-2), every: r.cards.length < 60 ? r.cards : null,
    hash: r.cards.reduce((h, c) => (Math.imul(h, 31) + [...(c.name + c.model + c.size)].reduce((a, ch) => (Math.imul(a, 31) + ch.codePointAt(0)) | 0, 0)) | 0, 0) });
}
for (const [key, q, limit] of [['sec:W', 'w12', 60], ['sec:W', ' w 12 x 2 ', 5], ['sec:HSS', '8x8', 60], ['sec:IPE', 'ipe 2', 10], ['part:iso4017', 'm8', 60], ['part:iso4017', 'M1', 3], ['part:iso4032', 'zzz', 60], ['nope', '', 60], ['sec:Pipe', '', 4], ['part:iso4017', null, 0]]) {
  const r = S.standardCards(key, q, limit);
  out.cards.push({ key, q, limit, total: r.total, n: r.cards.length, first: r.cards, last: null, every: null, hash: null });
}
// items
const item = (key, size, opts) => { const r = S.cardItem(key, size, opts); out.items.push({ key, size, opts, defaults: fix(S.cardDefaults(key, size)), r: fix(r) }); };
for (const [k, s] of [['sec:W', 'W12X26'], ['sec:S', 'S6X12.5'], ['sec:C', 'C8X11.5'], ['sec:L', 'L4X4X1/2'], ['sec:L', 'L6X4X1/2'], ['sec:HSS', 'HSS8X6X1/2'], ['sec:Pipe', 'PIPE4STD'], ['sec:IPE', 'IPE200'], ['sec:HEA', 'HEA200'], ['sec:UPN', 'UPN100']]) {
  const name = (findSection(s) || S.standardCards(k, '', 1).cards[0] && { name: S.standardCards(k, '', 1).cards[0].name }).name;
  item(k, name, { view: 'section' });
  item(k, name, { view: 'elevation', length: 2500 });
}
item('sec:W', 'w12x26', {});
item('sec:W', 'W12X26', { view: 'elevation', length: 0 });
item('sec:W', 'W12X26', { view: 'elevation', length: 100001 });
item('sec:W', 'NOSUCH', {});
item('nope', 'x', {});
for (const f of S.FAMILIES.filter((x) => x.group === 'parts')) {
  const c = S.standardCards(f.key, '', 1000).cards;
  for (const z of [c[0], c[Math.floor(c.length / 2)], c[c.length - 1]]) item(f.key, z.size, {});
}
item('part:iso4017', 'M8', { length: 50 });
item('part:iso4017', 'M8', { length: 3 });
item('part:iso4017', 'M99', {});
item('part:iso4017', 'M8', { length: 'abc' });
item('part:spur-gear', S.standardCards('part:spur-gear', '', 1).cards[0].size, { teeth: 25, width: 12, bore: 8 });
// members
const mem = (name, sec, a, b, z0, k) => {
  let r;
  try {
    const p = S.memberPolys(sec, a, b, z0, k);
    const model = new M.Model();
    let iid = null, err = null;
    try { model.change('Member', (m) => { iid = S.placeMember(m, sec, a, b, z0, k); }); } catch (e) { err = String(e.message); }
    const inst = iid != null ? model.root.insts.get(iid) : null, def = inst && model.def(inst.def);
    r = { length: p.length, polys: fix(p.polys), placed: iid != null ? { iid, m: inst.m, verts: def.verts.size, faces: def.faces.size, name: def.name, volume: M.solidInfo(def).volume, closed: M.solidInfo(def).closed } : { err } };
  } catch (e) { r = { error: String(e.message) }; }
  out.members.push({ name, sec: sec.name, a, b, z0, k, r: fix(r) });
};
mem('beam', findSection('W12X26'), { x: 0, y: 0 }, { x: 3000, y: 4000 }, 0, 0.001);
mem('column', findSection('W12X26'), null, { x: 100, y: 200 }, 3000, 0.001);
mem('rhs', findSection('HSS8X6X1/2'), { x: 10, y: 10 }, { x: -2000, y: 10 }, 0, 0.001);
mem('chs', findSection('PIPE4STD'), null, { x: 0, y: 0 }, 2500, 0.001);
mem('zero', findSection('W12X26'), { x: 5, y: 5 }, { x: 5, y: 5 }, 0, 0.001);
mem('zero-column', findSection('W12X26'), null, { x: 5, y: 5 }, 0, 0.001);
mem('angle', findSection('L4X4X1/2'), { x: 0, y: 0 }, { x: 1500, y: -800 }, 0, 0.001);
// findSection spellings
for (const n of ['W12X26', 'w12x26', ' W12x26 ', 'IPE200', 'ipe 200', 'nope', 'W12X', '', 'L4X4X1/2', 'HEA200']) { const r = findSection(n); out.finds.push({ n, found: r ? r.name : null }); }
console.log(JSON.stringify(out));

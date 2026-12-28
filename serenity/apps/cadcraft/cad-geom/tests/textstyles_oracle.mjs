// Oracle for textstyles.rs and anno_scale_cad.rs (textstyles.js, the annotation-scale part of anno-scale-cad.js; CadCraft 0.17.0):
//   node textstyles_oracle.mjs <0.17.0 app dir> > data/textstyles_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const { Doc } = await import(path.join(APP, 'doc.js'));
const S = await import(path.join(APP, 'textstyles.js'));
const A = await import(path.join(APP, 'anno-scale-cad.js'));
const ents = [
  { type: 'text', x: 0, y: 0, h: 2.5, s: 'one' },
  { type: 'text', x: 1, y: 0, h: 3, s: 'two', style: 'Notes', font: 'Arial' },
  { type: 'text', x: 2, y: 0, h: 3, s: 'three', style: 'notes', wf: 2, obl: 0.2 },
  { type: 'text', x: 3, y: 0, h: 5, s: 'four', style: 'Ann', ann: true, as: 50 },
  { type: 'text', x: 4, y: 0, h: 5, s: 'five', style: 'Ann', ann: true, as: 50 },
  { type: 'text', x: 5, y: 0, h: 5, s: 'six', style: 'Ann' },
  { type: 'line', x1: 0, y1: 0, x2: 1, y2: 1 },
  { type: 'text', x: 6, y: 0, h: 2, s: 'seven', style: 'Zed', ann: true, as: 100 },
];
const styles = [['Notes', { font: 'Courier New', h: 3.5, wf: 0.8, obl: 0.1 }], ['Ann', { font: '', h: 2.5, wf: 1, obl: 0, ann: true }], ['Zed', { font: 'Arial|b1', h: 0, wf: 1, obl: 0 }], ['alpha', { font: 'Times New Roman', h: 0, wf: 1.2, obl: 0 }], ['Beta', { font: 'x', h: 0, wf: 1, obl: 0 }]];
const mk = (extra = {}) => { const d = new Doc(); d.load({ entities: ents, textStyles: styles, meta: { units: 'mm', lunits: 2, ...extra } }); return d; };
const snap = (d) => ({ cur: d.current.textStyle ?? null, styles: [...d.textStyles.entries()], ents: d.all().map((e) => ({ ...e })), list: S.listStyles(d), curName: S.currentName(d), fixed: S.fixedHeight(d), props: S.newTextProps(d) });
const out = { ents, styles, steps: [] };
const doc = mk({ annoScale: 25 });
const step = (name, r, d = doc) => out.steps.push({ name, r: r ?? null, snap: snap(d) });
step('init', null);
const ids = doc.all().filter((e) => e.type === 'text').map((e) => e.id);
out.ids = ids;
for (const n of ['notes', 'ANN', 'Standard', 'nope', '', 'beta']) step('find ' + n, { f: S.findName(doc, n), s: S.styleOf(doc, n) });
step('set Notes', S.setCurrent(doc, 'notes'));
step('set nope', S.setCurrent(doc, 'nope'));
step('set Ann', S.setCurrent(doc, 'ann'));
step('uses', { n: ['Notes', 'Ann', 'Standard', 'Zed', 'x'].map((n) => S.usersNotAnnotative(doc, n)) });
step('new a/b', S.newStyle(doc, 'a/b'));
step('new blank', S.newStyle(doc, ' '));
step('new exists', S.newStyle(doc, 'NOTES'));
step('new Fresh from Notes', S.newStyle(doc, 'Fresh', 'Notes'));
step('new Plain', S.newStyle(doc, 'Plain'));
step('new Bad', S.newStyle(doc, 'Bad', 'nope'));
step('modify Notes', S.modifyStyle(doc, 'notes', { font: 'Verdana;{x}', h: 4, wf: 0.5, obl: 0.3 }));
step('modify Notes junk', S.modifyStyle(doc, 'Notes', { h: -1, wf: 99, obl: 9 }));
step('modify missing', S.modifyStyle(doc, 'nope', {}));
step('modify Standard', S.modifyStyle(doc, 'Standard', { font: 'Arial', h: 3, wf: 1.5 }));
step('modify Ann h', S.modifyStyle(doc, 'Ann', { h: 3 }));
step('modify Zed ann', S.modifyStyle(doc, 'Zed', { ann: true, h: 2.5 }));
step('modify Zed unann', S.modifyStyle(doc, 'Zed', { ann: false }));
step('makeAnn Notes', S.makeUsersAnnotative(doc, 'Notes'));
step('makeAnn none', S.makeUsersAnnotative(doc, 'Fresh'));
step('makeAnn missing', S.makeUsersAnnotative(doc, 'nope'));
step('apply Fresh', S.applyStyle(doc, [ids[0], ids[5], 999], 'fresh'));
step('apply none', S.applyStyle(doc, [999], 'Fresh'));
step('apply missing', S.applyStyle(doc, ids, 'nope'));
step('apply Standard', S.applyStyle(doc, [ids[1], ids[2]], 'Standard'));
step('delete used', S.deleteStyle(doc, 'Ann'));
step('delete Standard', S.deleteStyle(doc, 'standard'));
step('delete missing', S.deleteStyle(doc, 'nope'));
step('delete Plain', S.deleteStyle(doc, 'plain'));
step('delete Fresh (current?)', S.deleteStyle(doc, 'Fresh'));
step('delete Beta', S.deleteStyle(doc, 'beta'));
// the annotation scale helpers and the heights
const d2 = mk(); const d3 = mk({ annoScale: 0 }); const d4 = mk({ units: 'in', lunits: 4, annoScale: 48 });
out.anno = [d2, d3, d4, doc].map((d) => ({ scale: A.annoScaleOf(d), n: A.annotatives(d).length }));
out.with = [d2, d4].flatMap((d) => d.all().filter((e) => e.type === 'text').slice(0, 4).flatMap((e) => [true, false].map((on) => A.withAnnotative(d, e, on))));
out.isAnno = ['text', 'dim', 'tolerance', 'line', 'arc', 'mleader'].map((t) => [t, A.isAnnoType({ type: t })]);
out.valid = [0.001, 0.01, 1, 100000, 100001, NaN, Infinity].map((v) => [String(v), A.annoScaleOf({ meta: { annoScale: v }, model: new Map() })]);
const hs = [];
for (const d of [d2, d4]) { for (const st of [{ h: 3 }, { h: 3, ann: true }, { h: 0, ann: true }, { ann: true, h: 2.5 }]) for (const h of [undefined, 5, 0]) for (const sc of [null, 10, 0]) hs.push([st, h ?? null, sc, S.modelHeightOf(d, st, h === undefined ? undefined : h, sc)]); }
out.heights = hs;
console.log(JSON.stringify(out));

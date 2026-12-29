// Oracle for xref_session.rs (xref-inplace.js 0.17.0: openLinkEdit, the follow hook, sessionEdits, keepLinkEdit, discardLinkEdit):
//   node xref_session_oracle.mjs <0.17.0 app dir> > data/xref_session_oracle.json
// (An undo of an erase is not used: the Rust Doc does not put an erased object back at its place in the draw order, ORS.4.)
// Three sessions on a fresh drawing (keep, discard, keep with the written drawing); each step's drawing is recorded.
import path from 'node:path';
import fs from 'node:fs';
const APP = process.argv[2];
const { Doc } = await import(path.join(APP, 'doc.js'));
const X = await import(path.join(APP, 'xref-inplace.js'));
const { init } = await import(path.join(APP, 'i18n.js'));
init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const KEYS = ['id', 'type', 'layer', 'color', 'x', 'y', 'h', 's', 'rot', 'block', 'sx', 'sy', 'x1', 'y1', 'x2', 'y2', 'cx', 'cy', 'r', 'a0', 'a1'];
const pick = (e) => Object.fromEntries(KEYS.filter((k) => e[k] !== undefined && e[k] !== null).map((k) => [k, e[k]]));
const mk = () => {
  const d = new Doc();
  d.load({
    entities: [
      { type: 'insert', block: 'Plan', x: 100, y: 50, sx: 2, sy: 2, rot: 0.5, layer: '0' },
      { type: 'line', x1: 0, y1: 0, x2: 5, y2: 5, layer: 'Foo' },
    ],
    layers: [{ name: 'Plan|Walls', color: 1 }, { name: 'Foo', color: 4 }, { name: 'Bar', color: 6 }],
    blocks: [
      { name: 'Plan', base: { x: 1, y: 2 }, xref: { src: 'plan.dwg' }, entities: [
        { type: 'line', x1: 0, y1: 0, x2: 10, y2: 0, layer: 'Plan|Walls', color: 3 }, { type: 'circle', cx: 4, cy: 4, r: 2, layer: '0' },
        { type: 'line', x1: 1, y1: 1, x2: 2, y2: 3, layer: 'Plan|Walls' }] },
      { name: 'Door', base: { x: 0, y: 0 }, entities: [{ type: 'line', x1: 0, y1: 0, x2: 1, y2: 0, layer: 'Bar' }] },
    ],
  });
  d.markSaved();
  return d;
};
const snap = (doc) => {
  const top = doc.undoStack[doc.undoStack.length - 1], re = doc.refEdit;
  return {
    model: [...doc.model.values()].map(pick), layers: [...doc.layers.values()].map((l) => [l.name, l.color, l.on]),
    blocks: [...doc.blocks.values()].map((b) => ({ name: b.name, base: b.base, xref: !!b.xref, ents: b.entities.map(pick) })),
    undo: doc.undoStack.length, redo: doc.redoStack.length, wall: top?.wall ?? null, dirty: !!doc.dirty, current: doc.layerState().current,
    ref: re ? { ids: [...re.ids], n: re.link.items.length, name: re.name, ref: re.ref } : null,
    hidden: [...doc.model.values()].map((e) => [e.id, doc.refHidden(e), doc.refFaded(e), doc.visible(e), doc.editable(e)]),
  };
};
const runs = [];
const scenario = (name, ending) => {
  const doc = mk(), steps = [];
  const S = (op, args, f) => { let r; try { r = f(); } catch (e) { r = { error: String(e.message) }; } steps.push({ op, args: fix(args), r: fix(r ?? null), snap: fix(snap(doc)) }); };
  S('open', { ref: 1, wall: 'WALL' }, () => X.openLinkEdit(doc, 1, { wall: 'WALL' }));
  const e1 = { type: 'line', x1: 20, y1: 20, x2: 30, y2: 25, layer: 'Foo' }, e2 = { type: 'insert', block: 'Door', x: 40, y: 40, sx: 1, sy: 1, rot: 0, layer: 'Bar' };
  S('add', { e: e1 }, () => { doc.change('ADD', () => { doc.add(e1); }); return 1; });
  S('add', { e: e2 }, () => { doc.change('ADD', () => { doc.add(e2); }); return 1; });
  S('update', { id: 3, patch: { x1: 5 } }, () => { doc.change('MOVE', () => { doc.update(3, { ...doc.get(3), x1: doc.get(3).x1 + 5 }); }); return 1; });
  S('remove', { id: 4 }, () => { doc.change('ERASE', () => { doc.remove(4); }); return 1; });
  S('update', { id: 1, patch: 'ref' }, () => { doc.change('X', () => {}); return 1; });
  S('edits', {}, () => X.sessionEdits(doc));
  ending(doc, S);
  S('undo', {}, () => doc.undo());
  S('undo', {}, () => doc.undo());
  runs.push({ name, steps });
};
scenario('keep', (doc, S) => S('keep', { wall: 'KEPT' }, () => { X.keepLinkEdit(doc, { wall: 'KEPT' }); return 1; }));
scenario('discard', (doc, S) => S('discard', {}, () => { X.discardLinkEdit(doc); return 1; }));
const written = { entities: [{ type: 'line', x1: 0, y1: 0, x2: 10, y2: 0, layer: 'Walls' }, { type: 'insert', block: 'Sub', x: 1, y: 1, layer: 'Walls' }], blocks: [{ name: 'Sub', base: { x: 0, y: 0 }, entities: [{ type: 'line', x1: 0, y1: 0, x2: 2, y2: 2, layer: 'Walls' }] }] };
scenario('keep-written', (doc, S) => S('keep', { wall: 'KEPT', written }, () => { X.keepLinkEdit(doc, { wall: 'KEPT', written }); return 1; }));
console.log(JSON.stringify({ written, runs }));

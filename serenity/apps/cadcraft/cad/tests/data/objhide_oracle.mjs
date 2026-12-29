// CC_APP=<the 0.17.0 app/ folder> node objhide_oracle.mjs > objhide_oracle.json
// Runs app/objhide.js (hideObjects, isolateObjects, showObjects, unhideAll, hiddenCount) of CadCraft 0.17.0 on a drawing with a layout,
// an off layer and a viewport, and reads doc.visible() and the events after every step.
const A = process.env.CC_APP || 'app';
const O = await import(A + '/objhide.js');
const { Doc } = await import(A + '/doc.js');
const L = (x, o = {}) => ({ type: 'line', layer: '0', x1: x, y1: 0, x2: x + 1, y2: 1, ...o });
const src = {
  layers: [{ name: '0' }, { name: 'Off', on: false }],
  entities: [L(0), L(1), L(2), L(3, { layer: 'Off' }), { type: 'viewport', layer: '0', x: 0, y: 0, w: 10, h: 10 }, L(5), L(6)],
  layouts: [{ name: 'Sheet', paper: { w: 100, h: 100 }, entities: [L(0), L(1)] }],
};
const scripts = {
  basic: [['hide', [1, 2, 99]], ['hide', [1, 2]], ['hide', [3]], ['count'], ['show', [2, 42]], ['show', [1, 3]], ['show', [1]], ['hide', []], ['unhide'], ['unhide']],
  isolate: [['isolate', [1]], ['count'], ['isolate', [2, 3]], ['isolate', []], ['isolate', [99]], ['isolate', [4]], ['unhide'], ['isolate', [5, 6, 7]], ['unhide']],
  erase: [['hide', [1, 2, 3]], ['erase', [2]], ['count'], ['erase', [1, 3]], ['count'], ['count'], ['hide', [6]], ['layout'], ['hide', [8, 9, 1]], ['count'], ['isolate', [9]], ['model'], ['count'], ['layout'], ['erase', [9]], ['count'], ['unhide'], ['model']],
  hiddenlayer: [['hide', [4]], ['isolate', [1]], ['unhide'], ['isolate', [6]], ['show', [2]], ['count']],
};
const out = { src, scripts: {} };
for (const [name, steps] of Object.entries(scripts)) {
  const doc = new Doc();
  doc.load(JSON.parse(JSON.stringify(src)));
  let ev = 0;
  doc.on((k) => { if (k === 'ors-hidden') ev++; });
  const rec = [];
  for (const [op, ids] of steps) {
    let r = null;
    if (op === 'hide') r = O.hideObjects(doc, ids);
    else if (op === 'isolate') r = O.isolateObjects(doc, ids);
    else if (op === 'show') r = O.showObjects(doc, ids);
    else if (op === 'unhide') r = O.unhideAll(doc);
    else if (op === 'count') r = O.hiddenCount(doc);
    else if (op === 'erase') doc.change('x', () => { for (const i of ids) doc.remove(i); });
    else if (op === 'layout') doc.setSpace('Sheet');
    else if (op === 'model') doc.setSpace(null);
    rec.push({ op, ids: ids || null, r, hidden: doc.orsHidden ? [...doc.orsHidden].sort((a, b) => a - b) : null, ver: doc.orsHiddenVersion ?? 0, ev,
      vis: [...doc.entities.values()].map((e) => [e.id, doc.visible(e)]), mvis: [...doc.model.values()].map((e) => [e.id, doc.visible(e)]) });
  }
  out.scripts[name] = rec;
}
console.log(JSON.stringify(out));

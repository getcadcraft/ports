// The Node oracle for ifc-edit.js's change list (BimCraft 0.16.0): the step numbers, saved state, groups, coalescing,
// folding, the exploded-view lock and the pin refusal, run on the wall-adopt fixture; writes tests/data/ifc_edit_oracle.json.
//   node tests/ifc_edit_oracle.mjs <out-dir> <bimcraft-0.16.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3]);
const APP = path.join(REL, 'app');
const { adoptFixture, GUID } = await import(pathToFileURL(path.join(REL, 'tests/tools/bimcraft-test/wall-adopt-fixture.mjs')).href);
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const quiet = (fn) => { const l = console.log, w = console.warn, e = console.error; console.log = console.warn = console.error = () => {}; try { return fn(); } finally { console.log = l; console.warn = w; console.error = e; } };
(await imp('i18n.js')).init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const WebIFC = await imp('ifc/api.js');
const { IfcModel } = await imp('ifc-model.js');
const { IfcEditor } = await imp('ifc-edit.js');
const out = process.argv[2];
fs.mkdirSync(out, { recursive: true });
const load = async (text) => { const eng = await IfcModel.create(WebIFC, null); quiet(() => eng.load(new TextEncoder().encode(text))); await 0; return new IfcEditor(WebIFC, eng); };
const tops = adoptFixture({ tops: true });
const END = 'ENDSEC;\nEND-ISO';
const text = tops;
const wallIds = (ed) => [...ed.api.GetLineIDsWithType(ed.mid, WebIFC.IFCWALL)].map(Number ? (x) => x : (x) => x);
const wall = (text.split('\n').find((l) => l.includes("IFCWALL('") && l.includes(",'W-A',")));
const wa = Number(wall.slice(1, wall.indexOf('=')));
const pinned = text.replace(END, `#90000=IFCPROPERTYSINGLEVALUE('Pinned',$,IFCBOOLEAN(.T.),$);\n#90001=IFCPROPERTYSET('0Pin0000000000000001',$,'CadCraft_Pin',$,(#90000));\n#90002=IFCRELDEFINESBYPROPERTIES('0Pin0000000000000002',$,$,$,(#${wa}),#90001);\n${END}`);
const noop = () => ({ journal: { created: [], before: new Map() }, id: undefined });
const join = (a, b) => ({ created: [...a.created, ...b.created], before: new Map([...b.before, ...a.before]) });
const sum = (c) => ({ kind: c.kind, label: c.label ?? null, verb: c.verb ?? '', serial: c.serial, by: c.by ?? null, coalesce: c.coalesce ?? null, id: c.kind === 'attr' ? c.id : null, value: c.kind === 'attr' ? c.value : null, old: c.kind === 'attr' ? c.old : null, children: c.children ? c.children.map(sum) : null });
const state = (ed) => ({ changes: ed.changes.map(sum), undone: ed.undone.map(sum), dirty: ed.dirty, unsavedSteps: ed.unsavedSteps, savedTop: ed.savedTop, canRedo: ed.canRedo, serial: ed.serial });
const scenarios = [];
const run = async (name, txt, actions) => {
  const ed = await load(txt), steps = [];
  for (const a of actions) {
    let threw = null, ret = null;
    Date.now = () => a.now ?? 0;
    try {
      quiet(() => {
        if (a.a === 'attr') ret = ed.setAttribute(a.id, a.attr, a.value);
        else if (a.a === 'model') ret = ed.modelChange(noop, { label: a.label, verb: a.verb ?? '', ...(a.by ? { by: a.by } : {}), ...(a.coalesce ? { coalesce: { ...a.coalesce, merge: join } } : {}), ...(a.keepLock ? { keepLock: true } : {}) }) && true;
        else if (a.a === 'undo') ret = ed.undo()?.kind ?? null;
        else if (a.a === 'redo') ret = ed.redo()?.kind ?? null;
        else if (a.a === 'group') ret = ed.group(a.mark, a.label)?.kind ?? null;
        else if (a.a === 'fold') ret = ed.foldLast(join);
        else if (a.a === 'saved') ed.markSaved();
        else if (a.a === 'lock') ed.lock = a.text;
        else if (a.a === 'remove') ret = ed.removeElements(a.ids).removed;
        else throw new Error('unknown ' + a.a);
      });
    } catch (e) { threw = String(e.message); }
    steps.push({ a, ret, threw, state: JSON.parse(JSON.stringify(state(ed), (k, v) => (v === undefined ? null : v))), names: a.a === 'attr' || a.a === 'undo' || a.a === 'redo' ? nameOf(ed, wa) : null });
  }
  scenarios.push({ name, text: txt === text ? 'tops' : 'pinned', steps });
};
const nameOf = (ed, id) => { try { return ed.api.GetLine(ed.mid, id, false).Name?.value ?? null; } catch { return 'ERR'; } };
const A = (id, v, now) => ({ a: 'attr', id: wa, attr: 'Name', value: v, now });
const M = (label, extra = {}) => ({ a: 'model', label, verb: 'Changed', ...extra });
const ck = (key, ms) => ({ key, ...(ms ? { ms } : {}) });
await run('serials-and-saved', text, [
  A(0, 'one'), A(0, 'two'), { a: 'saved' }, A(0, 'three'), { a: 'undo' }, { a: 'undo' }, { a: 'undo' }, { a: 'undo' }, { a: 'redo' }, { a: 'redo' },
  A(0, 'four'), { a: 'saved' }, { a: 'undo' }, { a: 'redo' }, { a: 'redo' }, A(0, 'two'), A(0, 'two'),
]);
await run('coalesce', text, [
  M('a', { coalesce: ck('k'), now: 1000 }), M('b', { coalesce: ck('k'), now: 2000 }), M('c', { coalesce: ck('k'), now: 4400 }),
  M('d', { coalesce: ck('k'), now: 6900 }), M('e', { coalesce: ck('k'), now: 7000 }), M('', { coalesce: ck('k'), now: 7100 }),
  M('other', { coalesce: ck('j'), now: 7200 }), M('plain', { now: 7300 }), M('p2', { coalesce: ck('j', 100), now: 7350 }), M('p3', { coalesce: ck('j', 100), now: 7400 }), M('p4', { coalesce: ck('j', 100), now: 7449 }),
  { a: 'undo' }, M('after-undo', { coalesce: ck('j'), now: 7500 }), { a: 'redo' }, { a: 'undo' }, { a: 'undo' }, { a: 'redo' },
  M('x', { coalesce: ck('s'), now: 9000 }), { a: 'saved' }, M('y', { coalesce: ck('s'), now: 9100 }), M('z', { coalesce: ck('s'), now: 9200 }),
  M('by1', { coalesce: ck('b'), by: { kind: 'addon', id: 'ad1', name: 'A' }, now: 10000 }), M('by1b', { coalesce: ck('b'), by: { kind: 'addon', id: 'ad1', name: 'Other name' }, now: 10100 }),
  M('by2', { coalesce: ck('b'), by: { kind: 'addon', name: 'ad1' }, now: 10200 }), M('by3', { coalesce: ck('b'), by: { kind: 'addon', name: 'ad1' }, now: 10300 }),
  M('by4', { coalesce: ck('b'), by: { kind: 'assistant', name: 'ad1' }, now: 10400 }), M('by5', { coalesce: ck('b'), now: 10500 }), M('by6', { coalesce: ck('b'), now: 10600 }),
  M('empty-key', { coalesce: { key: '' }, now: 11000 }), M('empty-key2', { coalesce: { key: '' }, now: 11001 }),
]);
await run('group-and-fold', text, [
  A(0, 'g0'), { a: 'group', mark: 0, label: 'solo' }, A(0, 'g1'), A(0, 'g2'), A(0, 'g3'), { a: 'group', mark: 1, label: 'script' }, { a: 'group', mark: 9, label: 'none' },
  { a: 'undo' }, { a: 'redo' }, { a: 'undo' }, { a: 'undo' }, { a: 'redo' }, { a: 'redo' }, { a: 'redo' }, { a: 'saved' },
  A(0, 'h1'), A(0, 'h2'), { a: 'group', mark: 2, label: 'second' }, { a: 'undo' }, { a: 'undo' }, { a: 'redo' }, A(0, 'h3'), { a: 'redo' },
  M('m1'), M('m2'), { a: 'fold' }, { a: 'undo' }, { a: 'redo' }, A(0, 'n'), M('m3'), { a: 'fold' }, { a: 'group', mark: 0, label: 'all' }, { a: 'undo' }, { a: 'redo' }, { a: 'fold' },
  { a: 'group', mark: 0, label: 'nothing at zero' },
]);
await run('lock', text, [
  M('free'), { a: 'lock', text: 'Exploded view is on' }, M('locked'), M('keep', { keepLock: true }), { a: 'remove', ids: [wa] }, { a: 'lock', text: null }, M('open-again'),
]);
await run('pinned-remove', pinned, [{ a: 'remove', ids: [wa] }, M('after')]);
fs.writeFileSync(path.join(out, 'ifc_edit_oracle.json'), JSON.stringify({ wall: wa, scenarios }));
console.log('ok', scenarios.map((s) => s.name + ':' + s.steps.length).join(' '));

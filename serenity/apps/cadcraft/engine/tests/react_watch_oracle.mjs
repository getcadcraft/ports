// Oracle for lisp/react_watch.rs (lisp/react-watch.js: set, begin, nested, after, outside; CadCraft 0.17.0):
//   node tests/react_watch_oracle.mjs <0.17.0 app dir> > tests/data/react_watch_oracle.json
// Each scenario is a list of steps on a drawing of three lines, with a mock session that records the events the callbacks are told.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2] || '../../apps-src/cadcraft-0.17.0/app';
const imp = (f) => import(pathToFileURL(path.resolve(APP, f)).href);
const { Doc } = await imp('doc.js');
const { ReactorWatch } = await imp('lisp/react-watch.js');
const line = (y) => ({ type: 'line', layer: '0', x1: 0, y1: y, x2: 5, y2: y });
const scenarios = {
  command_and_objects: [['set', [1, 1, 0], false], ['begin'], ['change', [['add', 1], ['update', 1], ['remove', 2]]], ['after', 'LINE', false, 'ended']],
  only_cmd: [['set', [1, 0, 0], false], ['begin'], ['change', [['add', 1]]], ['after', 'LINE', false, 'ended']],
  only_db: [['set', [0, 1, 0], false], ['begin'], ['change', [['add', 1]]], ['after', 'LINE', false, 'ended']],
  only_obj: [['set', [0, 0, 1], false], ['begin'], ['change', [['update', 1]]], ['after', 'MOVE', false, 'cancelled']],
  nothing_added: [['set', [0, 0, 0], false], ['begin'], ['change', [['add', 1]]], ['after', 'LINE', false, 'ended']],
  nested_between: [['set', [1, 1, 0], false], ['begin'], ['nested', 'MOVE', 'ended'], ['change', [['update', 1]]], ['nested', 'ERASE', 'failed'], ['nested', 'COPY', 'cancelled'], ['after', 'LINE', false, 'failed']],
  nested_history_ignored: [['set', [1, 1, 0], false], ['begin'], ['nested', 'UNDO', 'ended'], ['nested', 'REDO', 'ended'], ['nested', 'MREDO', 'ended'], ['after', 'LINE', false, 'ended']],
  nested_without_cmd_reactor: [['set', [0, 1, 0], false], ['begin'], ['nested', 'MOVE', 'ended'], ['change', [['update', 1]]], ['after', 'LINE', false, 'ended']],
  nested_while_delivering: [['set', [1, 1, 0], false], ['begin'], ['delivering', true], ['nested', 'MOVE', 'ended'], ['delivering', false], ['after', 'LINE', false, 'ended']],
  history_command: [['set', [1, 1, 1], false], ['begin'], ['change', [['add', 1]]], ['after', 'UNDO', false, 'ended']],
  lisp_command: [['set', [1, 1, 0], false], ['begin'], ['change', [['add', 1]]], ['after', 'C:FOO', true, 'ended']],
  hidden_command: [['set', [1, 1, 0], false], ['begin'], ['change', [['add', 1]]], ['after', '_HIDDEN', false, 'ended']],
  fresh_first_command: [['set', [1, 1, 0], true], ['change', [['add', 1]]], ['after', 'REACTOR-ADD', false, 'ended'], ['begin'], ['change', [['update', 0]]], ['after', 'LINE', false, 'ended']],
  fresh_then_delivering: [['set', [1, 1, 0], true, true], ['change', [['add', 1]]], ['after', 'LINE', false, 'ended']],
  steps_before_begin_not_reported: [['set', [1, 1, 0], false], ['change', [['add', 1]]], ['begin'], ['change', [['update', 0]]], ['after', 'LINE', false, 'ended']],
  appended_then_erased: [['set', [1, 1, 0], false], ['begin'], ['change', [['add', 1], ['remove', 'last']]], ['after', 'LINE', false, 'ended']],
  two_steps_one_command: [['set', [1, 1, 0], false], ['begin'], ['change', [['add', 1]]], ['change', [['update', 0], ['update', 0]]], ['after', 'LINE', false, 'ended']],
  outside_change: [['set', [0, 1, 0], false], ['change', [['update', 1], ['add', 1]]], ['outside', false, false]],
  outside_busy: [['set', [0, 1, 0], false], ['change', [['update', 1]]], ['outside', true, false], ['outside', false, false]],
  outside_pending: [['set', [0, 1, 0], false], ['change', [['update', 1]]], ['outside', false, true], ['outside', false, false]],
  outside_no_object_reactor: [['set', [1, 0, 0], false], ['change', [['update', 1]]], ['outside', false, false]],
  outside_inactive: [['change', [['update', 1]]], ['outside', false, false]],
  outside_twice: [['set', [0, 1, 0], false], ['change', [['update', 1]]], ['outside', false, false], ['outside', false, false]],
  load_marks_seen: [['set', [1, 1, 0], false], ['change', [['add', 1]]], ['load'], ['outside', false, false]],
  turned_off_then_on: [['set', [1, 1, 0], false], ['begin'], ['set', [0, 0, 0], false], ['change', [['add', 1]]], ['set', [0, 1, 0], false], ['change', [['update', 0]]], ['outside', false, false]],
};
const out = {};
for (const [name, steps] of Object.entries(scenarios)) {
  const doc = new Doc();
  doc.load({ layers: [{ name: '0', color: 7 }], entities: [line(0), line(1), line(2)] });
  const delivered = [];
  const E = { doc, busy: false, reactHook: null, running: null, done: null, waiting: null, base: null, previewFn: null, host: { preview() {}, prompt() {}, print() {} } };
  const session = { engine: E, cad: { drawingKey: () => 7 }, react: async (events) => { delivered.push(JSON.parse(JSON.stringify(events))); } };
  const w = new ReactorWatch(session);
  const ids = () => [...doc.model.keys()];
  const rec = [];
  for (const [op, ...a] of steps) {
    let r = null;
    if (op === 'set') { E.busy = a[0] === undefined ? false : a[1]; w.delivering = !!a[2]; w.set({ cmd: a[0][0], db: a[0][1], obj: a[0][2] }); w.delivering = false; }
    else if (op === 'begin') { if (E.reactHook) w.begin(); }
    else if (op === 'change') {
      doc.change('X', () => {
        for (const [k, v] of a[0]) {
          const all = ids();
          if (k === 'add') doc.add(line(10 + all.length));
          else if (k === 'update') { const id = all[v] ?? all[0]; doc.update(id, { ...doc.get(id), y2: Math.random() * 0 + 9 + all.length }); }
          else if (k === 'remove') { const id = v === 'last' ? all[all.length - 1] : all[v]; doc.remove(id); }
        }
      });
    } else if (op === 'nested') { E.reactHook?.nested(a[0], a[1]); }
    else if (op === 'delivering') { w.delivering = a[0]; }
    else if (op === 'after') { if (E.reactHook) await w.after({ name: a[0], lisp: a[1], hidden: a[0].startsWith('_') }, a[2], 0); }
    else if (op === 'outside') { E.busy = a[0]; if (a[1]) doc.pending = {}; await w.outside(); doc.pending = null; E.busy = false; }
    else if (op === 'load') { w.markAll(); }
    rec.push({ op, delivered: delivered.splice(0), active: w.active });
  }
  out[name] = { steps, rec };
}
console.log(JSON.stringify(out));

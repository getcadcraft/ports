// node o_trace_build.mjs <out.json>   (MC_APP = the ModelCraft 0.17.0 app folder; default ./app)
// trace-frames.js buildTracing of 0.17.0 on a real Model: a camera board of three frames, a ground board of two, an upright board in a plane with 12 frames (two digits),
// 100 frames (three digits), the default words, the Outliner folders (Model.addFolder, setFolder, moveFolder, deleteFolder, renameFolder) and the file text.
import fs from 'node:fs';
import path from 'node:path';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const { Model } = await import(path.resolve(A + 'model.js'));
const T = await import(path.resolve(A + 'trace-frames.js'));
const fix = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v, (k, x) => (typeof x === 'number' && !isFinite(x) ? (isNaN(x) ? '@nan' : x > 0 ? '@inf' : '@-inf') : x)));
const png = 'iVBORw0KGgo';
const words = (k, v) => ({ folder: 'Trace ' + v.name, frame: 'f' + v.n, picture: 'Pic ' + v.name })[k];
const sum = (m) => [...m.defs.values()].map((d) => ({
  id: d.id, name: d.name, kind: d.kind,
  verts: [...d.verts].map(([id, p]) => [id, ...p]), faces: [...d.faces].map(([id, f]) => [id, f.loops, f.color ?? null, !!f.hidden]),
  insts: [...d.insts].map(([id, i]) => [id, i.def, i.m, !!i.hidden, i.tag ?? null, i.folder ?? null]),
}));
const cases = [];
const run = (label, make) => {
  const m = new Model();
  const c = { label };
  try {
    m.change('trace', () => { c.rec = fix(make(m)); });
  } catch (e) { c.err = String(e.message); }
  c.defs = fix(sum(m));
  c.folders = fix(m.folders);
  c.tags = fix(m.tags);
  c.text = JSON.stringify(m.toJSON());
  c.images = m.imagesJSON();
  cases.push(c);
  return m;
};
const imgs = (m, n, avg = '#808080') => Array.from({ length: n }, (_, i) => ({ image: m.addImage({ name: 'f' + i, mime: 'image/png', data: png + 'AAAA'.repeat(i + 1) }), avg: i % 2 ? avg : null, delayMs: 100 + i }));
run('camera', (m) => T.buildTracing(m, { name: 'Run', frames: imgs(m, 3), w: 64, h: 32, width: 0.64, axes: T.boardAxes('camera', { eye: [0, -3, 1], target: [0, 0, 0] }), words }));
run('ground', (m) => T.buildTracing(m, { name: 'Walk', frames: imgs(m, 2), w: 10, h: 10, width: 0.1, axes: T.boardAxes('ground'), loop: 3, words }));
run('plane', (m) => T.buildTracing(m, { name: 'Wall', frames: imgs(m, 12), w: 30, h: 90, width: 2, axes: T.boardAxes('plane', { normal: [0, 1, 0] }), words }));
run('tilted', (m) => T.buildTracing(m, { name: 'Tilt', frames: imgs(m, 2), w: 40, h: 40, width: 1, axes: T.boardAxes('plane', { normal: [1, 1, 1], eye: [5, 5, 5] }), loop: null, words }));
run('hundred', (m) => T.buildTracing(m, { name: 'Many', frames: imgs(m, 100).map((f) => ({ ...f, avg: '#102030' })), w: 8, h: 8, width: 0.08, axes: T.boardAxes('ground'), words }));
run('default words', (m) => T.buildTracing(m, { name: 'Dflt', frames: imgs(m, 2), w: 16, h: 9, width: 1.6, axes: T.boardAxes('camera', { eye: [4, 0, 2], target: [0, 0, 0] }) }));
run('two boards', (m) => {
  const a = T.buildTracing(m, { name: 'A', frames: imgs(m, 2), w: 4, h: 4, width: 1, axes: T.boardAxes('ground'), words });
  const b = T.buildTracing(m, { name: 'a', frames: imgs(m, 2), w: 4, h: 4, width: 1, axes: T.boardAxes('ground'), words });
  return [a, b];
});
// the folders
const f = new Model();
const log = [];
const tryit = (what, fn) => { try { log.push({ what, r: fix(fn()) }); } catch (e) { log.push({ what, err: String(e.message) }); } };
f.change('folders', () => {
  tryit('add', () => f.addFolder('Kitchen'));
  tryit('add again', () => f.addFolder('kitchen'));
  tryit('add under', () => f.addFolder('Sinks', 'F1'));
  tryit('add under gone', () => f.addFolder('X', 'F99'));
  tryit('add empty', () => f.addFolder('   '));
  tryit('add long', () => f.addFolder('y'.repeat(200), 'F3'));
  tryit('rename', () => f.renameFolder('F2', 'Pantry'));
  tryit('rename empty', () => f.renameFolder('F2', ' '));
  tryit('rename gone', () => f.renameFolder('F42', 'Z'));
  tryit('rename taken', () => f.renameFolder('F2', 'kitchen'));
  tryit('tree', () => [...f.folderTree('F1')].sort());
  tryit('tree gone', () => [...f.folderTree('F77')]);
  tryit('move into itself', () => f.moveFolder('F1', 'F3'));
  tryit('move to top', () => f.moveFolder('F3', null));
  tryit('move gone', () => f.moveFolder('F3', 'F55'));
  tryit('move under', () => f.moveFolder('F3', 'F1'));
});
const a = T.buildTracing; void a;
let defId;
f.change('place', () => {
  const d = f.newDef('group', 'G'); defId = d.id;
  const ids = [f.place(f.root, d.id, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]), f.place(f.root, d.id, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 1, 0, 0, 1])];
  tryit('setFolder', () => f.setFolder(f.root, ids, 'F3'));
  tryit('setFolder gone', () => f.setFolder(f.root, ids, 'F99'));
  tryit('setFolder out', () => f.setFolder(f.root, [ids[1]], null));
  tryit('lockedFolder none', () => f.lockedFolder('F3'));
  f.folder('F1').locked = true;
  tryit('lockedFolder', () => f.lockedFolder('F3')?.id ?? null);
  tryit('lockOf', () => f.lockOf(f.root, ids[0])?.id ?? null);
  tryit('lockOf free', () => f.lockOf(f.root, ids[1])?.id ?? null);
  tryit('delete', () => f.deleteFolder('F1'));
  tryit('delete gone', () => f.deleteFolder('F1'));
});
const fdefs = fix(sum(f)), ftext = JSON.stringify(f.toJSON());
// a file with bad folders: duplicate ids, a loop, a parent that is not there, an id with a bad letter, an open/locked flag, a placement in a missing folder
const g = new Model();
const base = JSON.parse(ftext);
const bad = { ...base, folders: [
  { id: 'A', name: 'a', parent: 'B' }, { id: 'B', name: 'b', parent: 'A', open: false }, { id: 'C', name: 'c', parent: 'ZZ', locked: true }, { id: 'A', name: 'dup' },
  { id: 'bad id', name: 'x' }, { id: 'D', name: '  ' }, { id: 'E', name: 'e', parent: 'E' }, { id: 'F', name: 'f', parent: 'C', open: true, locked: false }, 7, null, { id: 'G', name: 'g', parent: 5 } ] };
for (const d of bad.defs) for (const [i, ins] of (d.insts || []).entries()) ins.folder = ['A', 'F', 'nope', 'bad id'][i % 4];
g.load(bad);
const read = { folders: fix(g.folders), defs: fix(sum(g)), text: JSON.stringify(g.toJSON()), input: bad };
fs.writeFileSync(process.argv[2], JSON.stringify({ cases, log, folders: { defs: fdefs, text: ftext, defId }, read }));

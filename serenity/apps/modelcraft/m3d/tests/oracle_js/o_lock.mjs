// MC_APP=<modelcraft-0.17.0>/app node o_lock.mjs <out.json>   (writes data/lock_017_oracle.json)
// model.js (0.17.0): lockOf, lockState, lockBroken and what Model.change does with them. Folders A (locked) > B, C (free); placements p1 (in B, so locked through A),
// p2 (in A), p3 (in C), p4 (no folder) of the root; lockOf of each, of a missing placement and of a missing definition; lockState with and without a locked folder;
// lockBroken after a placement moved, was removed, was taken out of its folder or was left alone; change() refusing an edit that moves a locked placement
// (the placements are as they were after) and letting one on a free placement through.
import fs from 'node:fs';
import path from 'node:path';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const { Model } = await import(path.resolve(A + 'model.js'));
const fix = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const I = (x = 0) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, 0, 0, 1];
const m = new Model();
const out = {};
let ids;
m.change('setup', () => {
  const a = m.addFolder('A'), b = m.addFolder('B', a), c = m.addFolder('C');
  const g = m.newDef('group', 'G'), r = m.root;
  const p = [0, 1, 2, 3].map((k) => m.place(r, g.id, I(k)));
  m.setFolder(r, [p[0]], b); m.setFolder(r, [p[1]], a); m.setFolder(r, [p[2]], c);
  ids = { a, b, c, g: g.id, root: r.id, p };
});
out.ids = ids;
const R = () => m.root;   // change() puts the model back from a copy when it refuses an edit: the root is read again each time
const name = (f) => (f ? f.name : null);
out.stateFree = fix(m.lockState());
m.folders.find((f) => f.id === ids.a).locked = true;
out.lockOf = [...ids.p, 999].map((iid) => name(m.lockOf(R(), iid)));
out.lockOf.push(name(m.lockOf(undefined, ids.p[0])));
const st = m.lockState();
out.state = [...st].map(([k, v]) => [k, v]);
out.broken0 = m.lockBroken(st);
const probe = (what, edit, undo) => { edit(); out[what] = m.lockBroken(st); undo(); };
probe('movedP1', () => { R().insts.get(ids.p[0]).m = I(9); }, () => { R().insts.get(ids.p[0]).m = I(0); });
probe('movedP3', () => { R().insts.get(ids.p[2]).m = I(9); }, () => { R().insts.get(ids.p[2]).m = I(2); });
const saved = R().insts.get(ids.p[1]);
probe('removedP2', () => { R().insts.delete(ids.p[1]); }, () => { R().insts.set(ids.p[1], saved); });
probe('outOfFolderP1', () => { delete R().insts.get(ids.p[0]).folder; }, () => { R().insts.get(ids.p[0]).folder = ids.b; });
probe('otherFolderP2', () => { R().insts.get(ids.p[1]).folder = ids.c; }, () => { R().insts.get(ids.p[1]).folder = ids.a; });
probe('redefP2', () => { R().insts.get(ids.p[1]).def = 'zz'; }, () => { R().insts.get(ids.p[1]).def = ids.g; });
out.broken1 = m.lockBroken(st);
// change()
const run = (label, f) => { const c = { label }; try { c.r = fix(m.change(label, f)); } catch (e) { c.err = e.message; c.locked = !!e.locked; } return c; };
out.changes = [
  run('move locked', () => { R().insts.get(ids.p[0]).m = I(7); }),
  run('remove locked', () => { R().insts.delete(ids.p[1]); }),
  run('free ones', () => { R().insts.get(ids.p[2]).m = I(7); R().insts.get(ids.p[3]).m = I(8); return 'ok'; }),
  run('unlock and move', () => { m.folders.find((f) => f.id === ids.a).locked = false; R().insts.get(ids.p[0]).m = I(6); return 'ok'; }),
  run('lock then move', () => { m.folders.find((f) => f.id === ids.a).locked = true; return 'ok'; }),
  run('move after lock', () => { R().insts.get(ids.p[0]).m = I(5); }),
];
out.final = fix([...R().insts].map(([id, i]) => [id, i.def, i.m, i.folder ?? null]));
fs.writeFileSync(process.argv[2], JSON.stringify(out));

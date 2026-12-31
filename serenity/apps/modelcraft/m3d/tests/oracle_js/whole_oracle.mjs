// node whole_oracle.mjs <app-folder> <part> > ../data/whole_<part>_oracle.json   (part: scale, type, group or fit; the app folder is the
// argument or env JSAPP, default ./app). Four files keep each JSON under 500 KB.
// shapes-shelf-resize.js 0.17.0, the functions that stand on the model: wholeShape, remake, wholeScale, wholeType, groupScale,
// groupScope, holders, bricksUnder, studBricks, asMade, fitAll. A copy of the module with one added export line is run (the other
// entries of the app folder are symlinked), on models built here, written to JSON, loaded again and then operated on.
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { pathToFileURL } from 'node:url';
const app = path.resolve(process.argv[2] || process.env.JSAPP || './app'), part = process.argv[3] || 'scale';
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'whole-'));
for (const e of fs.readdirSync(app)) if (e !== 'shapes-shelf-resize.js') fs.symlinkSync(path.join(app, e), path.join(tmp, e));
fs.writeFileSync(path.join(tmp, 'shapes-shelf-resize.js'), fs.readFileSync(path.join(app, 'shapes-shelf-resize.js'), 'utf8') + '\nexport { holders, bricksUnder, asMade };\n');
const imp = (f) => import(pathToFileURL(path.join(tmp, f)).href);
const R0 = await imp('shapes-shelf-resize.js'), M = await imp('model.js'), S = await imp('shapes-shelf.js'), P = await imp('shapes-shelf-place.js');
let calls = [];   // what each scenario called, so that the Rust test makes the same calls: [{fn, args}] (a definition is its id)
const arg = (x) => (x && x.insts && x.id ? x.id : x);
const R = Object.fromEntries(['wholeScale', 'wholeType', 'groupScale', 'groupScope', 'holders', 'bricksUnder', 'studBricks', 'asMade', 'fitAll'].map((k) => [k, (...a) => { calls.push({ fn: k, args: a.filter((x) => !(x instanceof M.Model)).map(arg) }); return R0[k](...a); }]));
const num = (x) => (Number.isFinite(x) ? x : String(x));
const deep = (v) => (typeof v === 'number' ? num(v) : Array.isArray(v) ? v.map(deep) : v instanceof Set ? [...v].map(deep) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, deep(x)])) : v);

const I = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
const tr = (x, y, z) => I.map((v, i) => (i === 12 ? x : i === 13 ? y : i === 14 ? z : v));
const diag = (a, b, c, t = [0, 0, 0]) => [a, 0, 0, 0, 0, b, 0, 0, 0, 0, c, 0, t[0], t[1], t[2], 1];
const rotz = (a, t = [0, 0, 0]) => [Math.cos(a), Math.sin(a), 0, 0, -Math.sin(a), Math.cos(a), 0, 0, 0, 0, 1, 0, t[0], t[1], t[2], 1];

const fresh = () => new M.Model();
const brick = (model, parent, id, sizes, m, name = 'Brick') => {
  const s = S.clampSizes(id, sizes), md = model.newMeshDef(P.shapeMesh(S.makeShape(id, s)), name);
  md.shape = P.recipeOf(id, s, md.mesh);
  return { md, iid: model.place(parent, md.id, m) };
};
const group = (model, parent, name, m) => { const g = model.newDef('group', name); return { g, iid: model.place(parent, g.id, m) }; };
const comp = (model, parent, name, m) => { const g = model.newDef('component', name); return { g, iid: model.place(parent, g.id, m) }; };

const summary = (model) => deep([...model.defs.values()].map((d) => {
  const mesh = d.mesh;
  let possum = 0;
  if (mesh) for (let v = 0; v < mesh.nv; v++) if (!mesh.vertDead(v)) { const p = mesh.pos(v); possum += p[0] + 2 * p[1] + 3 * p[2]; }
  const b = mesh && mesh.bounds();
  return {
    id: d.id, name: d.name, kind: d.mesh ? 'mesh' : d.kind, shape: d.shape || null, starter: d.starter || null,
    mesh: mesh ? { vc: mesh.vertexCount, fc: mesh.faceCount, min: b ? b.min : null, max: b ? b.max : null, possum, paints: mesh.paints.slice() } : null,
    verts: mesh ? 0 : d.verts.size, insts: [...d.insts].map(([id, i]) => [id, i.def, i.m.slice()]),
  };
}));

const out = { scenarios: [] };
// scenario: build(model) → ctx; op(model, ctx) → result (plain data)
function run(name, build, op) {
  const m0 = fresh(), ctx = build(m0);
  const input = JSON.parse(JSON.stringify(m0.toJSON()));
  const model = fresh(); model.load(JSON.parse(JSON.stringify(input)));
  calls = [];
  let result; try { result = deep(op(model, ctx)); } catch (e) { result = { threw: String(e.message || e) }; }
  out.scenarios.push({ name, ctx: deep(ctx), calls: deep(calls), input, result, after: summary(model) });
}
const small = { nx: 2, ny: 2, plates: 2 };
const root = (model) => model.root;

// ---- wholeScale ----
const one = (m = tr(1, 2, 0), sizes = small, id = 'studBrick') => (model) => { const b = brick(model, model.root, id, sizes, m); return { iid: b.iid, d: b.md.id }; };
run('scale_x2', one(), (model, c) => R.wholeScale(model, root(model), c.iid, diag(2, 1, 1)));
run('scale_xyz', one(), (model, c) => R.wholeScale(model, root(model), c.iid, diag(1.5, 2.5, 0.7, [3, -1, 2])));
run('scale_z3', one(tr(0, 0, 0), { nx: 1, ny: 3, plates: 1, kind: 0 }), (model, c) => R.wholeScale(model, root(model), c.iid, diag(1, 1, 3)));
run('scale_about_point', one(tr(2, 2, 0)), (model, c) => R.wholeScale(model, root(model), c.iid, diag(2, 2, 2, [-2, -2, 0])));
run('scale_ingroup', one(tr(2, 2, 0)), (model, c) => R.wholeScale(model, root(model), c.iid, diag(2, 3, 2, [-2, -2, 0]), { inGroup: true }));
run('scale_ingroup_fixed', one(tr(1, 1, 0)), (model, c) => R.wholeScale(model, root(model), c.iid, diag(0.5, 2, 3, [1, 0, 0]), { inGroup: true }));
run('scale_placement_scaled', one(diag(2, 1, 1, [1, 0, 0])), (model, c) => R.wholeScale(model, root(model), c.iid, diag(1.5, 1, 1)));
run('scale_round_kind', one(tr(0, 0, 0), { kind: 4 }), (model, c) => R.wholeScale(model, root(model), c.iid, diag(3, 3, 3)));
run('scale_plate_kind', one(tr(0, 0, 0), { kind: 1, nx: 2, ny: 3 }), (model, c) => R.wholeScale(model, root(model), c.iid, diag(2, 1, 4)));
run('scale_pieces_holes', one(tr(0, 0, 0), { nx: 2, ny: 3 }, 'studHoles'), (model, c) => R.wholeScale(model, root(model), c.iid, diag(2, 2, 1)));
run('scale_pieces_under', one(tr(0, 0, 0), { nx: 2, ny: 2 }, 'studUnder'), (model, c) => R.wholeScale(model, root(model), c.iid, diag(2, 1, 1)));
run('scale_pieces_only', one(tr(0, 0, 0), { nx: 2, ny: 2 }, 'studsOnly'), (model, c) => R.wholeScale(model, root(model), c.iid, diag(1, 3, 1)));
run('scale_plain_shear', one(rotz(Math.PI / 4)), (model, c) => R.wholeScale(model, root(model), c.iid, diag(2, 1, 1)));
run('scale_plain_rotate', one(), (model, c) => R.wholeScale(model, root(model), c.iid, rotz(0.3)));
run('scale_plain_negative', one(), (model, c) => R.wholeScale(model, root(model), c.iid, diag(-1, 1, 1)));
run('scale_plain_zero', one(), (model, c) => R.wholeScale(model, root(model), c.iid, diag(0, 1, 1)));
run('scale_nan', one(), (model, c) => R.wholeScale(model, root(model), c.iid, diag(NaN, 1, 1)));
run('scale_rot90_axes', one(rotz(Math.PI / 2, [1, 0, 0])), (model, c) => R.wholeScale(model, root(model), c.iid, diag(2, 1, 1)));
run('scale_shared_made', (model) => { const b = brick(model, model.root, 'studBrick', small, tr(0, 0, 0)); const j = model.place(model.root, b.md.id, tr(5, 0, 0)); return { iid: b.iid, other: j, d: b.md.id }; }, (model, c) => R.wholeScale(model, root(model), c.iid, diag(2, 1, 1)));
run('scale_shared_plain', (model) => { const b = brick(model, model.root, 'studBrick', small, tr(0, 0, 0)); const j = model.place(model.root, b.md.id, tr(5, 0, 0)); return { iid: b.iid, other: j, d: b.md.id }; }, (model, c) => R.wholeScale(model, root(model), c.iid, rotz(0.5)));
run('scale_starter_kept', (model) => { const b = brick(model, model.root, 'studHoles', { nx: 2, ny: 2 }, tr(0, 0, 0)); b.md.starter = 'cutter'; return { iid: b.iid }; }, (model, c) => R.wholeScale(model, root(model), c.iid, diag(2, 1, 1)));
run('scale_painted', (model) => { const b = brick(model, model.root, 'studBrick', small, tr(0, 0, 0)); const me = b.md.mesh, pi = me.paintIndex('#ff0000'); for (let f = 0; f < me.nf; f++) { const n = [0, 0, 0]; me.faceNormalRaw(f, n); if (n[2] > 0.9) me.setFaceMat(f, pi); } return { iid: b.iid }; }, (model, c) => R.wholeScale(model, root(model), c.iid, diag(2, 2, 1)));
run('scale_not_a_shape', (model) => { const b = brick(model, model.root, 'studBrick', small, tr(0, 0, 0)); delete b.md.shape; return { iid: b.iid }; }, (model, c) => R.wholeScale(model, root(model), c.iid, diag(2, 1, 1)));
run('scale_edited_mesh', (model) => { const b = brick(model, model.root, 'studBrick', small, tr(0, 0, 0)); const p = b.md.mesh.pos(0); b.md.mesh.setPos(0, p[0] + 0.001, p[1], p[2]); return { iid: b.iid }; }, (model, c) => R.wholeScale(model, root(model), c.iid, diag(2, 1, 1)));
run('scale_missing_inst', one(), (model) => R.wholeScale(model, root(model), 999, diag(2, 1, 1)));

// ---- wholeType ----
for (const [axis, size] of [[0, 0.05], [1, 0.03], [2, 0.02], [0, 0.0001], [1, 1], [2, 0.0171], [0, NaN]]) run(`type_${axis}_${size}`, one(tr(1, 1, 0.5), { nx: 2, ny: 4, plates: 3 }), (model, c) => R.wholeType(model, root(model), c.iid, axis, size));
run('type_plate_z', one(tr(0, 0, 0), { kind: 1 }), (model, c) => R.wholeType(model, root(model), c.iid, 2, 0.02));
run('type_round_x', one(tr(0, 0, 0), { kind: 4 }), (model, c) => R.wholeType(model, root(model), c.iid, 0, 0.05));
run('type_holes_z', one(tr(0, 0, 0), { nx: 2, ny: 2 }, 'studHoles'), (model, c) => R.wholeType(model, root(model), c.iid, 2, 0.02));
run('type_holes_y', one(tr(0, 0, 0), { nx: 2, ny: 2 }, 'studHoles'), (model, c) => R.wholeType(model, root(model), c.iid, 1, 0.04));
run('type_scaled_placement', one(diag(2, 2, 2, [1, 1, 1])), (model, c) => R.wholeType(model, root(model), c.iid, 0, 0.05));
run('type_bscale2', one(tr(0, 0, 0), { nx: 1, ny: 2, plates: 1, bscale: 1 }), (model, c) => R.wholeType(model, root(model), c.iid, 0, 0.05));
run('type_axis3', one(), (model, c) => R.wholeType(model, root(model), c.iid, 3, 0.05));
run('type_not_shape', (model) => { const b = brick(model, model.root, 'studBrick', small, I); delete b.md.shape; return { iid: b.iid }; }, (model, c) => R.wholeType(model, root(model), c.iid, 0, 0.05));

// ---- groups ----
const groupWorld = (model) => {
  const A = group(model, model.root, 'GroupA', tr(0, 0, 0));
  const b1 = brick(model, A.g, 'studBrick', small, tr(0, 0, 0)), b2 = brick(model, A.g, 'studBrick', { nx: 1, ny: 3, plates: 1 }, tr(0.05, 0.02, 0));
  const C = comp(model, A.g, 'Comp', tr(0, 0.1, 0));
  const b3 = brick(model, C.g, 'studHoles', { nx: 2, ny: 2 }, tr(0, 0, 0));
  const plain = model.newDef('group', 'NoBricks'); model.place(plain, model.newDef('group', 'Leaf').id, I);
  const P2 = model.place(model.root, plain.id, tr(3, 3, 0));
  return { A: A.iid, b1: b1.iid, b2: b2.iid, C: C.iid, Cdef: C.g.id, Adef: A.g.id, plain: P2 };
};
run('group_scale_basic', groupWorld, (model, c) => { const r = R.groupScale(model, root(model), [c.A], diag(2, 2, 2, [1, 0, 0])); return { done: r.done, bricks: r.bricks }; });
run('group_scale_nonuniform', groupWorld, (model, c) => { const r = R.groupScale(model, root(model), [c.A, c.plain], diag(1.5, 3, 2)); return { done: r.done, bricks: r.bricks }; });
run('group_scale_none', groupWorld, (model, c) => { const r = R.groupScale(model, root(model), [c.plain], diag(2, 2, 2)); return { done: r.done, bricks: r.bricks }; });
run('group_scope', groupWorld, (model, c) => R.groupScope(model, root(model), [c.A, c.plain]));
run('holders', groupWorld, (model, c) => { const h = R.holders(model, root(model), [c.A, c.plain]); return { tops: h.tops.map((q) => ({ iid: q.iid, d: q.d.id })), nodes: [...h.nodes.keys()] }; });
run('bricks_under', groupWorld, (model, c) => [...model.defs.values()].filter((d) => !d.mesh).map((d) => [d.id, R.bricksUnder(model, d)]));
run('group_scale_rotated_group', (model) => { const w = groupWorld(model); model.root.insts.get(w.A).m = rotz(0.4, [1, 1, 0]); return w; }, (model, c) => { const r = R.groupScale(model, root(model), [c.A], diag(2, 2, 2)); return { done: r.done, bricks: r.bricks }; });
// two copies of one component: both scaled alike → made; one scaled → copies left
const copyWorld = (model) => {
  const C = model.newDef('component', 'Shared');
  const b = brick(model, C, 'studBrick', small, tr(0, 0, 0));
  const i1 = model.place(model.root, C.id, tr(0, 0, 0)), i2 = model.place(model.root, C.id, tr(4, 0, 0));
  return { i1, i2, Cdef: C.id };
};
run('copies_both', copyWorld, (model, c) => { const r = R.groupScale(model, root(model), [c.i1, c.i2], diag(2, 2, 2)); return { done: r.done, bricks: r.bricks }; });
run('copies_one', copyWorld, (model, c) => { const r = R.groupScale(model, root(model), [c.i1], diag(2, 2, 2)); return { done: r.done, bricks: r.bricks }; });
run('copies_worked', (model) => { const w = copyWorld(model); model.defs.get(w.Cdef).dyn = { src: w.Cdef, size: [1, 1, 1] }; return w; }, (model, c) => { const r = R.groupScale(model, root(model), [c.i1, c.i2], diag(2, 2, 2)); return { done: r.done, bricks: r.bricks }; });
run('group_zone', (model) => { const w = groupWorld(model); model.root.insts.get(w.plain).zone = true; return w; }, (model, c) => { const r = R.groupScale(model, root(model), [c.A], diag(2, 2, 2)); return { done: r.done, bricks: r.bricks }; });
run('group_zone_inside', (model) => { const w = groupWorld(model); model.defs.get(w.Adef).insts.get(w.b1).zone = true; return w; }, (model, c) => { const r = R.groupScale(model, root(model), [c.A], diag(2, 2, 2)); return { done: r.done, bricks: r.bricks }; });
run('group_edited_brick', (model) => { const w = groupWorld(model); const d = model.defs.get(model.defs.get(w.Adef).insts.get(w.b1).def); const p = d.mesh.pos(1); d.mesh.setPos(1, p[0] + 0.002, p[1], p[2]); return w; }, (model, c) => { const r = R.groupScale(model, root(model), [c.A], diag(2, 2, 2)); return { done: r.done, bricks: r.bricks }; });
run('group_shared_brick_def', (model) => { const A = group(model, model.root, 'A', I); const b = brick(model, A.g, 'studBrick', small, tr(0, 0, 0)); model.place(A.g, b.md.id, tr(0.1, 0, 0)); return { A: A.iid }; }, (model, c) => { const r = R.groupScale(model, root(model), [c.A], diag(2, 1, 1)); return { done: r.done, bricks: r.bricks }; });
run('group_nested', (model) => { const A = group(model, model.root, 'A', I), B = group(model, A.g, 'B', tr(0.1, 0, 0)), C = group(model, B.g, 'C', tr(0, 0.1, 0)); brick(model, C.g, 'studBrick', small, tr(0, 0, 0)); brick(model, B.g, 'studBrick', { nx: 1, ny: 1, plates: 1 }, tr(0.2, 0, 0)); return { A: A.iid }; }, (model, c) => { const r = R.groupScale(model, root(model), [c.A], diag(2, 3, 1.5, [0.5, 0.5, 0])); return { done: r.done, bricks: r.bricks }; });

// ---- studBricks, asMade, fitAll ----
const fitWorld = (model) => {
  const a = brick(model, model.root, 'studBrick', small, tr(0, 0, 0), 'A');
  const sharedIid = model.place(model.root, a.md.id, tr(2, 0, 0));
  const b = brick(model, model.root, 'studHoles', { nx: 2, ny: 2 }, tr(0, 3, 0), 'B');
  const e = brick(model, model.root, 'studBrick', { nx: 1, ny: 2, plates: 1 }, tr(0, 6, 0), 'E');
  const p = e.md.mesh.pos(2); e.md.mesh.setPos(2, p[0], p[1] + 0.0005, p[2]);
  const G = group(model, model.root, 'G', tr(0, 9, 0));
  const l = brick(model, G.g, 'studBrick', { nx: 1, ny: 1, plates: 1 }, tr(0, 0, 0), 'L');
  const fid = model.addFolder('Locked'); model.folders.find((f) => f.id === fid).locked = true; model.setFolder(model.root, [G.iid], fid);
  const u = brick(model, model.root, 'studBrick', { nx: 1, ny: 1, plates: 1 }, tr(0, 12, 0), 'U');
  return { a: a.iid, shared: sharedIid, b: b.iid, e: e.iid, G: G.iid, l: l.iid, u: u.iid, ds: [a.md.id, b.md.id, e.md.id, l.md.id, u.md.id] };
};
run('stud_bricks', fitWorld, (model) => R.studBricks(model).map((q) => ({ def: q.def.id, iid: q.iid, n: q.n, locked: q.locked })));
run('as_made', fitWorld, (model, c) => c.ds.map((id) => [id, R.asMade(model.defs.get(id))]));
run('fit_all', fitWorld, (model) => R.fitAll(model, 0.0003));
run('fit_all_same', fitWorld, (model) => R.fitAll(model, 0.0001));
run('fit_all_zero', fitWorld, (model) => R.fitAll(model, 0));
run('fit_all_clamped', fitWorld, (model) => R.fitAll(model, 9));
run('fit_all_painted', (model) => { const w = fitWorld(model); const d = model.defs.get(w.ds[0]), me = d.mesh, pi = me.paintIndex('#00ff00'); for (let f = 0; f < me.nf; f += 2) me.setFaceMat(f, pi); return w; }, (model) => R.fitAll(model, 0.0004));
run('fit_all_empty', () => ({}), (model) => R.fitAll(model, 0.0003));
run('stud_bricks_depth', (model) => { let g = model.root; for (let i = 0; i < 3; i++) g = group(model, g, 'g' + i, tr(0, 0, 0)).g; brick(model, g, 'studBrick', small, I); return {}; }, (model) => R.studBricks(model).map((q) => ({ def: q.def.id, iid: q.iid, n: q.n, locked: q.locked })));

const prefixes = { scale: ['scale_'], type: ['type_'], group: ['group', 'holders', 'bricks_under', 'copies_'], fit: ['stud_bricks', 'as_made', 'fit_all'] };
out.scenarios = out.scenarios.filter((q) => prefixes[part].some((p) => q.name.startsWith(p)));
console.log(JSON.stringify(out));

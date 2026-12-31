// The Node oracle for cc-manifold's lazy CSG tree on repeated unions (`to_leaf`'s collapse; manifold-3d 3.5.4 wasm):
//   node tests/lazy_chain_oracle.mjs <path to manifold-3d/manifold.js> > tests/lazy_chain.json
// Each case is a small program on named handles (make a solid, add / subtract / intersect, translate, union a list, delete a handle,
// read the mesh) and the digest of every mesh it read. `delete` is the wasm's `.delete()`: the C++ object is destroyed and the lazy
// tree may fold the node it held (`use_count`). The Rust test `tests/lazy_chain.rs` runs the same programs, a delete being a drop.
const manArg = process.argv[2];
if (!manArg) { console.error('usage: node lazy_chain_oracle.mjs <path to manifold-3d/manifold.js>'); process.exit(2); }
const M = await (await (await import(manArg.startsWith('/') ? new URL('file://' + manArg).href : manArg)).default)();
M.setup();
const { Manifold } = M;
const digest = (m) => {
  const g = m.getMesh();
  let a = 0, b = 0;
  g.vertProperties.forEach((x, i) => { a += x * ((i % 7) + 1); });
  g.triVerts.forEach((x, i) => { b += x * ((i % 5) + 1); });
  return { numTri: m.numTri(), numVert: m.numVert(), volume: m.volume(), area: m.surfaceArea(), vsum: a, tsum: b, status: m.status() };
};
function run(prog) {
  const h = new Map(), reads = [];
  for (const s of prog) {
    if (s.op === 'make') {
      let m = s.kind === 'cube' ? Manifold.cube(s.size, !!s.center) : s.kind === 'sphere' ? Manifold.sphere(s.size[0], s.size[1]) : Manifold.cylinder(s.size[0], s.size[1], s.size[2], s.size[3], !!s.center);
      if (s.r) { const n = m.rotate(s.r); m.delete(); m = n; }
      if (s.t) { const n = m.translate(s.t); m.delete(); m = n; }
      h.set(s.id, m);
    } else if (s.op === 'add') h.set(s.id, h.get(s.a).add(h.get(s.b)));
    else if (s.op === 'sub') h.set(s.id, h.get(s.a).subtract(h.get(s.b)));
    else if (s.op === 'int') h.set(s.id, h.get(s.a).intersect(h.get(s.b)));
    else if (s.op === 'translate') h.set(s.id, h.get(s.a).translate(s.t));
    else if (s.op === 'union') h.set(s.id, Manifold.union(s.list.map((i) => h.get(i))));
    else if (s.op === 'del') { h.get(s.id).delete(); h.delete(s.id); }
    else if (s.op === 'mesh') reads.push(digest(h.get(s.id)));
    else throw new Error('op ' + s.op);
  }
  for (const m of h.values()) m.delete();
  return reads;
}
let seed = 4242;
const rnd = () => { seed = (seed * 1664525 + 1013904223) % 4294967296; return seed / 4294967296; };
const piece = (id, k) => {
  const kind = k % 3 === 0 ? 'sphere' : 'cube';
  const t = [3 * rnd() * 2, 3 * rnd() * 2, 2 * rnd()];
  return kind === 'sphere' ? { op: 'make', id, kind, size: [2 + rnd(), 12], t } : { op: 'make', id, kind, size: [3 + 2 * rnd(), 3 + 2 * rnd(), 3 + rnd()], r: [rnd() * 40, rnd() * 40, rnd() * 90], t, center: true };
};
const cases = [];
const push = (name, prog) => cases.push({ name, prog, want: run(prog) });
// left folds of n pieces under four delete policies: none, the operand, the previous result, both
for (const n of [3, 4, 5, 7]) for (const policy of ['none', 'operand', 'prev', 'both']) {
  for (const ops of ['add', 'mixed']) {
    const prog = [];
    for (let i = 0; i < n; i++) prog.push(piece('p' + i, i));
    let cur = 'p0';
    for (let i = 1; i < n; i++) {
      const o = ops === 'add' ? 'add' : ['add', 'sub', 'add', 'int'][i % 4];
      const nid = 'u' + i;
      prog.push({ op: o, id: nid, a: cur, b: 'p' + i });
      if (policy === 'operand' || policy === 'both') prog.push({ op: 'del', id: 'p' + i });
      if (policy === 'prev' || policy === 'both') prog.push({ op: 'del', id: cur });
      cur = nid;
    }
    prog.push({ op: 'mesh', id: cur });
    push(`fold_${ops}_${n}_${policy}`, prog);
  }
}
// the same folds reading the mesh half way, then going on
for (const n of [4, 6]) for (const policy of ['none', 'both']) {
  const prog = [];
  for (let i = 0; i < n; i++) prog.push(piece('p' + i, i));
  let cur = 'p0';
  for (let i = 1; i < n; i++) {
    const nid = 'u' + i;
    prog.push({ op: 'add', id: nid, a: cur, b: 'p' + i });
    if (i === 2) prog.push({ op: 'mesh', id: nid });
    if (policy === 'both') { prog.push({ op: 'del', id: 'p' + i }); prog.push({ op: 'del', id: cur }); }
    cur = nid;
  }
  prog.push({ op: 'mesh', id: cur });
  push(`fold_read_${n}_${policy}`, prog);
}
// right nested, balanced, a result used twice, a transform in the middle, a list union plus one
for (const policy of ['none', 'both']) {
  const del = (ids) => (policy === 'both' ? ids.map((id) => ({ op: 'del', id })) : []);
  const mk = (n) => Array.from({ length: n }, (_, i) => piece('p' + i, i));
  push(`right_${policy}`, [...mk(4), { op: 'add', id: 'r2', a: 'p2', b: 'p3' }, ...del(['p2', 'p3']), { op: 'add', id: 'r1', a: 'p1', b: 'r2' }, ...del(['p1', 'r2']), { op: 'add', id: 'r0', a: 'p0', b: 'r1' }, { op: 'mesh', id: 'r0' }]);
  push(`balanced_${policy}`, [...mk(4), { op: 'add', id: 'l', a: 'p0', b: 'p1' }, { op: 'add', id: 'r', a: 'p2', b: 'p3' }, ...del(['p0', 'p1', 'p2', 'p3']), { op: 'add', id: 'u', a: 'l', b: 'r' }, ...del(['l', 'r']), { op: 'mesh', id: 'u' }]);
  push(`shared_${policy}`, [...mk(4), { op: 'add', id: 'u', a: 'p0', b: 'p1' }, ...del(['p0', 'p1']), { op: 'add', id: 'v', a: 'u', b: 'p2' }, { op: 'add', id: 'w', a: 'u', b: 'p3' }, ...del(['u']), { op: 'mesh', id: 'v' }, { op: 'mesh', id: 'w' }]);
  push(`moved_${policy}`, [...mk(4), { op: 'add', id: 'u', a: 'p0', b: 'p1' }, ...del(['p0', 'p1']), { op: 'translate', id: 'm', a: 'u', t: [1, 2, 3] }, ...del(['u']), { op: 'add', id: 'v', a: 'm', b: 'p2' }, ...del(['m', 'p2']), { op: 'add', id: 'x', a: 'v', b: 'p3' }, { op: 'mesh', id: 'x' }]);
  push(`list_${policy}`, [...mk(5), { op: 'add', id: 'u', a: 'p0', b: 'p1' }, ...del(['p0', 'p1']), { op: 'union', id: 'w', list: ['u', 'p2', 'p3'] }, ...del(['u', 'p2', 'p3']), { op: 'add', id: 'x', a: 'w', b: 'p4' }, { op: 'mesh', id: 'x' }]);
  push(`self_${policy}`, [...mk(2), { op: 'add', id: 'u', a: 'p0', b: 'p0' }, { op: 'add', id: 'v', a: 'u', b: 'u' }, ...del(['p0']), { op: 'add', id: 'w', a: 'v', b: 'p1' }, { op: 'mesh', id: 'w' }]);
}
// one solid added to itself moved, again and again (a row)
for (const policy of ['none', 'both']) {
  const prog = [piece('a', 1)];
  let cur = 'a';
  for (let i = 1; i <= 6; i++) {
    prog.push({ op: 'translate', id: 't' + i, a: 'a', t: [2.5 * i, 0.3 * i, 0] });
    prog.push({ op: 'add', id: 'u' + i, a: cur, b: 't' + i });
    if (policy === 'both') { prog.push({ op: 'del', id: 't' + i }); if (cur !== 'a') prog.push({ op: 'del', id: cur }); }
    cur = 'u' + i;
  }
  prog.push({ op: 'mesh', id: cur });
  push(`row_${policy}`, prog);
}
console.log(JSON.stringify(cases));

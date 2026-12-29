// The Node oracle for gear-hypoid.js (0.17.0): hypoidDims, wheelFlank, contactAt, pinionBlank, pinionFlank, hypoidCheck, hypoidBuild,
// hypoidProblem, hypoidReadout, the two meshes (summarised) and hypoidMatrix, on several pairs and on refused ones.
//   node hypoid_oracle.mjs <partcraft-0.17.0>/app > tests/data/gear_hypoid_oracle.json
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const H = await import(new URL('gear-hypoid.js', appDir).href);
const sum = (a) => Array.from(a).reduce((s, v) => s + v, 0);
const arr = (a) => ({ n: a.length, sum: sum(a), first: Array.from(a).slice(0, 6), last: Array.from(a).slice(-6) });
const meshSum = (m) => { const tags = {}; for (const t of m.tags) tags[t] = (tags[t] || 0) + 1; return { pos: arr(m.pos), tri: arr(m.tri), tags, volume: m.volume }; };
const base = { teeth: 8, mate: 40, module: 2, width: 12, offset: 8, spiral: 30, hand: 'left', below: true, pressure: 20, backlash: 0.1, bore: 6, bore2: 20 };
const pairs = {
  base,
  right_above: { ...base, hand: 'right', below: false, offset: 5, backlash: 0 },
  right_below: { ...base, hand: 'right', below: true, offset: 6, bore: 0, bore2: 0, teeth: 10, mate: 30, width: 10 },
  no_offset: { ...base, offset: 0, bore: 0, spiral: 20, pressure: 25 },
  default_spiral: { teeth: 9, mate: 36, module: 1.5, width: 8, pressure: 20, hand: 'left' },
};
const bads = {
  pinion_few: { ...base, teeth: 4 }, wheel_few: { ...base, mate: 15 }, ratio: { ...base, teeth: 20, mate: 25 }, spiral: { ...base, spiral: 50 },
  offset_sign: { ...base, offset: -1 }, size: { ...base, module: 0 }, pressure: { ...base, pressure: 40 }, width: { ...base, width: 30 },
  offset_big: { ...base, offset: 30 }, string_offset: { ...base, offset: 'x' }, no_width: { ...base, width: undefined }, bore_big: { ...base, bore: 40 }, bore2_big: { ...base, bore2: 200 },
  frac_teeth: { ...base, teeth: 8.5 },
};
const cases = [];
const dimsOf = (p) => { const d = H.hypoidDims(p); if (d.problem) return { problem: d.problem }; const o = {}; for (const [k, v] of Object.entries(d)) if (typeof v !== 'function') o[k] = v; return o; };
for (const [name, p] of Object.entries({ ...pairs, ...bads })) {
  const out = { dims: dimsOf(p) };
  out.problem = H.hypoidProblem(p) ?? null;
  cases.push({ name, op: 'dims', p, out });
}
for (const [name, p] of Object.entries(pairs)) {
  const d = H.hypoidDims(p);
  if (d.problem) { console.error(name, 'problem', JSON.stringify(d.problem)); continue; }
  const t0 = Date.now();
  const flank = H.wheelFlank(p, 6, 4);
  const grid = (g) => g.map((row) => row.map((c) => [...c.P, ...c.n]));
  cases.push({ name, op: 'wheelFlank', p, out: { left: arr(grid(flank.left).flat(2)), right: arr(grid(flank.right).flat(2)), corner: grid(flank.left)[0][0] } });
  const pts = [[1, d.R2, 0], [-1, d.R2, 0], [1, d.Ri, -0.5], [-1, d.Ro, 0.7], [1, d.R2 * 1.02, 1]].map(([side, rho, eta]) => {
    const c = H.contactAt(d, side, rho, eta);
    return { side, rho, eta, out: c };
  });
  cases.push({ name, op: 'contactAt', p, pts, out: pts.map((x) => x.out) });
  cases.push({ name, op: 'blank', p, zs: [d.za, (d.za + d.zb) / 2, d.zb], out: [d.za, (d.za + d.zb) / 2, d.zb].map((z) => H.pinionBlank(d, z)) });
  const fl = H.pinionFlank(d, 6, 4);
  if (fl) {
    const chk = H.hypoidCheck(d, fl, 12, 0);
    cases.push({ name, op: 'flank', p, out: { z: fl.z, root: fl.root, tip: fl.tip, lo: fl.lo, hi: fl.hi, undercut: fl.undercut, tipWidth: fl.tipWidth, check: chk, lead: H.hypoidCheck(d, fl, 12, 0.05) } });
  } else cases.push({ name, op: 'flank', p, out: null });
  const b = H.hypoidBuild(p);
  cases.push({ name, op: 'build', p, out: b.problem ? { problem: b.problem } : { flank: { z: b.flank.z, root: b.flank.root, tip: b.flank.tip, lo: b.flank.lo, hi: b.flank.hi, undercut: b.flank.undercut, tipWidth: b.flank.tipWidth }, check: b.check, readout: H.hypoidReadout(p), rim: H.wheelRim(b.d), matrix: H.hypoidMatrix(b.d), pinion: b.problem ? null : meshSum(H.pinionMesh(b)), wheel: b.problem ? null : meshSum(H.wheelMesh(b)) } });
  console.error(name, 'done', (Date.now() - t0) / 1000);
}
for (const name of ['bore_big', 'bore2_big', 'width', 'offset_big']) cases.push({ name, op: 'build', p: bads[name], out: { problem: H.hypoidBuild(bads[name]).problem } , readout: H.hypoidReadout(bads[name]) });
console.log(JSON.stringify({ cases }, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));

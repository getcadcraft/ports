// DC_APP=<0.17.0 app folder> DC_KEYONLY=1 node --import ./reg.mjs o_rcbuild17.mjs <out.json> <rc_handbars_oracle.json>
// rc-detail.js of 0.17.0: cleanRc with bars placed by hand, rcBuild with dapped ends, corbels and hand bars placed on members (placed-rc.js), roleText, rcAnchor.
// The hand bars' inputs are those of the 0.16-era oracle of rc/handbars (its `clean[].in`).
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const L = (f) => import(path.join(A, f));
const E = await L('rc/elements.js'), Rd = await L('rc-detail.js'), Dp = await L('dapped.js'), Cb = await L('corbel.js'), Pl = await L('placed-rc.js');
const hb = JSON.parse(fs.readFileSync(process.argv[3], 'utf8'));
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v, (k, x) => (typeof x === 'number' && !isFinite(x) ? '@nan' : x)));
let seed = 99;
const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const rf = (a, b) => Math.round((a + rnd() * (b - a)) * 10) / 10, ri = (a, b) => Math.round(a + rnd() * (b - a)), pick = (l) => l[Math.floor(rnd() * l.length)];
const handIn = hb.clean.map((c) => c.in);
const digest = (rb) => ({
  items: rb.items.map((i) => ({ id: i.el.id, checks: i.checks, groups: i.res.groups.map((g) => [g.role, g.bar, g.count ?? null, Math.round(g.length || 0), g.polys?.length ?? 0]), body: { issues: i.res.body.issues || null, size: i.res.body.size }, info: i.res.info.placedError || null })),
  hand: rb.hand, seats: rb.seats, placed: Object.fromEntries(rb.placed),
  schedule: { rows: rb.schedule.rows, fittings: rb.schedule.fittings ?? null },
  byIdKeys: [...rb.byId.keys()], byIdSame: [...rb.byId].every(([k, v]) => rb.items.find((i) => i.el.id === k) === v),
});
const out = { clean: [], build: [], anchors: [], anchorRc: null };
// ---- cleanRc with hand bars
for (let n = 0; n < 4; n++) {
  const placed = handIn.filter((_, i) => i % 4 === n || n === 3);
  const j = { settings: { code: n % 2 ? 'ec2' : 'aci' }, elements: n === 1 ? [] : [{ kind: 'beam', name: 'B1', a: [0, 0, 3000], b: [4000, 0, 3000], w: 300, h: 600, id: 'e1' }], placed: [...placed, { id: 'zz', bar: '#99', shape: 'S' }, 5, null], loose: [] };
  out.clean.push({ j, rc: J(Rd.cleanRc(j)) });
}
out.clean.push({ j: { placed: [] }, rc: J(Rd.cleanRc({ placed: [] })) }, { j: { placed: [handIn[0]] }, rc: J(Rd.cleanRc({ placed: [handIn[0]] })) });
// ---- rcBuild
const beam = (id, a, b, extra = {}) => ({ id, kind: 'beam', a, b, w: 400, h: 450, cover: 40, stir: { bar: '#4' }, ...extra });
const col = (id, x, y, extra = {}) => ({ id, kind: 'column', x, y, z0: 0, z1: 3000, w: 500, d: 300, rot: 90, cover: 25, ties: { bar: '#3' }, ...extra });
for (let n = 0; n < 10; n++) {
  const bz = pick([3000, 3425, 3425, 2900]), by = n % 2 ? 495.88 : 239.4193414316603;
  const elements = [{ kind: 'beam', name: 'B1', a: [-20.2355, by, bz], b: [6479.76, by, bz], w: pick([400, 400, 120]), h: 450, id: 'b1' }, { kind: 'column', name: 'C1', x: 327.53, y: 239.42, z0: 0, z1: 3000, w: 500, d: 300, rot: 90, id: 'c1' }, { kind: 'beam', name: 'B2', a: [0, 3000, 3000], b: [5000, 3000, 3000], w: 300, h: 600, id: 'b2' }];
  if (n % 3 === 2) elements.push({ kind: 'column', name: 'C2', x: 5000, y: 3000, z0: 0, z1: 3000, w: 400, d: 400, rot: 0, id: 'c2' });
  const rc = Rd.cleanRc({ elements, placed: n % 2 ? handIn.filter((_, i) => (i + n) % 3 === 0) : [] , loose: n % 4 === 3 ? [{ id: 'x1', pts: [[0, 0, 0], [1000, 0, 0], [1000, 500, 300]], db: 12.7, rc: [40] }] : [] });
  const ids = rc.elements.map((e) => e.id);
  const daps = [], cbs = [];
  const dap = (id, host, extra = {}) => Dp.cleanDapped({ id, host, dn: rf(150, 330), ln: rf(100, 400), xb: rf(50, 160), a: rf(60, 200), bl: rf(80, 250), nibN: ri(1, 5), hanN: ri(2, 6), ...extra });
  daps.push(dap('d1', { el: ids[0], end: 'start' }, { dn: 2000, xb: 91.9, bl: 191.9 }), dap('d2', { el: ids[0], end: 'end' }, { Vu: pick([450, 3000]) }));
  if (n % 2) daps.push(dap('d3', { el: ids[0], end: 'start' }), dap('d4', { el: ids[1], end: 'start' }), dap('d5', { el: 'nope', end: 'start' }), dap('d6', { el: ids[2], end: 'start' }, { nibBar: '#8', nibN: ri(3, 9) }));
  const cb = (id, host, extra = {}) => Cb.cleanCorbel({ id, host, proj: rf(120, 300), av: rf(60, 160), bl: rf(80, 200), bb: rf(100, 300), mainN: ri(1, 6), tieN: ri(1, 5), ...extra });
  cbs.push(cb('k1', { el: ids[1], face: 1, z: 3000 }, { av: 105.87, bl: 140, bb: pick([162.7, 600]) }), cb('k2', { el: ids[1], face: pick([0, 1, 2, 3]), z: rf(500, 2500) }, { Vu: pick([200, 4000]) }));
  if (n % 3 === 2) cbs.push(cb('k3', { el: 'c2', face: 3, z: 1000 }), cb('k4', { el: ids[0], face: 1, z: 1000 }));
  const state = { rc, dappedEnds: daps.filter(Boolean), corbels: cbs.filter(Boolean), footings: [] };
  const rb = Rd.rcBuild(state);
  const nibs = state.corbels.length && Pl.nibsOver ? J(Pl.nibsOver(state, rb.placed, rc.elements[1], state.corbels[0], { beamFrame: E.beamFrame, columnFrame: E.columnFrame })) : null;
  out.build.push(J({ state, ...digest(rb), nibs }));
}
// ---- rcAnchor of a placed bar
{
  const rc = Rd.cleanRc({ placed: handIn });
  out.anchorRc = { placed: rc.placed };
  for (const b of rc.placed) out.anchors.push({ id: b.id, anchor: J(Rd.rcAnchor({ rc }, { kind: 'rchand', id: b.id })) });
  out.anchors.push({ id: 'nope', anchor: J(Rd.rcAnchor({ rc }, { kind: 'rchand', id: 'nope' })) });
}
fs.writeFileSync(process.argv[2], JSON.stringify(J(out)));
console.log(out.clean.length, 'clean', out.build.length, 'builds', out.anchors.length, 'anchors', out.build.reduce((n, b) => n + b.seats.length, 0), 'seats');

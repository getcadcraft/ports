// DC_APP=<0.17.0 app folder> DC_KEYONLY= node --import ./reg.mjs o_purlin_cleat.mjs <out.json>   (writes data/purlin_cleat_017_oracle.json)
// purlin.js of 0.17.0: buildPurlinCleat (the plate, holes, bolts, weld, notes and info of a cleat for a tube or a channel over a beam: level and sloped, either side,
// through one wall or both, slotted, refused cases) and purlinCrossings for the same members. i18n is the echo stub (key#[["name","value"]]).
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const { buildPurlinCleat, purlinCrossings } = await import(path.join(A, 'purlin.js'));
const { getProfile } = await import(path.join(A, 'profiles.js'));
const { frame, voffFor } = await import(path.join(A, 'geom.js'));
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const mem = (id, position, profile, start, end, rotation = 0) => ({ id, material: 'A992', name: '', cuts: [], holes: [], phase: 1, rotation, position, type: 'beam', profile, start, end });
const P0 = { tp: 6, width: 100, height: 125, boltD: 12, hole: 14, grade: 'A325', rows: 2, pitch: 50, cols: 2, gauge: 50, edge: 38, slotPu: 0, walls: 1, side: 0, weld: 5, allowance: 20, plateGrade: 'A36' };
const tube = (o = {}) => mem('m1', 'bottom', o.profile || 'HSS4x4x1/4', o.start || [2000, -2000, 3000], o.end || [2000, 2000, 3000], o.rotation || 0);
const beam = (o = {}) => mem('m2', 'top', o.profile || 'W12x26', o.start || [0, 0, 3000], o.end || [6000, 0, 3000]);
const T = 5.710593137499643;
const specs = [
  ['tube over a level beam', [tube(), beam()], {}],
  ['same, other side', [tube(), beam()], { side: 1 }],
  ['walls 0', [tube(), beam()], { walls: 0 }],
  ['three columns, slotted', [tube({ profile: 'HSS6x4x1/4' }), beam()], { width: 120, height: 150, rows: 3, cols: 3, gauge: 40, slotPu: 20 }],
  ['one bolt', [tube(), beam()], { tp: 8, boltD: 16, hole: 18, rows: 1, cols: 1, edge: 30 }],
  ['close bolts', [tube(), beam()], { width: 60, height: 140, pitch: 25, cols: 3, gauge: 20, edge: 10 }],
  ['sloped beam', [tube({ start: [2000, -2000, 3200], end: [2000, 2000, 3200] }), beam({ end: [6000, 0, 3600] })], {}],
  ['sloped beam, purlin turned to it', [tube({ start: [2000, -2000, 3200], end: [2000, 2000, 3200], rotation: T }), beam({ end: [6000, 0, 3600] })], {}],
  ['sloped beam, purlin turned to it (other way)', [tube({ start: [2000, -2000, 3200], end: [2000, 2000, 3200], rotation: -T }), beam({ end: [6000, 0, 3600] })], {}],
  ['sloped beam, downhill the other way', [tube({ start: [4000, -2000, 3400], end: [4000, 2000, 3400], rotation: -T }), beam({ start: [6000, 0, 3000], end: [0, 0, 3600] })], {}],
  ['purlin far above', [tube({ start: [2000, -2000, 3030], end: [2000, 2000, 3030] }), beam()], {}],
  ['purlin near an end', [tube({ end: [2000, 100, 3000] }), beam()], {}],
  ['channel purlin', [tube({ profile: 'C8x11.5' }), beam()], {}],
  ['channel purlin, other side', [tube({ profile: 'C8x11.5' }), beam()], { side: 1 }],
  ['channel turned', [tube({ profile: 'C8x11.5', rotation: 20 }), beam()], {}],
  ['channel turned over', [tube({ profile: 'C8x11.5', rotation: 180 }), beam()], {}],
  ['tube on a tube beam', [tube(), beam({ profile: 'HSS8x8x3/8' })], {}],
  ['tube on a channel beam', [tube(), beam({ profile: 'C10x20' })], {}],
  ['wide plate on a narrow beam', [tube(), beam({ profile: 'W6x9' })], { width: 200 }],
  ['purlin along the beam', [tube({ start: [500, 0, 3000], end: [4000, 0, 3000] }), beam()], {}],
  ['purlin is an angle', [tube({ profile: 'L4x4x1/4' }), beam()], {}],
  ['beam is an angle', [tube(), beam({ profile: 'L4x4x1/4' })], {}],
  ['a missing member', [tube()], {}],
  ['rotated tube', [tube({ rotation: 45 }), beam()], {}],
];
const out = specs.map(([name, members, over], i) => {
  const conn = { id: 'j' + (i + 1), type: 'purlin', purlin: 'm1', support: 'm2', params: { ...P0, ...over } };
  const parts = new Map(members.map((m) => { const profile = getProfile(m.profile, []); return [m.id, { m, profile, frame: frame(m.start, m.end, m.rotation), voff: voffFor(m.position, profile.depth), setback: { start: 0, end: 0 }, plane: { start: null, end: null }, bevels: { start: null, end: null }, cuts: [], extraHoles: [] }]; }));
  const made = buildPurlinCleat(conn, { parts });
  return { name, members, conn, made: J(made), crossings: J(purlinCrossings({ members, profiles: [], connections: [] })) };
});
fs.writeFileSync(process.argv[2], JSON.stringify(J(out)));

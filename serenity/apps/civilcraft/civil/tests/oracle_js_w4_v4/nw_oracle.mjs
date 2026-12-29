// APP=<0.17.0 app folder> node --import ./loader.mjs nw_oracle.mjs > ../data/ifc_civil_networks_oracle.json   (APP defaults to ./app)
// ifc-civil-networks.js writeIfcNetworks with a recording writer context: every call the function makes into the context, in order, and the
// counts, for four runs (metres / feet, the schema with and without IfcDistributionSystem, a sanitary network, a network with no members).
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const { writeIfcNetworks } = await imp('ifc-civil-networks.js');
const nj = (v) => (typeof v === 'number' ? (Number.isFinite(v) ? v : null) : v === undefined ? null : v);
const pt = (x, y, z) => ({ x, y, z });
const model = {
  network: {
    name: "Storm 'A'", type: 'storm', rules: { minSlope: 0.005, minCover: 0.9, minDrop: 0.03 },
    pipes: [
      { id: 'p1', name: 'P1', a: pt(10, 20, 98), b: pt(60, 20, 97.5), dia: 0.3, len: 50, diaText: '300 mm', slope: 0.01, cover: 1.2, from: 's1', to: 's2' },
      { id: 'p2', name: 'P2 vertical', a: pt(60, 20, 97.5), b: pt(60, 20, 90), dia: 0.45, len: 7.5, diaText: '450 mm', slope: 1, cover: 1, from: 's2', to: 's3' },
      { id: 'p3', name: 'P3 zero', a: pt(1, 1, 1), b: pt(1, 1, 1), dia: 0.3, len: 0, diaText: '300 mm', slope: 0, cover: 1, from: 'a', to: 'b' },
      { id: 'p4', name: 'P4 no invert', a: pt(0, 0, NaN), b: pt(30, 40, NaN), dia: 0.2, len: 50, diaText: '200 mm', slope: null, cover: null, from: 's3', to: 's4' },
    ],
    structures: [
      { id: 's1', name: 'MH1', kind: 'manhole', shape: 'round', x: 10, y: 20, bottom: 96.5, rim: 101, w: 1.2, l: 1.2, ang: 0, predefined: 'MANHOLE', typeName: 'Precast', sumpDepth: 0.3, rimFrom: 'Surface' },
      { id: 's2', name: 'Box', kind: 'inlet', shape: 'rect', x: 60, y: 20, bottom: 96, rim: 100.5, w: 0.9, l: 1.5, ang: 0.5, predefined: 'INSPECTIONCHAMBER', typeName: 'Box', sumpDepth: 0, rimFrom: 'Manual' },
      { id: 's3', name: 'Zero', kind: 'junction', shape: 'round', x: 60, y: 60, bottom: 90, rim: 99, w: 0, l: 0, ang: 0, predefined: 'MANHOLE', typeName: '', sumpDepth: 0, rimFrom: 'Surface' },
      { id: 's4', name: 'Shallow', kind: 'outlet', shape: 'round', x: 0, y: 0, bottom: 100, rim: 100, w: 1, l: 1, ang: 0, predefined: 'MANHOLE', typeName: '', sumpDepth: 0, rimFrom: 'Surface' },
    ],
  },
  water: {
    name: 'Water', cover: 1,
    pipes: [
      { id: 'w1', name: 'W1', a: pt(0, 0, 99), b: pt(40, 0, 99), dia: 0.1, len: 40, diaText: '100 mm', cover: 1 },
      { id: 'w2', name: 'W2 zero', a: pt(0, 0, 99), b: pt(0, 0, 99), dia: 0.1, len: 0, diaText: '100 mm', cover: 1 },
    ],
    fixtures: [
      { id: 'f1', name: 'Hydrant', kind: 'hydrant', x: 5, y: 0, z: 99, dia: 0, source: 'placed', angle: null },
      { id: 'f2', name: 'Gate', kind: 'valve', x: 10, y: 0, z: 99, dia: 0.3, source: 'implied', angle: 0 },
      { id: 'f3', name: 'Air', kind: 'airvalve', x: 15, y: 0, z: 99, dia: 0, source: 'implied' },
      { id: 'f4', name: 'Blow', kind: 'blowoff', x: 20, y: 0, z: 99, dia: 0, source: 'placed', angle: 90 },
      { id: 'f5', name: 'Meter', kind: 'meter', x: 25, y: 0, z: 99, dia: 0, source: 'placed' },
      { id: 'f6', name: 'Tee', kind: 'tee', x: 30, y: 0, z: 99, dia: 0, source: 'implied', angle: 45 },
      { id: 'f7', name: 'Cross', kind: 'cross', x: 32, y: 0, z: 99, dia: 0, source: 'implied' },
      { id: 'f8', name: 'Bend', kind: 'bend', x: 34, y: 0, z: 99, dia: 0, source: 'implied' },
      { id: 'f9', name: 'Reducer', kind: 'reducer', x: 36, y: 0, z: 99, dia: 0, source: 'implied' },
      { id: 'f10', name: 'Cap', kind: 'cap', x: 38, y: 0, z: 99, dia: 0, source: 'implied' },
      { id: 'f11', name: 'Unknown', kind: 'pump', x: 39, y: 0, z: 99, dia: 0, source: 'implied' },
    ],
  },
  utilities: {
    attribution: 'Data © OpenStreetMap contributors',
    runs: [
      { id: 'u1', name: 'Gas main', service: 'gas', a: pt(0, 10, 98), b: pt(50, 10, 98), dia: 0.15, material: 'PE', owner: 'Utility Co', depth: 1.1, source: 'osm', osm: 'way/123', cable: false },
      { id: 'u2', name: 'Power', service: 'power', a: pt(0, 12, 98.5), b: pt(50, 14, 98.5), dia: 0.05, material: '', owner: '', depth: 0.8, source: 'drawn', cable: true },
      { id: 'u3', name: 'Zero', service: 'gas', a: pt(0, 0, 0), b: pt(0, 0, 0), dia: 0.05, depth: 1, source: 'drawn' },
      { id: 'u4', name: 'Steam', service: 'steam', a: pt(0, 20, 98), b: pt(10, 20, 98), dia: 0.2, material: 'Steel', depth: 1.5, source: 'drawn' },
      { id: 'u5', name: 'Sewer', service: 'sewer', a: pt(0, 30, 97), b: pt(40, 30, 96), dia: 0.25, material: 'PVC', owner: 'City', depth: 2, source: 'drawn' },
    ],
    nodes: [
      { id: 'n1', name: 'Hydrant', service: 'water', kind: 'hydrant', x: 3, y: 3, z: 99, owner: 'City', source: 'osm', osm: 'node/9' },
      { id: 'n2', name: 'MH', service: 'sewer', kind: 'manhole', x: 4, y: 4, z: 99, source: 'drawn' },
      { id: 'n3', name: 'Chamber', service: 'storm', kind: 'chamber', x: 5, y: 5, z: 99, source: 'drawn' },
      { id: 'n4', name: 'Valve', service: 'water', kind: 'valve', x: 6, y: 6, z: 99, source: 'drawn' },
      { id: 'n5', name: 'Cabinet', service: 'telecom', kind: 'cabinet', x: 7, y: 7, z: 99, source: 'drawn' },
      { id: 'n6', name: 'Pole', service: 'power', kind: 'pole', x: 8, y: 8, z: 99, source: 'drawn' },
    ],
  },
};
const clone = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? '$NaN' : x)), (k, x) => (x === '$NaN' ? NaN : x));
const run = (m, unit, has) => {
  const ev = [], counts = { pipes: 0, structures: 0 };
  let seq = 0;
  const attrs = (a) => Object.entries(a).map(([k, v]) => [k, v === undefined ? null : v]);
  const ctx = {
    w: {
      has: (c) => { ev.push(['w_has', c]); return has.includes(c); },
      ent: (c, a) => { seq++; ev.push(['w_ent', c, attrs(a)]); return 'W' + seq; },
      pt: (p) => { ev.push(['w_pt', p.map(nj)]); return 'PT(' + p.map(String).join(',') + ')'; },
      dir: (d) => { ev.push(['w_dir', d.map(nj)]); return 'DIR(' + d.map(String).join(',') + ')'; },
    },
    lx: (x) => x - 1000, ly: (y) => y - 2000, lz: (z) => z - 50, unit, counts,
    root: (c, tag, a) => { ev.push(['root', c, tag, attrs(a)]); return 'R:' + tag; },
    O2: 'O2', ax2d0: 'AX2D0', cBody: 'CBODY', site: 'SITE',
    pset: (objs, name, rows, tag) => ev.push(['pset', objs, name, rows.map((r) => [r[0], nj(r[1]), r[2]]), tag]),
    qto: (objs, name, rows, tag) => ev.push(['qto', objs, name, rows.map((r) => [r[0], r[1], nj(r[2])]), tag]),
    shape: (reps) => { seq++; ev.push(['shape', reps.map((r) => ({ context: r[0], ident: r[1], type: r[2], items: r[3] }))]); return 'S' + seq; },
    element: (s) => { ev.push(['element', { cls: s.cls, pre: s.pre, name: s.name, label: s.label, tag: s.tag, rep: s.rep, at: null, extra: [] }]); return 'E:' + s.tag; },
    put: (c, el) => ev.push(['put', c, el]),
    R: (x) => 'R(' + String(x) + ')', words: (t) => 'W(' + t + ')', model: m,
  };
  writeIfcNetworks(ctx);
  return { unit, has, events: ev, counts };
};
const sanitary = clone(model); sanitary.network.type = 'sanitary'; delete sanitary.water; delete sanitary.utilities;
const nomembers = { network: { name: 'Empty', type: 'storm', rules: {}, pipes: [model.network.pipes[2]], structures: [model.network.structures[2]] }, water: { name: 'W', cover: 1, pipes: [], fixtures: [] }, utilities: { runs: [], nodes: [] } };
const out = {
  model: clone(model), sanitary, nomembers,
  runs: [run(clone(model), 'm', ['IfcDistributionSystem']), run(clone(model), 'ft', []), run(sanitary, 'm', ['IfcDistributionSystem']), run(nomembers, 'ft', [])],
};
console.log(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? '$' + (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v)));

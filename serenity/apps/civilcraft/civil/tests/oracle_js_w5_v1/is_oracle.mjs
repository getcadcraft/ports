// APP=<0.17.0 app folder> node is_oracle.mjs > ../data/ifc_civil_site_oracle.json   (APP defaults to ./app; no loader needed: ifc-civil-site.js imports only ifc/step.js)
// ifc-civil-site.js writeIfcSite (0.17.0) run with a recording context that stands in for writeCivilIfc's closures. Every call the writer makes
// into the context is logged in order; four runs vary which IFC classes the schema "has" (the fourth uses a model with one mass only).
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const { writeIfcSite } = await imp('ifc-civil-site.js');

const model = {
  fences: [
    {"id":"fn1","name":"North fence","type":"picket","panelThk":0.05,"posts":[{"id":"p1","x":10,"y":20,"base":0,"top":6,"size":0.4,"kind":"end"},{"id":"p2","x":18,"y":20.5,"base":0.2,"top":6.2,"size":0.4,"kind":"line"}],"panels":[{"id":"n1","a":{"x":10,"y":20,"z":0.1},"b":{"x":18,"y":20.5,"z":0.3},"height":5.5,"len":8.02},{"id":"n2","a":{"x":10,"y":20,"z":0},"b":{"x":10,"y":20,"z":0},"height":5,"len":0}],"rails":[{"id":"r1","a":{"x":10,"y":20,"z":3},"b":{"x":18,"y":20.5,"z":3.2},"size":0.1}],"pickets":[{"id":"k1","x":11,"y":20.1,"z":0,"dx":1,"dy":0.06,"w":0.1,"height":5},{"id":"k2","x":12,"y":20.1,"z":0,"dx":0,"dy":0,"w":0.1,"height":5}],"gates":[{"id":"g1","name":"Main gate","a":{"x":18,"y":20.5,"z":0},"b":{"x":21,"y":21,"z":0},"height":6,"width":3.04,"leaves":2},{"id":"g2","a":{"x":21,"y":21,"z":0},"b":{"x":24,"y":21,"z":0.5},"height":4,"width":3,"leaves":1}]},
    {"id":"fn2","posts":[],"panels":[],"rails":[],"gates":[]},
    {"id":"fn3","name":"Back","posts":[{"id":"p9","x":0,"y":0,"base":0,"top":2,"size":0.2,"kind":"corner"}],"panels":[{"id":"n9","a":{"x":0,"y":0,"z":0},"b":{"x":0,"y":5,"z":0},"height":2,"len":5}],"rails":[],"gates":[]}
  ],
  parcels: [
    {"id":"pc1","name":"Lot 1","area":1234.5,"pts":[{"x":0,"y":0},{"x":40,"y":0},{"x":40,"y":30},{"x":0,"y":30}]},
    {"id":"pc2","name":"O'Brien Lot","area":99,"pts":[{"x":50,"y":0},{"x":60,"y":0},{"x":55,"y":9}]}
  ],
  landscape: [
    {"tag":"tree1","cls":"IfcGeographicElement","predefined":"USERDEFINED","objectType":"Tree","name":"Oak","at":{"x":30,"y":12,"z":0.5,"rot":0.7},"body":{"kind":"cylinders","parts":[{"r":0.2,"z0":0,"z1":2},{"r":1.5,"z0":2,"z1":5},{"r":0,"z0":0,"z1":1},{"r":1,"z0":3,"z1":3}]},"psets":{"CadCraft_Plant":{"Species":"Quercus","Count":3,"Height":5.5,"Native":true,"Empty":"","Nothing":null,"LongText":"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx","Weird":[1,2],"Rate":1.5,"ShrubCount":2.5},"Other":{"A":1}},"material":"Wood","type":{"key":"oak","name":"Oak type","predefined":"USERDEFINED","psets":{"Pset_T":{"Kind":"deciduous","N":4},"Empty":{"E":""}}}},
    {"cls":"IfcFurniture","predefined":"NOTDEFINED","name":"Bench","body":{"kind":"prism","pts":[{"x":1,"y":1},{"x":3,"y":1},{"x":3,"y":2},{"x":1,"y":2}],"z0":0,"z1":0.5},"material":[{"name":"Wood","thickness":0.05},{"name":"Steel","thickness":0},{"name":"Wood","thickness":0.02}],"type":{"key":"oak","name":"Oak type again","psets":{}}},
    {"tag":"beds","cls":"IfcBuildingElementProxy","name":"Beds","body":{"kind":"prisms","list":[{"pts":[{"x":0,"y":0},{"x":1,"y":0},{"x":1,"y":1}],"z0":0,"z1":1},{"pts":[{"x":0,"y":0},{"x":1,"y":0}],"z0":0,"z1":1},{"kind":"cylinders","parts":[{"r":1,"z0":0,"z1":1}]}]},"type":{"key":"beds","cls":"IfcBuildingElementProxyType","name":"Bed type","psets":{"P":{"Q":1}}}},
    {"cls":"IfcSlab","predefined":"PAVING","name":"Path","at":{"x":5,"y":5},"body":{"kind":"mesh","positions":[0,0,0,1,0,0,0,1,0.5],"indices":[0,1,2]},"type":{"key":"path","name":"Path type"}},
    {"cls":"IfcWall","name":"Nothing","body":{"kind":"mesh","positions":[0,0,0],"indices":[0,1]}},
    {"cls":"IfcWall","name":"No body"}
  ],
  masses: [
    {"id":"m1","name":"Block A","pts":[{"x":0,"y":0},{"x":20,"y":0},{"x":20,"y":10},{"x":0,"y":10}],"floors":3,"floorHeight":3.2,"z0":101.5,"use":"office","base":"low","ground":"eg","parcel":"pc1"},
    {"name":"Block B (clockwise)","pts":[{"x":30,"y":0},{"x":30,"y":10},{"x":40,"y":10},{"x":40,"y":0}],"floors":2,"floorHeight":3,"z0":100},
    {"id":"m3","name":"Flat","pts":[{"x":0,"y":40},{"x":5,"y":40},{"x":5,"y":45}],"floors":0,"floorHeight":3,"z0":99}
  ],
};
const HAS = [["IfcDistributionSystem", "IfcCivilElementType", "IfcFurnitureType", "IfcBuildingElementProxyType"], [], ["IfcCivilElementType"], ["IfcDistributionSystem"]];
const MASS_ONLY = { fences: [], parcels: [], landscape: [], masses: [{ name: 'only', pts: [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 1, y: 1 }], floors: 1, floorHeight: 3, z0: 0 }] };

const pairs = (o) => Object.entries(o).map(([k, v]) => [k, v === undefined ? null : v]);
const pval = (v) => (v === null || v === undefined ? 'null' : String(v));

function run(m, has) {
  const ev = [];
  let seq = 0;
  const counts = { fences: 0, parcels: 0, landscape: 0, psets: 0, masses: 0 };
  const list = (p) => p.map(String).join(',');
  const T = {};
  for (const kind of ['bool', 'int', 'real', 'text', 'label']) T[kind] = (v) => 'T' + kind + '(' + pval(v) + ')';
  const ctx = {
    model: m, counts, T,
    lx: (x) => x - 1000, ly: (y) => y - 2000, lz: (z) => z - 50,
    o: { x: 1000, y: 2000, z: 50 },
    m2: (a) => a * 0.09290304,
    R: (x) => 'R(' + String(x) + ')',
    E: (t) => 'E(' + t + ')',
    words: (t) => 'W(' + t + ')',
    fin: (v) => Number.isFinite(v),
    w: {
      has: (cls) => { ev.push(['w_has', cls]); return has.includes(cls); },
      ent: (cls, a) => { seq++; ev.push(['w_ent', cls, pairs(a)]); return 'W' + seq; },
      pt: (p) => { ev.push(['w_pt', p]); return 'PT(' + list(p) + ')'; },
      dir: (d) => { ev.push(['w_dir', d]); return 'DIR(' + list(d) + ')'; },
    },
    O3: 'PT(0,0,0)', ax2d0: 'AX2D0', cBody: 'CBODY', cFoot: 'CFOOT', site: 'SITE', siteLP: 'LP:SITE',
    siteKids: { push: (el) => ev.push(['site_kids_push', el]) },
    put: (c, el) => ev.push(['put', c, el]),
    root: (cls, tag, a) => { ev.push(['root', cls, tag, pairs(a)]); return 'R:' + tag; },
    pset: (objs, name, props, tag) => ev.push(['pset', objs, name, props, tag]),
    place: (rel, at) => { ev.push(['place', rel, at]); return 'PL:' + (rel == null ? 'null' : rel) + '|' + (at == null ? 'undefined' : at); },
    element: (s) => { ev.push(['element', { cls: s.cls, pre: s.pre, name: s.name, label: s.label, tag: s.tag, rep: s.rep ?? null, at: s.at ?? null, extra: pairs(s.extra || {}) }]); return 'E:' + s.tag; },
    shape: (reps) => { ev.push(['shape', reps.map((r) => ({ context: r[0], ident: r[1], type: r[2], items: r[3] }))]); seq++; return 'S' + seq; },
    tess: (t) => { ev.push(['tess', t.pos, t.idx, t.closed]); seq++; return ['Tessellated', 'TS' + seq]; },
  };
  writeIfcSite(ctx);
  return { has, events: ev, counts };
}

const runs = HAS.map((h, i) => run(i === 3 ? MASS_ONLY : model, h));
console.log(JSON.stringify({ model, runs }));

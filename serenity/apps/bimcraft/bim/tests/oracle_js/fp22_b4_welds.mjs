// Node oracle for ifc-welds.js (BimCraft 0.17.0). Writes data/fp22_b4_welds_oracle.json (it carries the small IFC file the cases read):
//   node tests/oracle_js/fp22_b4_welds.mjs tests/data <bimcraft-0.17.0 release folder>
// The IFC API is the release's own; only the model's coordination matrix is a stand-in (a stored matrix), as the Rust function takes it as an argument.
import path from 'node:path'; import { pathToFileURL } from 'node:url';
import { run, save, APP } from '../fp22_b2_lib.mjs';
import { impPatched } from './fp22_b4_lib.mjs';
const W = await impPatched('ifc-welds.js', ['weldTest', 'statedSize', 'linesOf', 'rod']);
const { IfcAPI } = await import(pathToFileURL(path.join(APP, 'ifc/api.js')).href);
// ---- a small IFC file with welds
const L = []; let n = 0;
const E = (s) => { n++; L.push(`#${n}=${s};`); return n; };
const f = (x) => (Number.isInteger(x) ? x + '.' : String(x));
const pt = (p) => E(`IFCCARTESIANPOINT((${p.map(f).join(',')}))`);
const dir = (p) => E(`IFCDIRECTION((${p.map(f).join(',')}))`);
const ax = (o, z = [0, 0, 1], x = [1, 0, 0]) => E(`IFCAXIS2PLACEMENT3D(#${pt(o)},#${dir(z)},#${dir(x)})`);
const guid = (() => { let k = 0; const A = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$'; return () => { k++; let s = ''; for (let i = 0; i < 22; i++) s += A[(k * 7 + i * 13) % 64]; return s; }; })();
const q = (s) => (s === null ? '$' : `'${s}'`);
const proj = E(`IFCPROJECT('${guid()}',$,'P',$,$,$,$,(#${n + 8}),#${n + 2})`); // contexts and units come next
const siu = E('IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)');
const ua = E(`IFCUNITASSIGNMENT((#${siu}))`);
const wcs = ax([0, 0, 0]);
const ctx = E(`IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#${wcs},$)`);
L[0] = `#1=IFCPROJECT('${guid()}',$,'P',$,$,$,$,(#${ctx}),#${ua});`;
const poly = (pts) => E(`IFCPOLYLINE((${pts.map((p) => '#' + pt(p)).join(',')}))`);
const shape = (items, type = 'Curve3D') => E(`IFCPRODUCTDEFINITIONSHAPE($,$,(#${E(`IFCSHAPEREPRESENTATION(#${ctx},'Axis','${type}',(${items.map((i) => '#' + i).join(',')}))`)}))`);
const place = (o, z, x) => E(`IFCLOCALPLACEMENT($,#${ax(o, z, x)})`);
const fastener = (name, o) => {
  const id = E(`IFCFASTENER('${guid()}',$,${q(o.name ?? name)},${q(o.desc ?? null)},${q(o.objType ?? null)},${o.place === null ? '$' : '#' + (o.place ?? place([0, 0, 0]))},${o.shape ? '#' + o.shape : '$'},$,${o.pt ?? '.NOTDEFINED.'})`);
  return id;
};
const pset = (name, props) => {
  const ps = props.map(([nm, v]) => E(`IFCPROPERTYSINGLEVALUE('${nm}',$,IFCLENGTHMEASURE(${f(v)}),$)`));
  return E(`IFCPROPERTYSET('${guid()}',$,${q(name)},$,(${ps.map((p) => '#' + p).join(',')}))`);
};
const defines = (ps, ids) => E(`IFCRELDEFINESBYPROPERTIES('${guid()}',$,$,$,(${ids.map((i) => '#' + i).join(',')}),#${ps})`);
const ids = {};
ids.w1 = fastener('w1', { pt: '.WELD.', place: place([1000, 2000, 500]), shape: shape([poly([[0, 0, 0], [1000, 0, 0], [1000, 500, 0]])]) });
ids.w2 = fastener('Fillet weld', { place: place([0, 0, 0], [0, 0, 1], [0, 1, 0]), shape: shape([poly([[0, 0, 0], [0, 800, 0]])]) });
ids.w3 = fastener('w3', { objType: 'Butt WELD', place: place([5000, 0, 0]), shape: shape([poly([[0, 0, 0], [0, 0, 300]])]) });
ids.w4 = fastener('typed', { shape: shape([poly([[0, 0, 0], [200, 0, 0]])]), place: place([0, 1000, 0]) });
const wtype = E(`IFCMECHANICALFASTENERTYPE('${guid()}',$,'weld type',$,$,$,$,$,$,.WELD.,$,$)`);
const namedType = E(`IFCMECHANICALFASTENERTYPE('${guid()}',$,'Rework Weld bead',$,$,$,$,$,$,.NOTDEFINED.,$,$)`);
E(`IFCRELDEFINESBYTYPE('${guid()}',$,$,$,(#${ids.w4}),#${wtype})`);
ids.w5 = fastener('w5', { shape: shape([poly([[0, 0, 0], [200, 0, 0]])]), place: place([0, 2000, 0]) });
E(`IFCRELDEFINESBYTYPE('${guid()}',$,$,$,(#${ids.w5}),#${namedType})`);
ids.glue = fastener('weld?', { pt: '.GLUE.', shape: shape([poly([[0, 0, 0], [100, 0, 0]])]) });
ids.mortar = fastener('Weld', { pt: '.MORTAR.', shape: shape([poly([[0, 0, 0], [100, 0, 0]])]) });
ids.plain = fastener('bolt', { shape: shape([poly([[0, 0, 0], [100, 0, 0]])]) });
ids.words = fastener('Swelded', { shape: shape([poly([[0, 0, 0], [100, 0, 0]])]) });
ids.desc = fastener('x', { desc: 'a weld_ b', shape: shape([poly([[0, 0, 0], [100, 0, 0]])]) });
ids.word2 = fastener('x', { desc: 'seam-weld', shape: shape([poly([[0, 0, 0], [100, 0, 0]])]) });
ids.noShape = fastener('weld', { shape: null, place: place([0, 0, 0]) });
ids.noPlace = fastener('weld', { place: null, shape: shape([poly([[0, 0, 0], [100, 100, 0]])]) });
ids.degenerate = fastener('weld', { shape: shape([poly([[5, 5, 5], [5, 5, 5], [5, 5, 5.000001]])]) });
ids.vertical = fastener('weld', { place: place([100, 100, 0]), shape: shape([poly([[0, 0, 0], [0, 0, 1000]])]) });
ids.longDiag = fastener('weld', { shape: shape([poly([[0, 0, 0], [3000, 4000, 12000]])]) });
ids.yline = fastener('weld', { shape: shape([poly([[0, 0, 0], [0, 950, 0.5]])]) });
const circ = E(`IFCCIRCLE(#${ax([0, 0, 0])},300.)`);
const trimmed = E(`IFCTRIMMEDCURVE(#${circ},(IFCPARAMETERVALUE(0.)),(IFCPARAMETERVALUE(1.5)),.T.,.PARAMETER.)`);
ids.trim = fastener('weld', { shape: shape([trimmed]) });
const cs = E(`IFCGEOMETRICCURVESET((#${poly([[0, 0, 0], [100, 0, 0]])},#${poly([[0, 100, 0], [100, 100, 0], [100, 200, 0]])}))`);
ids.curveSet = fastener('weld', { place: place([0, 5000, 0]), shape: shape([cs]) });
const mrep = E(`IFCSHAPEREPRESENTATION(#${ctx},'Axis','Curve3D',(#${poly([[0, 0, 0], [400, 0, 0]])}))`);
const msrc = E(`IFCREPRESENTATIONMAP(#${ax([10, 20, 30])},#${mrep})`);
const mtarget = E(`IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#${pt([100, 100, 100])},2.,$,$,$)`);
const mapped = E(`IFCMAPPEDITEM(#${msrc},#${mtarget})`);
ids.mapped = fastener('weld', { place: place([7000, 0, 0], [0, 0, 1], [0.6, 0.8, 0]), shape: shape([mapped]) });
ids.nested = fastener('weld', { shape: shape([E(`IFCGEOMETRICSET((#${poly([[0, 0, 0], [50, 0, 0]])}))`)]) });
ids.solidOnly = fastener('weld', { shape: shape([E(`IFCEXTRUDEDAREASOLID(#${E(`IFCRECTANGLEPROFILEDEF(.AREA.,$,$,100.,100.)`)},#${ax([0, 0, 0])},#${dir([0, 0, 1])},500.)`)], 'SweptSolid') });
// stated sizes
const wp = pset('Weld Properties', [['Size above line', 6], ['Size below line', 8], ['Length', 500]]);
const fw = pset('Pset_FastenerWeld', [['Z', 4], ['a', 3], ['S', 5], ['Other', 99]]);
const wp2 = pset('weld properties', [['SIZE ABOVE LINE', 12]]);
const other = pset('Other Set', [['Size above line', 50]]);
const big = pset('Pset_FastenerWeld', [['Z', 80]]);
ids.sized = fastener('weld', { pt: '.WELD.', place: place([0, 0, 3000]), shape: shape([poly([[0, 0, 0], [500, 0, 0]])]) });
defines(wp, [ids.sized]); defines(fw, [ids.sized]);
ids.sized2 = fastener('weld', { pt: '.WELD.', place: place([0, 0, 3500]), shape: shape([poly([[0, 0, 0], [500, 0, 0]])]) });
defines(wp2, [ids.sized2, ids.w1]); defines(other, [ids.sized2]);
ids.sizedBig = fastener('weld', { pt: '.WELD.', place: place([0, 0, 4000]), shape: shape([poly([[0, 0, 0], [500, 0, 0]])]) });
defines(big, [ids.sizedBig]);
// not a fastener, and a joined pair
const wall1 = E(`IFCBUILDINGELEMENTPROXY('${guid()}',$,'weld wall',$,$,$,$,$,$)`);
const beam1 = E(`IFCBEAM('${guid()}',$,'B1',$,$,$,$,$,.BEAM.)`);
const beam2 = E(`IFCBEAM('${guid()}',$,'B2',$,$,$,$,$,.BEAM.)`);
E(`IFCRELCONNECTSWITHREALIZINGELEMENTS('${guid()}',$,$,$,$,#${beam1},#${beam2},(#${ids.w1},#${ids.w2}),$)`);
E(`IFCRELCONNECTSWITHREALIZINGELEMENTS('${guid()}',$,$,$,$,#${beam2},#${beam1},(#${ids.w1}),$)`);
E(`IFCRELCONNECTSWITHREALIZINGELEMENTS('${guid()}',$,$,$,$,#${beam1},$,(#${ids.w3}),$)`);
ids.beam1 = beam1; ids.beam2 = beam2; ids.proxy = wall1;
const ifc = `ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [ReferenceView]'),'2;1');\nFILE_NAME('w.ifc','2025-01-01T00:00:00',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n${L.join('\n')}\nENDSEC;\nEND-ISO-10303-21;\n`;
const api = new IfcAPI();
const mid = api.OpenModel(new TextEncoder().encode(ifc));
if (mid < 0) throw new Error('the IFC file did not open');
let C = null;
const fake = { file: (m) => api.file(m), geometry: (m) => api.geometry(m), toYupMetres: (m, x) => api.toYupMetres(m, x), SetCoordinationMatrix: (m, c) => { C = [...c]; }, GetCoordinationMatrix: () => (C ? [...C] : [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]) };
const g = api.geometry(mid).g;
const idList = Object.entries(ids);
// ---- plain functions
for (const s of [0, -1, 0.001, 0.003, 0.004, 0.0039, 0.004000001, 0.0333, 0.0334, 0.04, 0.1, 5, 1e-9, NaN, Infinity].map((x) => (Number.isNaN(x) ? 'NaN' : x === Infinity ? 'Infinity' : x))) run('markerRadius', [s], (x) => W.markerRadius(x === 'NaN' ? NaN : x === 'Infinity' ? Infinity : x));
const rods = [[[0, 0, 0], [1, 0, 0], 0.01], [[0, 0, 0], [0, 1, 0], 0.01], [[0, 0, 0], [0, 0, 1], 0.025], [[1, 2, 3], [4, 6, 8], 0.003], [[0, 0, 0], [0.000001, 0, 0], 0.01], [[0, 0, 0], [0.00002, 0, 0], 0.01], [[0, 0, 0], [0.3, 0.95, 0.1], 0.004], [[0, 0, 0], [0.1, -0.99, 0.2], 0.004], [[5, 5, 5], [5, 5, 5], 0.004], [[0, 0, 0], [0, -3, 0], 0.01], [[0, 0, 0], [-1, 0, -1], 0.01], [[0, 0, 0], [0, 0.9, 0.0001], 0.004]];
for (const [i] of rods.entries()) run('rod', [i], (k) => { const b = { pos: [], nrm: [], idx: [] }; W.rod(b, rods[k][0], rods[k][1], rods[k][2], 5); return { pos: Array.from(Float32Array.from(b.pos)), nrm: Array.from(Float32Array.from(b.nrm)), idx: b.idx }; });
run('rod', ['two'], () => { const b = { pos: [], nrm: [], idx: [] }; W.rod(b, [0, 0, 0], [1, 0, 0], 0.01, 1); W.rod(b, [1, 0, 0], [1, 1, 0], 0.01, 1); return { pos: Array.from(Float32Array.from(b.pos)), idx: b.idx }; });
// ---- the model's functions
for (const [name, id] of idList) {
  run('weldTest', [name], () => W.weldTest(g, id));
  run('isWeld', [name], () => W.isWeld(api, mid, id));
  run('weldJoins', [name], () => W.weldJoins(api, mid, id));
  run('statedSize', [name], () => W.statedSize(g, id, new Map()));
  run('linesOf', [name], () => W.linesOf(g, id).map((l) => ({ pts: l.pts, m: l.m })));
}
// ---- the markers
const sig = (r) => ({ ids: r.ids, noLine: r.noLine, batches: r.batches.map((b) => ({ storey: b.storey, space: b.space, marker: b.marker, color: b.color, positions: Array.from(b.positions), normals: Array.from(b.normals), indices: Array.from(b.indices), triIds: Array.from(b.triIds), elems: Object.fromEntries(Object.entries(b.elems).map(([k, v]) => [k, Array.from(v)])), lines: Object.fromEntries(Object.entries(b.lines).map(([k, v]) => [k, Array.from(v)])) })) });
const opts = [
  { name: 'plain', o: {}, C: null }, { name: 'recentre', o: { recentre: true }, C: null }, { name: 'coord', o: {}, C: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, -3, 4, -5, 1] },
  { name: 'storeys', o: { storeyOf: [[ids.w1, 3], [ids.w2, 3], [ids.w3, 5], [ids.trim, 0], [ids.sized, 5]] }, C: null }, { name: 'all', o: { keyBase: 7, recentre: true, drawn: [ids.w1], storeyOf: [[ids.w2, 1], [ids.trim, 2]] }, C: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 9, 9, 9, 1] },
];
for (const [i, c] of opts.entries()) {
  run('weldMarkers', [i], async () => 0);
}
import { cases } from '../fp22_b2_lib.mjs';
const mk = (c) => ({ keyBase: c.o.keyBase ?? 0, drawn: new Set(c.o.drawn ?? []), storeyOf: new Map(c.o.storeyOf ?? []), recentre: c.o.recentre ?? false });
const wm = cases.filter((x) => x.fn === 'weldMarkers');
for (const [i, c] of opts.entries()) {
  C = c.C;
  let out;
  try { const r = await W.weldMarkers(fake, mid, mk(c)); out = { ok: JSON.parse(JSON.stringify({ ...sig(r), set: C })) }; } catch (e) { out = { throws: String(e.message) }; }
  wm[i].out = out;
}
// a file with no fasteners at all is the one the Rust test builds from the same text with the welds removed: the JavaScript answer is { batches: [], ids: [], noLine: [] }
save('fp22_b4_welds_oracle.json', { ifc, ids, opts });

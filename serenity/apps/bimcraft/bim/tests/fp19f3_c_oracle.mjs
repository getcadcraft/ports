// The Node oracle for readElements of carbon-calc.js (BimCraft 0.17.0): the 0.17 additions (projection elements skipped, cutting solids' volume,
// the cost recipe of a size, exact volume of round profiles) and the existing traversal, on one IFC model made here (a new building and the extra
// elements below). The model text is written to tests/data/fp19f3_c_model.ifc: the Rust test opens that very text.
//   node tests/fp19f3_c_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3]), APP = path.join(REL, 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
(await imp('i18n.js')).init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const N = await imp('new-model.js'), WebIFC = await imp('ifc/api.js'), { IfcModel } = await imp('ifc-model.js'), { IfcEditor } = await imp('ifc-edit.js'), { ModelWriter } = await imp('model-write.js'), CC = await imp('carbon-calc.js');
const base = N.newBuilding({ name: 'Cost', levels: N.stackLevels(1, 3000, () => 'Level 1'), fileName: 'c.ifc', now: new Date('2026-12-17T12:00:00Z') });
let n = 100; const L = []; const E = (s) => { L.push(`#${++n}=${s};`); return n; };
const STOREY = 26, BODY = 15, G = () => 'g' + n;
const dirZ = E('IFCDIRECTION((0.,0.,1.))'), dirX = E('IFCDIRECTION((1.,0.,0.))'), org = E('IFCCARTESIANPOINT((0.,0.,0.))'), ax0 = E(`IFCAXIS2PLACEMENT3D(#${org},$,$)`);
let guidN = 0; const guid = () => { const a = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$'; let s = ''; let k = ++guidN * 7919 + 13; for (let i = 0; i < 22; i++) { s += a[k % 64]; k = Math.floor(k / 3) + i * 17 + guidN; } return s; };
const place = (x) => { const p = E(`IFCCARTESIANPOINT((${x}.,0.,0.))`), a = E(`IFCAXIS2PLACEMENT3D(#${p},$,$)`); return E(`IFCLOCALPLACEMENT(#25,#${a})`); };
const shape = (items, type = 'SweptSolid') => { const r = E(`IFCSHAPEREPRESENTATION(#${BODY},'Body','${type}',(${items.map((i) => '#' + i).join(',')}))`); return E(`IFCPRODUCTDEFINITIONSHAPE($,$,(#${r}))`); };
const extrude = (profile, depth, dir = dirZ) => E(`IFCEXTRUDEDAREASOLID(#${profile},#${ax0},#${dir},${depth}.)`);
const rect = (w, h) => E(`IFCRECTANGLEPROFILEDEF(.AREA.,$,#${E(`IFCAXIS2PLACEMENT2D(#${E('IFCCARTESIANPOINT((0.,0.))')},$)`)},${w}.,${h}.)`);
const circle = (r) => E(`IFCCIRCLEPROFILEDEF(.AREA.,$,#${E(`IFCAXIS2PLACEMENT2D(#${E('IFCCARTESIANPOINT((0.,0.))')},$)`)},${r}.)`);
const el = (cls, name, pl, rep, extra = '') => E(`${cls}('${guid()}',#5,'${name}',$,$,#${pl},${rep ? '#' + rep : '$'},$${extra})`);
const NUM = (v) => (Number.isInteger(v) ? v + '.' : String(v));
const els = [], mats = new Map();
const mat = (name) => { if (!mats.has(name)) mats.set(name, E(`IFCMATERIAL('${name}',$,$)`)); return mats.get(name); };
const assoc = (ids, m) => E(`IFCRELASSOCIATESMATERIAL('${guid()}',#5,$,$,(${ids.map((i) => '#' + i).join(',')}),#${m})`);
const qty = (id, rows) => { const q = rows.map(([t, name, v]) => E(`IFCQUANTITY${t}('${name}',$,$,${NUM(v)},$)`)); const s = E(`IFCELEMENTQUANTITY('${guid()}',#5,'Qto',$,$,(${q.map((i) => '#' + i).join(',')}))`); E(`IFCRELDEFINESBYPROPERTIES('${guid()}',#5,$,$,(#${id}),#${s})`); };
const pset = (id, name, props) => { const q = props.map(([k, ty, v]) => E(`IFCPROPERTYSINGLEVALUE('${k}',$,${ty}(${v}),$)`)); const s = E(`IFCPROPERTYSET('${guid()}',#5,'${name}',$,(${q.map((i) => '#' + i).join(',')}))`); E(`IFCRELDEFINESBYPROPERTIES('${guid()}',#5,$,$,(#${id}),#${s})`); return s; };
// A: a round column (exact volume), one material
const A = el('IFCCOLUMN', 'Round column', place(0), shape([extrude(circle(150), 3000)]), ',.COLUMN.'); els.push(A); assoc([A], mat('Concrete'));
// B: a hollow round beam, a two-layer set by thickness
const hol = E(`IFCCIRCLEHOLLOWPROFILEDEF(.AREA.,$,#${E(`IFCAXIS2PLACEMENT2D(#${E('IFCCARTESIANPOINT((0.,0.))')},$)`)},100.,10.)`);
const B = el('IFCBEAM', 'Tube', place(1000), shape([extrude(hol, 2000)]), ',.BEAM.'); els.push(B);
const l1 = E(`IFCMATERIALLAYER(#${mat('Steel')},10.,$,$,$,$,$)`), l2 = E(`IFCMATERIALLAYER(#${mat('Paint')},30.,$,$,$,$,$)`), ls = E(`IFCMATERIALLAYERSET((#${l1},#${l2}),$,$)`); assoc([B], ls);
// C: a wall with a quantity volume and two cutting solids (one in a layer, one in none)
const C = el('IFCWALL', 'Wall', place(2000), shape([extrude(rect(2000, 200), 2500)]), ',.NOTDEFINED.'); els.push(C);
qty(C, [['VOLUME', 'NetVolume', 2], ['AREA', 'NetSideArea', 10], ['LENGTH', 'Length', 4]]);
const wl1 = E(`IFCMATERIALLAYER(#${mat('Brick')},100.,$,$,$,$,$)`), wl2 = E(`IFCMATERIALLAYER(#${mat('Insulation')},50.,$,$,$,$,$)`), wls = E(`IFCMATERIALLAYERSET((#${wl1},#${wl2}),$,$)`); assoc([C], wls);
const cut1 = E(`IFCPROJECTIONELEMENT('${guid()}',#5,'Cutter 1',$,$,#${place(2000)},$,$,.NOTDEFINED.)`); pset(cut1, 'CadCraft_CutterOpening', [['Volume', 'IFCREAL', '0.3'], ['Material', 'IFCLABEL', "'Brick'"]]);
const cut2 = E(`IFCPROJECTIONELEMENT('${guid()}',#5,'Cutter 2',$,$,#${place(2000)},$,$,.NOTDEFINED.)`); pset(cut2, 'CadCraft_CutterOpening', [['Volume', 'IFCREAL', '0.1'], ['Material', 'IFCLABEL', "'Mortar'"]]);
const cut3 = E(`IFCPROJECTIONELEMENT('${guid()}',#5,'Cutter 3',$,$,#${place(2000)},$,$,.NOTDEFINED.)`); pset(cut3, 'CadCraft_CutterOpening', [['Volume', 'IFCREAL', '-1.'], ['Material', 'IFCLABEL', "'x'"]]);
for (const c of [cut1, cut2, cut3]) E(`IFCRELPROJECTSELEMENT('${guid()}',#5,$,$,#${C},#${c})`);
// D: a proxy of a type with a cost recipe and a material on the type only; its volume from the mesh
const recipe = JSON.stringify({ format: 'cadcraft-family-recipe', lines: [{ row: { article: 'A-1', text: 'Panel' }, amount: 2, per: 'each' }, { row: { text: 'Glue' }, amount: 0.5, per: 'quantity' }] }).replace(/'/g, "''");
const rp = E(`IFCPROPERTYSINGLEVALUE('Recipe',$,IFCTEXT('${recipe}'),$)`), rps = E(`IFCPROPERTYSET('${guid()}',#5,'CadCraft_CostRecipe',$,(#${rp}))`);
const T = E(`IFCBUILDINGELEMENTPROXYTYPE('${guid()}',#5,'Size 1',$,$,(#${rps}),$,$,$,.NOTDEFINED.)`); assoc([T], mat('Oak'));
const D = el('IFCBUILDINGELEMENTPROXY', 'Table', place(3000), shape([extrude(rect(1000, 500), 200)]), ',.NOTDEFINED.'); els.push(D);
E(`IFCRELDEFINESBYTYPE('${guid()}',#5,$,$,(#${D}),#${T})`);
// D2: the same size again, a recipe over the length limit on another type, and a type with a bad recipe
const T2 = E(`IFCBUILDINGELEMENTPROXYTYPE('${guid()}',#5,'Size 2',$,$,(#${E(`IFCPROPERTYSET('${guid()}',#5,'CadCraft_CostRecipe',$,(#${E(`IFCPROPERTYSINGLEVALUE('Recipe',$,IFCTEXT('{"format":"x"}'),$)`)}))`)}),$,$,$,.NOTDEFINED.)`);
const D2 = el('IFCBUILDINGELEMENTPROXY', 'Table 2', place(3500), shape([extrude(rect(800, 400), 100)]), ',.NOTDEFINED.'); els.push(D2);
const D3 = el('IFCBUILDINGELEMENTPROXY', 'Table 3', place(3600), shape([extrude(rect(800, 400), 100)]), ',.NOTDEFINED.'); els.push(D3);
E(`IFCRELDEFINESBYTYPE('${guid()}',#5,$,$,(#${D2}),#${T2})`); E(`IFCRELDEFINESBYTYPE('${guid()}',#5,$,$,(#${D3}),#${T})`);
// F: an assembly of two parts (the parent is counted through its parts); a part with a Qto volume and a bad material (none)
const F = el('IFCELEMENTASSEMBLY', 'Assembly', place(4000), null, ',.NOTDEFINED.,.NOTDEFINED.'), F1 = el('IFCPLATE', 'Plate', place(4000), shape([extrude(rect(300, 300), 20)]), ',.NOTDEFINED.'), F2 = el('IFCMEMBER', 'Member', place(4100), shape([extrude(circle(25), 1000)]), ',.NOTDEFINED.');
els.push(F, F1, F2); E(`IFCRELAGGREGATES('${guid()}',#5,$,$,#${F},(#${F1},#${F2}))`); assoc([F1], mat('Timber'));
const F3 = el('IFCELEMENTASSEMBLY', 'Assembly with volume', place(4200), null, ',.NOTDEFINED.,.NOTDEFINED.'), F4 = el('IFCPLATE', 'Child', place(4200), shape([extrude(rect(100, 100), 10)]), ',.NOTDEFINED.'); els.push(F3, F4); E(`IFCRELAGGREGATES('${guid()}',#5,$,$,#${F3},(#${F4}))`); qty(F3, [['VOLUME', 'GrossVolume', 0.5]]);
// G: a factor id on the element, an element without a shape (qsource none), a space and an opening (skipped)
const Gx = el('IFCFURNISHINGELEMENT', 'Chair', place(5000), null, ''); els.push(Gx); pset(Gx, 'CadCraft_Carbon', [['FactorId', 'IFCLABEL', "'steel-1'"]]);
const Sp = E(`IFCSPACE('${guid()}',#5,'Room',$,$,#${place(5100)},$,$,.ELEMENT.,.INTERNAL.,$)`);
const OP = E(`IFCOPENINGELEMENT('${guid()}',#5,'Hole',$,$,#${place(5200)},$,$,.OPENING.)`); els.push(OP);
// H: a round hole in a rectangle (exact), a mapped round column, a cylinder, an extrusion with a slanted direction, a scaled mapping, an element with an opening (mesh)
const poly = (pts) => E(`IFCPOLYLINE((${pts.map((p) => '#' + E(`IFCCARTESIANPOINT((${p[0]}.,${p[1]}.))`)).join(',')}))`);
const outer = poly([[0, 0], [400, 0], [400, 400], [0, 400], [0, 0]]), circ = E(`IFCCIRCLE(#${E(`IFCAXIS2PLACEMENT2D(#${E('IFCCARTESIANPOINT((200.,200.))')},$)`)},80.)`);
const H = el('IFCSLAB', 'Slab with round hole', place(6000), shape([extrude(E(`IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,#${outer},(#${circ}))`), 300)]), ',.FLOOR.'); els.push(H);
const rmap = E(`IFCREPRESENTATIONMAP(#${ax0},#${E(`IFCSHAPEREPRESENTATION(#${BODY},'Body','SweptSolid',(#${extrude(circle(60), 800)}))`)})`);
const mop = E(`IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#${E('IFCCARTESIANPOINT((100.,0.,0.))')},2.,$)`);
const K = el('IFCCOLUMN', 'Mapped column', place(7000), shape([E(`IFCMAPPEDITEM(#${rmap},#${mop})`)], 'MappedRepresentation'), ',.COLUMN.'); els.push(K);
const cyl = E(`IFCRIGHTCIRCULARCYLINDER(#${ax0},500.,70.)`);
const Y = el('IFCBUILDINGELEMENTPROXY', 'Cylinder', place(8000), shape([cyl], 'CSG'), ',.NOTDEFINED.'); els.push(Y);
const slant = E('IFCDIRECTION((0.,0.70710678118654757,0.70710678118654757))');
const S = el('IFCBUILDINGELEMENTPROXY', 'Slanted', place(9000), shape([extrude(circle(50), 1000, slant)]), ',.NOTDEFINED.'); els.push(S);
const Z = el('IFCBUILDINGELEMENTPROXY', 'With opening', place(10000), shape([extrude(circle(100), 1000)]), ',.NOTDEFINED.'); els.push(Z);
const opn = E(`IFCOPENINGELEMENT('${guid()}',#5,'Op',$,$,#${place(10000)},$,$,.OPENING.)`); E(`IFCRELVOIDSELEMENT('${guid()}',#5,$,$,#${Z},#${opn})`);
const R = el('IFCBEAM', 'Rect beam', place(11000), shape([extrude(rect(200, 300), 4000)]), ',.BEAM.'); els.push(R); qty(R, [['LENGTH', 'Length', 4]]);
E(`IFCRELCONTAINEDINSPATIALSTRUCTURE('${guid()}',#5,$,$,(${[...els, Gx, Sp, OP].filter((v, i, a) => a.indexOf(v) === i).map((i) => '#' + i).join(',')}),#${STOREY})`);
const text = base.replace('ENDSEC;\nEND-ISO-10303-21;', () => L.join('\n') + '\nENDSEC;\nEND-ISO-10303-21;');
fs.mkdirSync(process.argv[2], { recursive: true });
fs.writeFileSync(path.join(process.argv[2], 'fp19f3_c_model.ifc'), text);
const log = console.log; console.log = () => {}; console.warn = () => {};
const eng = await IfcModel.create(WebIFC, null); await eng.load(new TextEncoder().encode(text)); console.log = log;
const ed = new IfcEditor(WebIFC, eng); const w = new ModelWriter(WebIFC, ed.api, ed.mid);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const out = { geometry: clean(CC.readElements(w, { geometry: true })), plain: clean(CC.readElements(w, { geometry: false })) };
fs.writeFileSync(path.join(process.argv[2], 'fp19f3_c_oracle.json'), JSON.stringify({ generator: 'fp19f3_c_oracle.mjs', ...out }));
console.log('items', out.geometry.length, out.plain.length, text.length);

// The Node oracle for niche-recess.js (MW.46, BimCraft 0.17.0): recesses another program wrote, read as niches. Opening elements are
// added to the adopt fixture as STEP text (a recess of W-A, 200 thick, 6000 long, 3000 high, its placement at the origin turned along +X).
// Writes <out-dir>/niche_recess_oracle.json.
//   node tests/niche_recess_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet, R, apply, END } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const N = await B.imp('niche-recess.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const base = B.fixtures.adoptFixture();
const wallLine = /#(\d+)=IFCWALL\('[^']*',#(\d+),'W-A',\$,\$,#(\d+),#(\d+)/.exec(base);
const wallPl = Number(wallLine[3]), oh = Number(wallLine[2]);
let next = 1000; const L = [];
const add = (s) => { L.push(`#${next}=${s};`); return `#${next++}`; };
const pt = (...c) => add(`IFCCARTESIANPOINT((${c.map((v) => (Number.isInteger(v) ? v + '.' : v)).join(',')}))`);
const dir = (...c) => add(`IFCDIRECTION((${c.map((v) => (Number.isInteger(v) ? v + '.' : v)).join(',')}))`);
const num = (v) => (Number.isInteger(v) ? v + '.' : String(v));
const ax3 = (o, z, x) => add(`IFCAXIS2PLACEMENT3D(${pt(...o)},${z ? dir(...z) : '$'},${x ? dir(...x) : '$'})`);
const ax2 = (o, x) => add(`IFCAXIS2PLACEMENT2D(${pt(o[0], o[1])},${x ? dir(x[0], x[1]) : '$'})`);
const rect = (xd, yd, o, x) => add(`IFCRECTANGLEPROFILEDEF(.AREA.,$,${o ? ax2(o, x) : '$'},${num(xd)},${num(yd)})`);
const poly = (pts) => add(`IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,${add(`IFCPOLYLINE((${[...pts, pts[0]].map((p) => pt(p[0], p[1])).join(',')}))`)})`);
const pcurve = (pts, segs) => add(`IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,${add(`IFCINDEXEDPOLYCURVE(${add(`IFCCARTESIANPOINTLIST2D((${pts.map((p) => `(${num(p[0])},${num(p[1])})`).join(',')}))`)},(${segs}),$)`)})`);
// the box 1000..1600 x 400..1400 (z), from the face y = 100 inward 50: profile in x/z, pushed along -y
const face = (profile, loc, depth, z = [0, -1, 0], x = [1, 0, 0], dirE = null) => add(`IFCEXTRUDEDAREASOLID(${profile},${ax3(loc, z, x)},${dirE ? dir(...dirE) : dir(0, 0, 1)},${num(depth)})`);
const rep = (items, ident = 'Body', ty = 'SweptSolid') => add(`IFCSHAPEREPRESENTATION($,'${ident}','${ty}',(${items.join(',')}))`);
const pds = (reps) => add(`IFCPRODUCTDEFINITIONSHAPE($,$,(${reps.join(',')}))`);
let g = 0;
const opening = (name, { pred = '.RECESS.', otype = '$', place = null, shape = null }) => {
  const pl = place === 'none' ? '$' : place ?? add(`IFCLOCALPLACEMENT(#${wallPl},${ax3([0, 0, 0])})`);
  return add(`IFCOPENINGELEMENT('0NicheFix${String(++g).padStart(13, '0')}',#${oh},'${name}',$,${otype},${pl},${shape ?? '$'},$,${pred})`);
};
const cases = [];
const c = (name, o, extra = {}) => { const id = opening(name, o); cases.push({ name, id: Number(id.slice(1)), ...extra }); };
const std = () => pds([rep([face(rect(600, 1000), [1300, 100, 900], 50)])]);
c('left face', { shape: std() });
c('right face', { shape: pds([rep([face(rect(600, 1000), [1300, -100, 900], 50, [0, 1, 0], [1, 0, 0])])]) });
c('through', { shape: pds([rep([face(rect(600, 1000), [1300, 100, 900], 200)])]) });
c('buried', { shape: pds([rep([face(rect(600, 1000), [1300, 20, 900], 50)])]) });
c('too deep (whole wall less 0.2)', { shape: pds([rep([face(rect(600, 1000), [1300, 100, 900], 199.8)])]) });
c('tiny depth', { shape: pds([rep([face(rect(600, 1000), [1300, 100, 900], 0.3)])]) });
c('outside length', { shape: pds([rep([face(rect(600, 1000), [6200, 100, 900], 50)])]) });
c('too tall', { shape: pds([rep([face(rect(600, 1000), [1300, 100, 2900], 50)])]) });
c('below floor', { shape: pds([rep([face(rect(600, 1000), [1300, 100, 300], 50)])]) });
c('turned 10 degrees', { shape: pds([rep([face(rect(600, 1000), [1300, 100, 900], 50, [0, -1, 0], [Math.cos(0.17), 0, Math.sin(0.17)])])]) });
c('sheared direction', { shape: pds([rep([face(rect(600, 1000), [1300, 100, 900], 50, [0, -1, 0], [1, 0, 0], [0.3, 0, 1])])]) });
c('profile offset + turned 90', { shape: pds([rep([face(rect(1000, 600, [20, 30], [0, 1]), [1300, 100, 900], 50)])]) });
c('polyline rectangle', { shape: pds([rep([face(poly([[-300, -500], [300, -500], [300, 500], [-300, 500]]), [1300, 100, 900], 50)])]) });
c('polyline 5 points', { shape: pds([rep([face(poly([[-300, -500], [300, -500], [300, 500], [0, 700], [-300, 500]]), [1300, 100, 900], 50)])]) });
c('polyline triangle', { shape: pds([rep([face(poly([[-300, -500], [300, -500], [0, 500]]), [1300, 100, 900], 50)])]) });
c('polycurve lines', { shape: pds([rep([face(pcurve([[-300, -500], [300, -500], [300, 500], [-300, 500]], 'IFCLINEINDEX((1,2)),IFCLINEINDEX((2,3)),IFCLINEINDEX((3,4)),IFCLINEINDEX((4,1))'), [1300, 100, 900], 50)])]) });
c('polycurve no segments', { shape: pds([rep([face(pcurve([[-300, -500], [300, -500], [300, 500], [-300, 500]], ''), [1300, 100, 900], 50)])]) });
c('polycurve arc', { shape: pds([rep([face(pcurve([[-300, -500], [300, -500], [300, 500], [-300, 500]], 'IFCLINEINDEX((1,2)),IFCARCINDEX((2,3,4)),IFCLINEINDEX((4,1))'), [1300, 100, 900], 50)])]) });
c('polycurve bad index', { shape: pds([rep([face(pcurve([[-300, -500], [300, -500], [300, 500], [-300, 500]], 'IFCLINEINDEX((1,2)),IFCLINEINDEX((2,9)),IFCLINEINDEX((9,1))'), [1300, 100, 900], 50)])]) });
c('two bodies', { shape: pds([rep([face(rect(600, 1000), [1300, 100, 900], 50), face(rect(100, 100), [100, 100, 100], 10)])]) });
c('two reps (axis + body)', { shape: pds([rep([face(rect(600, 1000), [1300, 100, 900], 50)]), rep([face(rect(10, 10), [0, 0, 0], 1)], 'Axis', 'Curve2D')]) });
c('two bodies reps', { shape: pds([rep([face(rect(600, 1000), [1300, 100, 900], 50)]), rep([face(rect(10, 10), [0, 0, 0], 1)])]) });
c('no body', { shape: pds([rep([face(rect(600, 1000), [1300, 100, 900], 50)], 'Box', 'BoundingBox')]) });
c('not a solid', { shape: pds([rep([add(`IFCPOLYLINE((${pt(0, 0, 0)},${pt(1, 1, 1)}))`)], 'Body', 'Curve3D')]) });
c('circle profile', { shape: pds([rep([face(add(`IFCCIRCLEPROFILEDEF(.AREA.,$,$,300.)`), [1300, 100, 900], 50)])]) });
c('no representation', {});
c('not a recess', { pred: '.OPENING.', shape: std() });
c('notdefined + ObjectType Recess', { pred: '.NOTDEFINED.', otype: "'Recess'", shape: std() });
c('ObjectType RECESS lower', { pred: '$', otype: "'recess'", shape: std() });
c('ObjectType other', { pred: '.USERDEFINED.', otype: "'Niche'", shape: std() });
c('no placement', { place: 'none', shape: std() });
c('placed at 1000', { place: add(`IFCLOCALPLACEMENT(#${wallPl},${ax3([1000, 0, 0])})`), shape: pds([rep([face(rect(600, 1000), [300, 100, 900], 50)])]) });
c('placed turned 180', { place: add(`IFCLOCALPLACEMENT(#${wallPl},${ax3([3000, 0, 0], [0, 0, 1], [-1, 0, 0])})`), shape: pds([rep([face(rect(600, 1000), [1700, -100, 900], 50, [0, 1, 0], [1, 0, 0])])]) });
c('profile no position', { shape: pds([rep([face(rect(600, 1000), [1300, 100, 900], 50)])]) });
c('solid no position', { shape: pds([rep([add(`IFCEXTRUDEDAREASOLID(${rect(600, 1000)},$,${dir(0, 1, 0)},50.)`)])]) });
c('solid frame with null axes', { shape: pds([rep([add(`IFCEXTRUDEDAREASOLID(${rect(600, 1000)},${ax3([1300, 100, 900])},${dir(0, 0, 1)},50.)`)])]) });
c('zero depth', { shape: pds([rep([face(rect(600, 1000), [1300, 100, 900], 0)])]) });
const text = apply(base, [R(END, L.join('\n') + '\n' + END)]);
const ed = await B.load(text);
const wallRows = [{ t: 200, len: 6000, height: 3000, baseOffset: 0, bulge: 0 }, { t: 200, len: 6000, height: 3000, baseOffset: 150, bulge: 0 }, { t: 200, len: 6000, height: 3000, baseOffset: 0, bulge: 0.3 }, { t: 300, len: 6000, height: 3000, baseOffset: 0, bulge: 0 }, { t: 100, len: 1500, height: 1500, baseOffset: -50, bulge: 0 }];
const res = [];
for (const k of cases) for (const [wi, wr] of wallRows.entries()) {
  const wall = { ...wr, lp: wallPl };
  const rec = await B.readOp(`foreignNiche-${k.id}-${wi}`, text, (w) => { const l = w.api.GetLine(w.mid, k.id, false); return { recess: N.isRecess(l), local: N.boxCorners(w, l), niche: N.foreignNiche(w, l, wall) }; }, { id: k.id, wi, wall, case: k.name });
  res.push(rec);
}
// nicheOfBox on its own: boxes in the wall's axes
const boxes = [];
const bx = (x0, x1, y0, y1, z0, z1) => [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
const tryit = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message) }; } };
const list = [bx(1000, 1600, 50, 100, 400, 1400), bx(1000, 1600, -100, -50, 400, 1400), bx(1000, 1600, -100, 100, 400, 1400), bx(1000, 1600, 0.2, 100.4, 400, 1400), bx(1000, 1600, 50, 100.6, 400, 1400), bx(-1, 1600, 50, 100, 400, 1400), bx(1000, 6001, 50, 100, 400, 1400),
  bx(1000, 1600, 50, 100, -0.4, 1400), bx(1000, 1600, 50, 100, 400, 3000.4), bx(1000, 1000.4, 50, 100, 400, 1400), bx(1000, 1600, 50, 100, 400, 400.4), bx(1000, 1600, 99.7, 100, 400, 1400), bx(1000, 1600, 0, 100, 400, 1400), bx(1000, 1600, -99.6, 0, 400, 1400),
  bx(1000, 1600, 50, 100, 400, 1400).map((p, i) => (i === 3 ? [p[0] + 1, p[1], p[2]] : p)), bx(1000, 1600, 50, 100, 400, 1400).slice(0, 7), [...bx(1000, 1600, 50, 100, 400, 1400).slice(0, 7), [1000, 50, 400]], []];
for (const cs of list) for (const wr of wallRows) for (const tol of [undefined, 0.5, 5]) boxes.push({ corners: cs, wall: wr, tol: tol ?? null, out: tryit(() => N.nicheOfBox(cs, wr, tol)) });
fs.writeFileSync(path.join(out, 'niche_recess_oracle.json'), JSON.stringify({ text, wallPl, cases, res, boxes }));
const n = res.filter((r) => r.result?.niche).length;
console.log('bytes', fs.statSync(path.join(out, 'niche_recess_oracle.json')).size, 'reads', res.length, 'niches', n, 'locals', res.filter((r) => r.result?.local).length, 'threw', res.filter((r) => r.threw).length, JSON.stringify([...new Set(res.filter((r) => r.threw).map((r) => r.threw))]));

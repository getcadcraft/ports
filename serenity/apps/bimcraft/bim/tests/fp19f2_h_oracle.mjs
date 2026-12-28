// The Node oracle for the plain-data parts of res-terrain.js (BimCraft 0.17.0).
//   node tests/fp19f2_h_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
// packEdits and packAdded are private in the JS: a copy of the unchanged source is written next to the out file with one `export` line added.
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const RT = await import(pathToFileURL(path.join(APP, 'res-terrain.js')).href);
const lines = fs.readFileSync(path.join(APP, 'res-terrain.js'), 'utf8').split('\n');
const grab = (re) => lines.find((l) => re.test(l));
const PK = await import('data:text/javascript,' + encodeURIComponent(`${grab(/^const packEdits/)}\n${grab(/^const packAdded/)}\nexport { packEdits, packAdded };`));
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const add = (fn, args, f) => { let out; try { out = clean(f(...JSON.parse(JSON.stringify(args)))); } catch (e) { out = { $throws: true, key: e.key ?? null }; } cases.push({ fn, args, out }); };
for (const n of [0, 1, 999, 1000, 1500.4, 1500.5, 20000, 100000, 200000, 300000, -5, null, 'x', '5000', Infinity]) add('clampDetail', [n], RT.clampDetail);
const PTS = [[{ x: 0, y: 0 }, { x: 100, y: 50 }], [{ x: 0, y: 0 }, { x: 10000, y: 10000 }], [{ x: 5, y: 5 }], [], [{ x: 0, y: 0 }, { x: 1e6, y: 1e6 }], [{ x: -3, y: 2 }, { x: 4, y: 8 }, { x: 1, y: -9 }]];
for (const p of PTS) for (const d of [undefined, 100, 5000, 100000, 1e9]) for (const u of [undefined, 1, 1000, 304.8]) add('groundCell', [p, d ?? null, u ?? null], (p2, d2, u2) => RT.groundCell(p2, d2 ?? 20000, u2 ?? 1000));
// thinReport: a plane surface z = 0.01 x + 0.02 y that has no height outside x in [0, 500]
const plane = (kept) => ({ toFaces: () => ({ pts: kept }), elevationAt: (x, y) => (x < 0 || x > 500 ? null : 0.01 * x + 0.02 * y) });
const grid = (n) => Array.from({ length: n * n }, (_, i) => ({ x: (i % n) * 25, y: Math.floor(i / n) * 25, z: 0.01 * (i % n) * 25 + 0.02 * Math.floor(i / n) * 25 + ((i * 7) % 5) }));
for (const n of [3, 10, 25, 40]) for (const keep of [1, 2, 3]) { const all = grid(n); const kept = all.filter((_, i) => i % keep === 0).map((p) => ({ x: p.x, y: p.y, z: 0 })); add('thinReport', [all, kept], (a, k) => RT.thinReport(a, plane(k))); }
add('thinReport', [[], []], (a, k) => RT.thinReport(a, plane(k)));
// shapedFaces / groundPoints: trn with a brush (Map, Set as arrays in the args)
const mkTrn = (o) => { const t = { pts: o.pts, faces: o.faces }; if (o.brush) t.brush = { added: o.brush.added || [], faces: o.brush.faces ?? null, edits: new Map(o.brush.edits || []), removed: new Set(o.brush.removed || []) }; return t; };
const P0 = [{ x: 0, y: 0, z: 0 }, { x: 10, y: 0, z: 1 }, { x: 0, y: 10, z: 2 }, { x: 10, y: 10, z: 3 }], F0 = [[0, 1, 2], [1, 3, 2]];
const TRNS = [{ pts: P0, faces: F0 }, { pts: P0, faces: F0, brush: {} }, { pts: P0, faces: F0, brush: { added: [{ x: 5, y: 5, z: 9 }], faces: [[0, 1, 4]] } }, { pts: P0, faces: F0, brush: { added: [{ x: 5, y: 5, z: 9 }], faces: [] } }, { pts: P0, faces: F0, brush: { edits: [[1, 7.5], [9, 3], [4, 1]], removed: [0] } }, { pts: P0, faces: F0, brush: { added: [{ x: 1, y: 1, z: 1 }, { x: 2, y: 2, z: 2 }], edits: [[4, 8]], removed: [1, 4] } }];
const wire = (t) => { const o = { pts: t.pts, faces: t.faces }; if (t.brush) o.brush = { added: t.brush.added, faces: t.brush.faces, edits: [...t.brush.edits], removed: [...t.brush.removed] }; return o; };
for (const t of TRNS) {
  add('shapedFaces', [wire(mkTrn(t))], (w) => { const sh = RT.shapedFaces(mkTrn({ pts: w.pts, faces: w.faces, brush: w.brush })); return sh && { ...sh, removed: [...sh.removed] }; });
  add('groundPoints', [wire(mkTrn(t))], (w) => RT.groundPoints(mkTrn({ pts: w.pts, faces: w.faces, brush: w.brush })));
}
add('shapedFaces', [{ pts: P0, faces: F0 }], (w) => RT.shapedFaces(w));
add('shapedFaces', [null], (w) => RT.shapedFaces(w));
for (const m of [[], [[1, 2.25]], [[3, 7.55], [12, -0.04], [0, 1e21], [5, 0.05]]]) add('packEdits', [m], (a) => PK.packEdits(new Map(a)));
for (const p of [[], [{ x: 1.25, y: 2.35, z: 3.45 }], [{ x: 0.05, y: -0.06, z: 1e21 }, { x: 100, y: 200, z: 300 }]]) add('packAdded', [p], PK.packAdded);
// groundEdgesIn: a 4 x 4 grid of points, two triangles a cell
const gp = [], gf = [];
for (let j = 0; j < 4; j++) for (let i = 0; i < 4; i++) gp.push({ x: i * 1000, y: j * 1000, z: i * 10 + j * 5 });
for (let j = 0; j < 3; j++) for (let i = 0; i < 3; i++) { const a = j * 4 + i; gf.push([a, a + 1, a + 4], [a + 1, a + 5, a + 4]); }
const G = { pts: gp, faces: gf };
const EDGES = (g, q, b) => RT.groundEdgesIn({ toFaces: () => g }, q, b ?? undefined);
const POLYS = [[[500, 500], [2500, 500], [2500, 2500], [500, 2500]], [[-500, -500], [3500, -500], [3500, 3500], [-500, 3500]], [[1200, 300], [1800, 300], [1500, 2700]], [[5000, 5000], [6000, 5000], [6000, 6000]], [[0, 0], [3000, 0], [3000, 3000], [0, 3000]], [[100, 100], [2900, 200], [1500, 2900], [200, 2000], [800, 1500]]];
for (const p of POLYS) { for (const b of [null, [0, 0, 3000, 3000], [900, 900, 1100, 1100]]) add('groundEdgesIn', [G, p, b], EDGES); }
add('groundEdgesIn', [{ pts: [], faces: [] }, POLYS[0], null], EDGES);
// LandXML
const lx = (body, units = '<Units><Metric linearUnit="meter"/></Units>') => `<?xml version="1.0"?><LandXML xmlns="http://www.landxml.org/schema/LandXML-1.2" version="1.2">${units}${body}</LandXML>`;
const SURF = (name, extra = '') => `<Surfaces><Surface ${name === null ? '' : `name="${name}"`}><Definition surfType="TIN"><Pnts><P id="1">10 20 3</P><P id="2">10 30 4.5</P><P id="3">20 20 5</P><P id="4">20 30 6e0</P><P id="x">bad 1 2</P></Pnts><Faces><F>1 2 3</F><F>2 4 3</F><F i="1">1 2 4</F><F>1 2 9</F><F>1 2</F></Faces></Definition>${extra}</Surface></Surfaces>`;
const BRK = '<SourceData><Breaklines><Breakline><PntList3D>10 20 3 20 30 6</PntList3D></Breakline><Breakline><PntList3D>1 2 3</PntList3D></Breakline><Breakline></Breakline></Breaklines></SourceData>';
const LX = [lx(SURF('Ground')), lx(SURF(null)), lx(SURF('G', BRK)), lx(SURF('F'), '<Units><Imperial linearUnit="foot"/></Units>'), lx(SURF('F'), '<Units><Imperial/></Units>'), lx(SURF('F'), '<Units><Metric linearUnit="centimeter"/></Units>'), lx(SURF('F'), '<Units><Metric linearUnit="furlong"/></Units>'), lx(SURF('F'), '<Units><Imperial linearUnit="inch"/></Units>'), lx(SURF('F'), '<Units><Imperial linearUnit="USSurveyFoot"/></Units>'), lx(SURF('F'), '<Units><Metric linearUnit="kilometer"/></Units>'), lx(SURF('F'), ''), lx(SURF('F'), '<Units><Metric linearUnit="intlFoot"/></Units>'),
  lx('<Surfaces><Surface name="A"><Definition surfType="GRID"/></Surface><Surface name="B"/><Surface name="C"><Definition><Pnts><P id="1">1 2 3</P></Pnts></Definition></Surface></Surfaces>'), lx('<Surfaces/>'), lx(''), '<Other/>', '<LandXML><Surfaces><Surface name="p"><Definition><Pnts><P id="a">1 2 3</P><P id="a">4 5 6</P><P>7 8 9</P><P id="b">1 1 1</P></Pnts><Faces><F>a b undefined</F><F>a a a</F></Faces></Definition></Surface></Surfaces></LandXML>', '<LandXML', '', 'not xml', lx(SURF('Two') + SURF('Two').replace('<Surfaces>', '').replace('</Surfaces>', '')).replace('</Surfaces><Surface', '<Surface')];
for (const t of LX) add('readLandXmlSurfaces', [t], RT.readLandXmlSurfaces);
fs.writeFileSync(process.argv[2], JSON.stringify({ generator: 'fp19f2_h_oracle.mjs', cases }));
console.log('cases', cases.length, fs.statSync(process.argv[2]).size);

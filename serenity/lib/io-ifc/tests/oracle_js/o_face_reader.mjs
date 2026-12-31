// DC_APP=<detailcraft-0.17.0>/app node o_face_reader.mjs <out.json>
// ifc-prism.js faceReader (0.17.0) on STEP text: the function is given the entity access the importer gives it (line, ref, val, clsName), made here from a small
// STEP reader (web-ifc is not needed to exercise it): a faceted brep (a box, a plate with a hole, a bound with no loop, 4100 and 4101 faces), a polygonal face set
// (with and without PnIndex, with voids, short and out-of-range faces) and things it must turn down (other solids, a missing line).
import fs from 'node:fs';
import path from 'node:path';
const { faceReader } = await import(path.resolve(process.env.DC_APP || './app') + '/ifc-prism.js');
const ATTRS = {
  IFCFACETEDBREP: ['Outer'], IFCCLOSEDSHELL: ['CfsFaces'], IFCFACE: ['Bounds'], IFCFACEOUTERBOUND: ['Bound', 'Orientation'], IFCFACEBOUND: ['Bound', 'Orientation'],
  IFCPOLYLOOP: ['Polygon'], IFCCARTESIANPOINT: ['Coordinates'], IFCPOLYGONALFACESET: ['Coordinates', 'Closed', 'Faces', 'PnIndex'],
  IFCCARTESIANPOINTLIST3D: ['CoordList'], IFCINDEXEDPOLYGONALFACE: ['CoordIndex'], IFCINDEXEDPOLYGONALFACEWITHVOIDS: ['CoordIndex', 'InnerCoordIndices'],
  IFCEXTRUDEDAREASOLID: ['SweptArea'],
};
function parseArgs(s) {
  let i = 0;
  const val = () => {
    while (s[i] === ' ') i++;
    if (s[i] === '(') { i++; const l = []; while (s[i] !== ')') { l.push(val()); if (s[i] === ',') i++; } i++; return l; }
    if (s[i] === '#') { let j = i + 1; while (/\d/.test(s[j])) j++; const n = +s.slice(i + 1, j); i = j; return { type: 5, value: n }; }
    if (s[i] === '$' || s[i] === '*') { i++; return null; }
    if (s[i] === '.') { const j = s.indexOf('.', i + 1); const e = s.slice(i + 1, j); i = j + 1; return { type: 3, value: e }; }
    let j = i; while (!/[,)]/.test(s[j])) j++; const t = s.slice(i, j); i = j; return { type: 4, value: Number(t) };
  };
  return val();
}
function open(text) {
  const lines = new Map();
  for (const m of text.matchAll(/#(\d+)\s*=\s*(\w+)\s*(\(.*\))\s*;/g)) {
    const cls = m[2].toUpperCase(), args = parseArgs(m[3]), o = { __cls: cls };
    (ATTRS[cls] || []).forEach((k, n) => { o[k] = args[n]; });
    lines.set(+m[1], o);
  }
  const line = (id) => lines.get(id) ?? null;
  const ref = (v) => (v && typeof v === 'object' && !Array.isArray(v) ? v.value : v);
  const val = (v) => (v && typeof v === 'object' && !Array.isArray(v) && 'value' in v ? v.value : v);
  const MIXED = { IFCFACETEDBREP: 'IfcFacetedBrep', IFCPOLYGONALFACESET: 'IfcPolygonalFaceSet', IFCFACEOUTERBOUND: 'IfcFaceOuterBound', IFCFACEBOUND: 'IfcFaceBound' };
  const clsName = (o) => (o ? MIXED[o.__cls] || o.__cls : undefined);   // as the importer's: Ifc + the type's own spelling
  return { line, reader: faceReader({ line, ref, val, clsName }) };
}
const pts = (l) => l.map(([x, y, z], i) => `#${100 + i}=IFCCARTESIANPOINT((${x}.,${y}.,${z}.));`).join('\n');
const brepText = (points, faces, extra = '') => {
  // points: [[x,y,z]]; faces: [[outer indices, ...inner indices lists]] (indices from 0)
  let t = points.map(([x, y, z], i) => `#${100 + i}=IFCCARTESIANPOINT((${x},${y},${z}));`).join('\n') + '\n', n = 1000, fs_ = [];
  for (const f of faces) {
    const bs = [];
    f.forEach((loop, k) => { const L = n++, B = n++; t += `#${L}=IFCPOLYLOOP((${loop.map((i) => '#' + (100 + i)).join(',')}));\n#${B}=${k ? 'IFCFACEBOUND' : 'IFCFACEOUTERBOUND'}(#${L},.T.);\n`; bs.push('#' + B); });
    const F = n++; t += `#${F}=IFCFACE((${bs.join(',')}));\n`; fs_.push('#' + F);
  }
  t += `#900=IFCCLOSEDSHELL((${fs_.join(',')}));\n#901=IFCFACETEDBREP(#900);\n` + extra;
  return t;
};
const box = [[0, 0, 0], [4, 0, 0], [4, 3, 0], [0, 3, 0], [0, 0, 1], [4, 0, 1], [4, 3, 1], [0, 3, 1]];
const boxFaces = [[[3, 2, 1, 0]], [[4, 5, 6, 7]], [[0, 1, 5, 4]], [[1, 2, 6, 5]], [[2, 3, 7, 6]], [[3, 0, 4, 7]]];
const hole = [[1, 1, 0], [2, 1, 0], [2, 2, 0], [1, 2, 0], [1, 1, 1], [2, 1, 1], [2, 2, 1], [1, 2, 1]];
const cases = [];
const run = (name, text, id) => { const { line, reader } = open(text); const r = reader(line(id)); cases.push({ name, step: text, id, faces: r }); };
run('box', brepText(box, boxFaces), 901);
run('plate with a hole', brepText([...box, ...hole], [[[3, 2, 1, 0], [11, 10, 9, 8]], [[4, 5, 6, 7], [12, 13, 14, 15]], ...boxFaces.slice(2)]), 901);
run('a bound without a loop', brepText(box, boxFaces) + '#1500=IFCFACEBOUND(#9999,.T.);\n#1501=IFCFACE((#1500));\n#900=IFCCLOSEDSHELL((#1501));\n', 901);
run('a face with two points', brepText(box, [[[0, 1]]]), 901);
run('a point with a short coordinate list', brepText(box, boxFaces).replace('#100=IFCCARTESIANPOINT((0,0,0));', '#100=IFCCARTESIANPOINT((0,0));'), 901);
run('a point with an unset coordinate', brepText(box, boxFaces).replace('#100=IFCCARTESIANPOINT((0,0,0));', '#100=IFCCARTESIANPOINT((0,$,0));'), 901);
const many = (n) => { const base = brepText(box, [boxFaces[0]]); let t = base.replace(/#900=[^\n]*\n/, ''); const ids = []; for (let i = 0; i < n; i++) { t += `#${2000 + i}=IFCFACE((#1001));\n`; ids.push('#' + (2000 + i)); } return t + `#900=IFCCLOSEDSHELL((${ids.join(',')}));\n`; };
run('4100 faces', many(4100), 901);
run('4101 faces', many(4101), 901);
const ps = (coords, faces, pn = '$') => `#10=IFCCARTESIANPOINTLIST3D((${coords.map((c) => '(' + c.join(',') + ')').join(',')}));\n` + faces.map((f, i) => `#${20 + i}=${f.length > 1 ? 'IFCINDEXEDPOLYGONALFACEWITHVOIDS' : 'IFCINDEXEDPOLYGONALFACE'}((${f[0].join(',')})${f.length > 1 ? ',(' + f.slice(1).map((l) => '(' + l.join(',') + ')').join(',') + ')' : ''});`).join('\n') + `\n#30=IFCPOLYGONALFACESET(#10,.T.,(${faces.map((_, i) => '#' + (20 + i)).join(',')}),${pn});\n`;
run('polygonal face set', ps(box, [[[4, 3, 2, 1]], [[5, 6, 7, 8]], [[1, 2, 6, 5]]]), 30);
run('polygonal face set with PnIndex', ps(box, [[[1, 2, 3, 4]], [[5, 6, 7, 8]]], '(8,7,6,5,4,3,2,1)'), 30);
run('polygonal face set with voids', ps([...box, ...hole], [[[1, 2, 3, 4], [9, 10, 11, 12]], [[5, 6, 7, 8]]]), 30);
run('polygonal face set, an index out of range', ps(box, [[[1, 2, 3, 99]]]), 30);
run('polygonal face set, a short face', ps(box, [[[1, 2]]]), 30);
run('polygonal face set, index 0', ps(box, [[[0, 1, 2]]]), 30);
run('an extruded solid', brepText(box, boxFaces) + '#950=IFCEXTRUDEDAREASOLID(#901);\n', 950);
run('a line that is not there', brepText(box, boxFaces), 77);
// the two big ones keep their face count and a hash of the points only (the faces are the one box face, repeated)
const out = cases.map((c) => (c.step.length > 50000 ? { name: c.name, step: c.step, id: c.id, count: c.faces ? c.faces.length : null } : { name: c.name, step: c.step, id: c.id, faces: c.faces }));
fs.writeFileSync(process.argv[2], JSON.stringify(out));
console.log(out.map((c) => c.name + ': ' + (c.faces ? c.faces.length + ' faces' : 'null')).join('\n'), Math.round(JSON.stringify(out).length / 1000) + ' KB');

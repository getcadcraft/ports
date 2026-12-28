// The Node oracle for brep-gtrsf.js (PartCraft 0.17.0): affineShape, the non-uniform scale of an exact solid applied to its
// BRep text. OpenCascade's Write and Read are replaced by a stand-in that hands over the text and returns the text it was
// given, so what is compared is the text that would be read back, the deviation bound and the number of approximated
// geometries. Inputs: the BRep texts of tests/data/brep_write_oracle.json (the JS writer's own output for a box, cylinder,
// cone, sphere, torus ...; made by tests/brep_write_oracle.mjs, run it first) and small hand-made texts that carry every
// curve and surface kind the reader knows (offsets, parabolas and hyperbolas are refused). The page's catalog is the one
// the Rust has. Writes tests/data/brep_gtrsf_oracle.json; tests/brep_gtrsf_oracle.rs reads it.
//   node tests/brep_gtrsf_oracle.mjs /path/to/partcraft-0.17.0/app tests/data/brep_gtrsf_oracle.json
import { readFileSync, writeFileSync } from 'node:fs';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node brep_gtrsf_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
const json05 = JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8'));
const json014 = JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8'));
I18N.init({ locale: 'en', strings: { ...json014, ...json05 } });
const G = await import(new URL('brep-gtrsf.js', appDir).href);
const written = JSON.parse(readFileSync(new URL('data/brep_write_oracle.json', import.meta.url), 'utf8'));
const textOf = (name) => written.cases.find((c) => c.name === name).out.ok.text;

const cases = [];
const maps = {
  scale: { m: [[2, 0, 0], [0, 1, 0], [0, 0, 0.5]], t: [0, 0, 0] },
  identity: { m: [[1, 0, 0], [0, 1, 0], [0, 0, 1]], t: [0, 0, 0] },
  shear: { m: [[1, 0.3, 0], [0, 1, 0], [0.1, 0, 1]], t: [1, -2, 3] },
  turned: { m: [[1.5 * Math.cos(0.5), -Math.sin(0.5), 0], [1.5 * Math.sin(0.5), Math.cos(0.5), 0], [0, 0, 1]], t: [0, 5, 0] },
  mirrored: { m: [[-1, 0, 0], [0, 1, 0], [0, 0, 1]], t: [0, 0, 0] },
  flat: { m: [[1, 0, 0], [0, 1, 0], [0, 0, 0]], t: [0, 0, 0] },
  big: { m: [[40, 0, 0], [0, 1, 0], [0, 0, 1]], t: [0, 0, 0] },
};
const bbox = { min: [-6, -6, -6], max: [12, 12, 12] };
const run = (name, text, mapName, bb = bbox, from = null) => {
  const oc = { BRepToolsWrapper: { Write: () => text, Read: (t) => ({ IsNull: () => false, text: t }) } };
  let out;
  try { const r = G.affineShape(oc, {}, maps[mapName], { bbox: bb }); out = { ok: { text: r.text, deviation: r.deviation, approximated: r.approximated } }; } catch (e) { out = { error: e.message }; }
  cases.push({ name, map: mapName, bbox: bb, ...(from ? { from } : { text }), out: JSON.parse(JSON.stringify(out)) });
};
const fromWrite = [['box', ['scale', 'identity', 'shear', 'mirrored', 'flat']], ['cylinder', ['scale', 'turned', 'mirrored']], ['cone to its apex', ['scale']], ['cone frustum', ['turned']], ['plane with a spline edge rational', ['scale']], ['cylinder patch with a spline edge', ['scale']], ['box with a round hole', ['scale']]];
for (const [n, ms] of fromWrite) for (const m of ms) run(n + ' / ' + m, textOf(n), m, bbox, n);

// hand-made texts with every curve and surface kind
const AX = '0 0 0  0 0 1  1 0 0  0 1 0';
const AXS = '0 0 0  0 0 1  1 0 0  0 1 0';
const curveTexts = {
  line: '1 0 0 0 1 0 0', circle: `2 ${AXS} 0.05`, ellipse: `3 ${AXS} 0.05 0.03`, parabola: `4 ${AXS} 1`, hyperbola: `5 ${AXS} 1 2`,
  bezier: '6 0 2 0 0 0 1 1 0 2 0 0', 'bezier rational': '6 1 2 0 0 0 1 1 1 0 0.5 2 0 0 1',
  bspline: '7 0 0 2 3 2 0 0 0 1 1 0 2 0 0 0 3 1 3', 'bspline rational': '7 1 0 2 3 2 0 0 0 1 1 1 0 0.7 2 0 0 1 0 3 1 3',
  'bspline periodic': '7 0 1 3 4 5 0 0 0 1 0 0 1 1 0 0 1 0 0 1 1 1 2 1 3 1 4 1',
  trimmed: `8 0.5 2 ${'2 ' + AXS + ' 0.05'}`, 'trimmed ellipse': `8 0 3 3 ${AXS} 0.05 0.03`, offset: `9 1 0 0 1 2 ${AXS} 0.05`,
};
const surfTexts = {
  plane: `1 ${AXS}`, cylinder: `2 ${AXS} 0.05`, cone: `3 ${AXS} 0.05 0.4`, torus: `5 ${AXS} 0.06 0.03`,
  extrusion: `6 0 0 2 ${curveTexts.line}`, 'extrusion circle': `6 0 0 2 ${curveTexts.circle}`, 'extrusion bspline': `6 0.5 0.5 2 ${curveTexts.bspline}`, 'extrusion trimmed': `6 0 1 1 ${curveTexts.trimmed}`,
  revolution: `7 0 0 0 0 0 1 ${curveTexts.line}`, 'revolution bspline': `7 1 0 0 0 1 0 ${curveTexts.bspline}`,
  bezsurf: '8 0 0 1 1 0 0 0 0 1 0 1 0 0 1 1 0', 'bezsurf rational': '8 1 1 1 1 0 0 0 1 0 1 0 0.5 1 0 0 1 1 1 1 0.7',
  bsurf: '9 0 0 0 0 1 1 2 2 2 2 0 0 0 0 1 0 1 0 0 1 1 0 0 2 1 2 0 2 1 2',
  'bsurf periodic': '9 0 0 1 0 3 1 4 2 5 2 ' + [0, 1, 2, 3].flatMap((i) => [0, 1].flatMap((j) => [0.05 * Math.cos(i * Math.PI / 2), 0.05 * Math.sin(i * Math.PI / 2), j])).join(' ') + ' 0 1 1 1 2 1 3 1 4 1 0 2 1 2',
  rtrimmed: `10 0 1 0 2 2 ${AXS} 0.05`, 'rtrimmed plane': `10 0 1 0 2 1 ${AXS}`, offset: `11 0.5 1 ${AXS}`, 'offset cylinder': `11 0.5 2 ${AXS} 0.05`, unknown: '12 1 2 3', 'unknown curve in an extrusion': '6 0 0 1 13 1 2',
};
function shapeText(curves, surfs, edgeCurves, faceSurfs) {
  const nodes = [];
  const add = (type, geo, flags, kids) => { nodes.push({ type, geo, flags, kids }); return nodes.length; };
  const v0 = add('Ve', ['1e-07', '0 0 0', '0 0'], '0101101', []), v1 = add('Ve', ['1e-07', '1 0 0', '0 0'], '0101101', []);
  const eds = edgeCurves.map((ci) => add('Ed', [' 1e-07 1 1 0', `1  ${ci} 0 0 1`, '0'], '0101000', [['+', v0], ['-', v1]]));
  const fas = faceSurfs.map((si) => add('Fa', [`0  1e-07 ${si} 0`], '0111000', []));
  const wi = add('Wi', [], '0101100', eds.map((e) => ['+', e]));
  const sh = add('Sh', [], '0101100', fas.map((f) => ['+', f]));
  const co = add('Co', [], '1100000', [['+', wi], ['+', sh]]);
  const N = nodes.length, num = (p) => N - p + 1;
  const out = ['DBRep_DrawableShape\n', 'CASCADE Topology V3, (c) Open Cascade', 'Locations 0', 'Curve2ds 0', `Curves ${curves.length}`, ...curves, 'Polygon3D 0', 'PolygonOnTriangulations 0', `Surfaces ${surfs.length}`, ...surfs, 'Triangulations 0', '', `TShapes ${N}`];
  for (const n of nodes) out.push(n.type, ...n.geo, '', n.flags, (n.kids.length ? n.kids.map(([o, r]) => `${o}${num(r)} 0`).join(' ') + ' ' : '') + '*');
  out.push('', `+${num(co)} 0 `, '');
  return out.join('\n');
}
for (const [k, c] of Object.entries(curveTexts)) for (const m of ['scale']) run('curve ' + k + ' / ' + m, shapeText([c], [], [1], []), m);
for (const [k, s] of Object.entries(surfTexts)) for (const m of (['torus', 'bsurf periodic', 'extrusion circle'].includes(k) ? ['scale'] : ['scale', 'shear'])) run('surface ' + k + ' / ' + m, shapeText([], [s], [], [1]), m);
// all in one, and the memoised reuse of one record under two placements
run('curves and surfaces together', shapeText(Object.values(curveTexts).filter((_, i) => ![3, 4, 12].includes(i)).slice(0, 6), [surfTexts.cylinder, surfTexts['extrusion circle']], [1, 2, 3, 4, 5, 6, 1], [1, 2, 3, 4, 1]), 'turned');
// broken texts
const base = textOf('plane with a spline edge rational');
const edits = {
  'no Locations': base.replace('Locations 0', 'Place 0'), 'no TShapes': base.replace('TShapes', 'Shapes'), 'cut off': base.slice(0, base.length - 80), 'cut in the shapes': base.slice(0, base.indexOf('TShapes') + 120),
  'location kind 1': base.replace('Locations 0', 'Locations 1\n1 1 0 0 5  0 1 0 6  0 0 1 7').replace(/\+(\d+) 0 \n$/, '+$1 1 \n'),
  'location composed': base.replace('Locations 0', 'Locations 2\n1 1 0 0 5  0 1 0 6  0 0 1 7\n2 1 2 0').replace(/\+(\d+) 0 \n$/, '+$1 2 \n'),
  'location missing': base.replace('Locations 0', 'Locations 1\n2 5 1 0'),
  'curve index past the table': base.replace(/\n1  1 0 0 /, '\n1  9 0 0 '),
  'surface index past the table': base.replace(/\nFa\n0  ([^ ]+) 1 0/, '\nFa\n0  $1 9 0'),
  'empty text': '', 'only a header': 'CASCADE Topology V3',
};
for (const [k, t] of Object.entries(edits)) run('text ' + k, t, 'scale', bbox, k === 'empty text' || k === 'only a header' ? null : null);
run('flat box', textOf('box'), 'scale', { min: [0, 0, 0], max: [0, 0, 0] }, 'box');
run('bbox NaN', textOf('box'), 'scale', { min: [NaN, 0, 0], max: [1, 1, 1] }, 'box');
run('bbox huge', textOf('plane with a spline edge rational'), 'scale', { min: [-1e6, -1e6, -1e6], max: [1e6, 1e6, 1e6] }, 'plane with a spline edge rational');
writeFileSync(outArg, JSON.stringify({ app: 'partcraft-0.17.0', maps, cases }));
console.log('ok', cases.length, 'cases,', cases.filter((c) => c.out.error).length, 'errors');
for (const c of cases) if (c.out.error) console.log(c.name.padEnd(46), c.out.error.slice(0, 90));

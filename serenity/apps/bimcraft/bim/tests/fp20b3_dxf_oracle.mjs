// Node oracle for plan-dxf.js modelDxf (BimCraft 0.17.0): node tests/fp20b3_dxf_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import crypto from 'node:crypto';
import { load, clean } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const M = await load(APP, 'plan-dxf.js');
const cases = [];
const P = (x, y, z) => ({ x, y, z });
const base = () => ({
  header: { EXTMIN: P(0, 0), EXTMAX: P(100.5, 50.25), INSUNITS: 4, MEASUREMENT: 1, LUNITS: 2, LUPREC: 3, LTSCALE: 1.5 },
  tables: { layers: [{ name: 'A-WALL', color: { index: 3 }, lineweight: 50, linetype: 'DASHED' }, { name: 'Ünï', color: { index: 5, rgb: 0xff8800 }, off: true, frozen: true, locked: true, plot: false, linetype: 'bylayer' }, { name: 'X', linetype: 'ByBlock', lineweight: NaN }],
    linetypes: [{ name: 'DASHED', description: 'Dashed __ __', patternLength: 0.75, elements: [{ length: 0.5 }, { length: -0.25 }] }],
    styles: [{ name: 'Standard', font: 'txt', height: 0, widthFactor: 1 }, { name: 'Arial2', font: 'arial.ttf', height: 2.5, widthFactor: 0.8 }],
    dimstyles: [{ name: 'Standard', vars: { DIMSCALE: 50, DIMASZ: 2.5, DIMTXT: 2.5, DIMTAD: 1, DIMDEC: 2, DIMLUNIT: 2, DIMTXSTY: 'Arial2', BOGUS: 3 } }, { name: 'Second', vars: {} }] },
  blocks: [
    { name: '*Model_Space', entities: [
      { type: 'LINE', layer: 'A-WALL', start: P(0, 0, 0), end: P(10, 5, 0), color: { index: 1 }, lineweight: 25, linetype: 'DASHED', ltscale: 2 },
      { type: 'CIRCLE', layer: '0', center: P(5, 5, 0), radius: 3.3333333333333335, color: { index: 256 } },
      { type: 'ARC', layer: 'X', center: P(1, 2, 0), radius: 4, startAngle: 0.5, endAngle: 3.1 },
      { type: 'LWPOLYLINE', layer: 'A-WALL', closed: true, vertices: [{ x: 0, y: 0 }, { x: 10, y: 0, bulge: 0.4142 }, { x: 10, y: 10 }] },
      { type: 'TEXT', layer: 'Ünï', insert: P(1, 1, 0), height: 2.5, value: 'Hé\nllo 😀', rotation: 0.5, style: 'Arial2', hAlign: 1, vAlign: 2, align: P(2, 2, 0) },
      { type: 'TEXT', insert: P(1, 1, 0), height: 2.5, value: 'plain' },
      { type: 'HATCH', layer: 'A-WALL', solid: true, style: 0, loops: [{ flags: 1, polyline: { vertices: [{ x: 0, y: 0 }, { x: 4, y: 0 }, { x: 4, y: 4 }] } }] },
      { type: 'HATCH', layer: 'A-WALL', solid: false, pattern: 'ANSI31', style: 0, patternType: 1, angle: 0.25, scale: 2, loops: [{ polyline: { vertices: [{ x: 0, y: 0 }, { x: 4, y: 0 }, { x: 4, y: 4 }] } }], lines: [{ angle: 0.785, base: { x: 0, y: 0 }, offset: { x: 0, y: 3 }, dashes: [1, -1] }], xdata: { CADCRAFT: [[1000, 'tag'], [1040, 2]] } },
      { type: 'DIMENSION', layer: 'A-WALL', block: '*D1', defPoint: P(0, 5, 0), textMid: P(5, 5, 0), dimType: 0, xline1: P(0, 0, 0), xline2: P(10, 0, 0), angle: 0, text: '10 m' },
      { type: 'DIMENSION', block: '*D2', defPoint: P(0, 5, 0), textMid: P(5, 5, 0), dimType: 1, flags: 33, attach: 2, xline1: P(0, 0, 0), xline2: P(10, 0, 0) },
      { type: 'SPLINE', layer: '0', flags: 8, degree: 3, knots: [0, 0, 0, 0, 1, 1, 1, 1], control: [P(0, 0, 0), P(1, 2, 0), P(3, 2, 0), P(4, 0, 0)], fit: [] },
      { type: 'MYSTERY' }, { type: 'LINE', start: { x: 1e-13, y: 123456789.123456789, z: 1e21 }, end: { x: -0, y: 'x' } },
    ] },
    { name: '*Paper_Space', entities: [{ type: 'LINE', start: P(0, 0, 0), end: P(1, 1, 0) }] },
    { name: '*D1', base: P(0, 0, 0), entities: [{ type: 'LINE', layer: 'A-WALL', start: P(0, 0, 0), end: P(10, 0, 0) }, { type: 'TEXT', insert: P(5, 1, 0), height: 2, value: '10' }] },
    { name: 'Sym', base: P(1, 1, 0), entities: [{ type: 'CIRCLE', center: P(0, 0, 0), radius: 1 }] },
  ],
});
const run = (model) => { let out; try { const r = M.modelDxf(JSON.parse(JSON.stringify(model))); out = { len: r.text.length, sha: crypto.createHash('sha256').update(r.text).digest('hex'), lines: r.text.split('\r\n'), counts: clean(r.report.counts) }; } catch (e) { out = { $throws: true }; } return out; };
const add = (name, model) => { const out = run(model); if (!out.$throws) { out.head = out.lines.slice(0, 40); out.tail = out.lines.slice(-30); out.count = out.lines.length; delete out.lines; } cases.push({ fn: 'modelDxf', name, args: [model], out }); };
add('base', base());
{ const m = base(); m.header = {}; add('no header', m); }
{ const m = base(); m.header = null; add('null header', m); }
{ const m = base(); m.tables = { layers: [{ name: '0', color: { index: 0 } }, { name: 'q', color: { index: 0 }, off: true }] }; add('layer zero', m); }
{ const m = base(); m.blocks = m.blocks.slice(0, 1); add('only model space', m); }
{ const m = base(); m.blocks = []; add('no blocks', m); }
{ const m = base(); delete m.blocks; add('missing blocks', m); }
{ const m = base(); delete m.tables; add('missing tables', m); }
{ const m = base(); m.header = { EXTMIN: P(5, 5), EXTMAX: P(-5, -5), LUPREC: 'x', MEASUREMENT: 0, LUNITS: 0, LTSCALE: 0 }; add('odd header', m); }
{ const m = base(); m.blocks[0].entities.push({ type: 'LWPOLYLINE', closed: false }); add('lwpoly without vertices', m); }
{ const m = base(); m.tables.styles = []; m.tables.dimstyles = []; m.tables.linetypes = []; m.tables.layers = []; add('empty tables', m); }
{ const m = base(); m.blocks.push({ name: 'Sym', entities: [] }, { name: 'Sym', entities: [{ type: 'LINE', start: P(0, 0), end: P(1, 1) }] }); add('duplicate block names', m); }
{ const m = base(); m.tables.styles.push({ name: 'standard', font: 'x' }); add('duplicate style names', m); }
{ const m = base(); for (let i = 0; i < 40; i++) m.blocks[0].entities.push({ type: 'LINE', layer: 'L' + i, start: P(i, 0), end: P(i, i) }); add('many lines', m);
{ const m = base(); m.tables.dimstyles[0].vars.DIMBLK = 'Sym'; m.tables.dimstyles[1].vars.DIMBLK = 'nope'; add('dim end block', m); } }
fs.writeFileSync(process.argv[2], JSON.stringify({ cases }));

// Oracle for hatch.rs boundary_at with `within` (hatch.js boundaryAt: the view must not change the result; CadCraft 0.17.0):
//   node tests/oracle_js/boundary_within_oracle.mjs <0.17.0 app dir> > tests/data/boundary_within_oracle.json
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2] || '../../apps-src/cadcraft-0.17.0/app';
const H = await import(pathToFileURL(path.resolve(APP, 'hatch.js')).href);
const L = (x1, y1, x2, y2) => ({ type: 'line', layer: '0', x1, y1, x2, y2 });
const rect = (x0, y0, x1, y1) => [L(x0, y0, x1, y0), L(x1, y0, x1, y1), L(x1, y1, x0, y1), L(x0, y1, x0, y0)];
const circle = (cx, cy, r) => ({ type: 'circle', layer: '0', cx, cy, r });
const win = (minX, minY, maxX, maxY) => ({ minX, minY, maxX, maxY });
const cases = [
  ['split off screen', [...rect(0, 0, 100, 100), L(60, 0, 60, 100)], { x: 20, y: 20 }, win(0, 0, 50, 50)],
  ['split off screen, no view', [...rect(0, 0, 100, 100), L(60, 0, 60, 100)], { x: 20, y: 20 }, null],
  ['wholly on screen', [...rect(10, 10, 30, 30), ...rect(0, 0, 100, 100)], { x: 20, y: 20 }, win(0, 0, 50, 50)],
  ['tiny view', rect(10, 10, 30, 30), { x: 20, y: 20 }, win(15, 15, 25, 25)],
  ['view equals the area', rect(10, 10, 30, 30), { x: 20, y: 20 }, win(10, 10, 30, 30)],
  ['view just larger', rect(10, 10, 30, 30), { x: 20, y: 20 }, win(9, 9, 31, 31)],
  ['island on screen', [...rect(0, 0, 40, 40), ...rect(10, 10, 20, 20)], { x: 5, y: 5 }, win(-5, -5, 45, 45)],
  ['island half off', [...rect(0, 0, 40, 40), circle(30, 30, 20)], { x: 5, y: 5 }, win(-5, -5, 25, 25)],
  ['circle', [circle(0, 0, 10)], { x: 1, y: 1 }, win(-3, -3, 3, 3)],
  ['open', [L(0, 0, 10, 0), L(10, 0, 10, 10)], { x: 5, y: 5 }, win(-1, -1, 20, 20)],
  ['open, small view', [L(0, 0, 10, 0), L(10, 0, 10, 10)], { x: 5, y: 5 }, win(4, 4, 6, 6)],
  ['nothing', [], { x: 5, y: 5 }, win(0, 0, 10, 10)],
  ['text only', [{ type: 'text', layer: '0', x: 0, y: 0, h: 2, s: 'a' }], { x: 5, y: 5 }, win(0, 0, 10, 10)],
  ['crossing line off screen end', [...rect(0, 0, 20, 20), L(10, -50, 10, 50)], { x: 5, y: 5 }, win(-1, -1, 21, 21)],
  ['crossing line, view small', [...rect(0, 0, 20, 20), L(10, -50, 10, 50)], { x: 5, y: 5 }, win(1, 1, 9, 9)],
  ['point on the edge', rect(0, 0, 10, 10), { x: 0, y: 5 }, win(-1, -1, 11, 11)],
  ['point outside', rect(0, 0, 10, 10), { x: 50, y: 5 }, win(-1, -1, 60, 11)],
];
const out = cases.map(([name, entities, pt, within]) => {
  const r = H.boundaryAt(entities, pt, null, within ? { within } : {});
  return { name, entities, pt, within, r: JSON.parse(JSON.stringify(r)) };
});
console.log(JSON.stringify(out));

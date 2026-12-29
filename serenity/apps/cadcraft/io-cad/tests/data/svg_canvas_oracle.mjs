// Oracle for cvt2d/svg.js (0.17.0): the Canvas methods poly, polys, circle, arc, path, rawPath, text and toSvg on ordinary and hostile
// arguments. Output: JSON [{ name, svg, count, empty }].
// usage: JSAPP=<folder holding the 0.17.0 app/> node svg_canvas_oracle.mjs > svg_canvas_oracle.json   (default folder: cadcraft-0.17.0)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || 'cadcraft-0.17.0';
const { Canvas } = await import(pathToFileURL(path.resolve(app, 'app/cvt2d/svg.js')).href);
const out = [];
const add = (name, mm, f) => { const c = new Canvas({ mm }); f(c); out.push({ name, mm, svg: c.toSvg(), count: c.count, empty: c.empty }); };
add('empty', 1, () => {});
add('poly', 0.025, (c) => { c.poly('Pen 1', [[0, 0], [10, 0], [10, 5]], { closed: true, fill: '#ff0000' }); c.poly('Pen 1', [[1, 1], [2.123456789, -3.5]], {}); c.poly('Pen 2', [[0, 0]]); c.poly('Pen 2', [[0, 0], [NaN, 1]]); c.poly('P', null); c.poly('Pen 3', [[0, 0], [5, 5]], { stroke: null }); c.poly('Pen 3', [[0, 0], [5, 5]], { stroke: '', fill: '' }); });
add('polys', 1, (c) => { c.polys('F', [[[0, 0], [10, 0], [10, 10]], [[2, 2], [3, 2], [3, 3]], [[1, 1]]], { fill: '#00ff00' }); c.polys('F', [[[0, 0], [10, 0]]], { closed: false, stroke: null, fill: '#000' }); c.polys('F', [], {}); c.polys('F', [[[0, 0], [1, 1]]], { rule: 'nonzero', fill: '#111' }); });
add('circle', 2, (c) => { c.circle('C', 1, 2, 3); c.circle('C', 1, 2, 0); c.circle('C', 1, 2, -1); c.circle('C', NaN, 2, 1); c.circle('C', 0, 0, 1.23456789, { fill: '#abc', stroke: null }); });
add('arc', 1, (c) => { c.arc('A', 0, 0, 10, 0, 90); c.arc('A', 0, 0, 10, 0, 90, { ccw: false }); c.arc('A', 0, 0, 10, 90, 0); c.arc('A', 0, 0, 10, 0, 360); c.arc('A', 0, 0, 10, 10, 10); c.arc('A', 0, 0, 10, 0, 200); c.arc('A', 0, 0, 10, 0, 90, { sweep: -120 }); c.arc('A', 0, 0, 10, 0, 90, { sweep: 400 }); c.arc('A', 0, 0, 10, 45, 45, { sweep: 1e-12 }); c.arc('A', 0, 0, 0, 0, 90); c.arc('A', 0, 0, 5, NaN, 90); c.arc('A', 3, 4, 5, -30, 725, { ccw: false, stroke: '#123' }); });
add('path', 0.5, (c) => {
  c.path('P', 'M 0 0 L 10 0 L 10 10 Z'); c.path('P', 'M0 0C1 2 3 4 5 6L7 8'); c.path('P', 'm 0 0 l 1 1 c 1 1 2 2 3 3 z'); c.path('P', 'M 1e2 -2.5e-1 3.5 4E1'); c.path('P', 'M 1 2 3 4 5 6'); c.path('P', 'M 1'); c.path('P', 'M 1 2 C 1 2 3');
  c.path('P', ''); c.path('P', 'Z'); c.path('P', '1 2 3'); c.path('P', 'M -.5 .5 L .5. 5'); c.path('P', 'M 1-2 L 3-4'); c.path('P', 'M 1 2 X 3 4 L 5 6'); c.path('P', 'M 12abc 34'); c.path('P', 'M 1.5.5 2'); c.path('P', 'M 1e 2 3'); c.path('P', 'M 1e- 2 3 4', { fill: '#fff' });
});
add('rawPath', 0.3528, (c) => { c.rawPath('R', 'M0 0L10 -5C1 2 3 4 5 6Z', { fill: '#000', stroke: null, rule: 'nonzero' }); c.rawPath('R', 'M1e21 2L3 4'); c.rawPath('R', 'MNaN NaN'); c.rawPath('R', 'M-0.5 .25 L 1e-7 2'); c.rawPath('R', ''); c.rawPath('R', 'M 1', {}); });
add('text', 1, (c) => { c.text('T', 1, 2, 'hello', { h: 2, width: 10 }); c.text('T', 1, 2, 'a<b>&"c', { h: 1, rot: 30, width: 5, fill: '#f00' }); c.text('T', 1, 2, '', { h: 1 }); c.text('T', 1, 2, 'x', { h: 0 }); c.text('T', 1, NaN, 'x'); c.text('T', 0, 0, 'rot', { rot: -45.5 }); c.text('T', 0, 0, 5); });
add('layers', 1, (c) => { c.poly('Layer one!', [[0, 0], [1, 1]]); c.poly('a b<c>&"d"', [[0, 0], [1, 1]]); c.poly('', [[0, 0], [1, 1]]); c.poly('ok_name.1:x-y', [[0, 0], [1, 1]]); c.poly('Layer one!', [[2, 2], [3, 3]]); c.poly('  ', [[0, 0], [1, 1]]); });
add('bounds small', 1, (c) => { c.poly('S', [[5, 5], [5, 5.0001]]); });
add('bounds big', 7.5, (c) => { c.poly('S', [[-1e6, 3e5], [2e6, -1e6]]); c.circle('S', 0, 0, 5); });
add('rounding', 0.1, (c) => { c.poly('S', [[0.123455, 0.000005], [1.000005, 2.5e-6], [-0.000004, 99999.999996]]); });
console.log(JSON.stringify(out));

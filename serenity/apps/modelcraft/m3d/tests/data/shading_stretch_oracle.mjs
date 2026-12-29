// Oracle for the 0.17 output node's stretch parameters (MW.1585): the node's default params and defined params, cleanNode with hostile
// stretch values, and newGraph, on shading/nodes.js and shading/graph.js of 0.17.0. Output: JSON.
// usage: JSAPP=<folder holding the 0.17.0 app/> node shading_stretch_oracle.mjs > shading_stretch_oracle.json   (default folder: modelcraft-0.17.0)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || 'modelcraft-0.17.0';
const at = (f) => import(pathToFileURL(path.resolve(app, 'app/shading', f)).href);
const N = await at('nodes.js');
const G = await at('graph.js');
const out = {};
out.defaultParams = N.defaultParams('output');
out.params = N.nodeType('output').params.map((p) => ({ id: p.id, kind: p.kind, def: p.def, min: p.min ?? null, max: p.max ?? null, options: p.options ?? null }));
const vals = [undefined, null, 'x', true, 0, 0.05, 0.1, 3, 10, 11, '4', -2, NaN, Infinity];
out.clean = [];
for (const v of vals) for (const k of ['stretch_x', 'stretch_y', 'stretch_z']) out.clean.push({ k, v: v === undefined ? '$undef' : Number.isNaN(v) ? '$NaN' : v === Infinity ? '$Inf' : v, out: JSON.parse(JSON.stringify(G.cleanNode({ id: 1, type: 'output', params: { [k]: v } }) ?? null)) });
for (const v of [undefined, null, 0, 1, 'true', true, false]) out.clean.push({ k: 'stretch_link', v: v === undefined ? '$undef' : v, out: JSON.parse(JSON.stringify(G.cleanNode({ id: 1, type: 'output', params: { stretch_link: v } }) ?? null)) });
out.newGraph = JSON.parse(JSON.stringify(G.newGraph('m')));
console.log(JSON.stringify(out));

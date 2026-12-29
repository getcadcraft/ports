// Oracle for hatch_trim.rs (hatch-trim.js: hatchBoundary, xorLoops, trimHatchLoops, trimHatchAt, loopsArea; CadCraft 0.17.0):
//   node hatch_trim_oracle.mjs <0.17.0 app dir> > data/hatch_trim_oracle.json
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const H = await imp('hatch-trim.js');
const { Doc } = await imp('doc.js');
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const rect = (x0, y0, x1, y1) => [x0, y0, x1, y0, x1, y1, x0, y1];
const circ = (cx, cy, r, n = 24) => { const o = []; for (let i = 0; i < n; i++) { const a = (i / n) * 2 * Math.PI; o.push(cx + r * Math.cos(a), cy + r * Math.sin(a)); } return o; };
const out = { boundary: [], xor: [], trim: [], at: [] };
// hatchBoundary: runs of collinear points, doubled points, a short loop, a curve
for (const [name, loops] of [
  ['rect-runs', [[0, 0, 5, 0, 10, 0, 10, 5, 10, 10, 5, 10, 0, 10, 0, 5]]],
  ['doubled', [[0, 0, 0, 0, 10, 0, 10, 0, 10, 10, 0, 10, 0, 0]]],
  ['holes', [rect(0, 0, 10, 10), rect(2, 2, 4, 4)]],
  ['circle', [circ(0, 0, 5, 40)]],
  ['short', [[0, 0, 1, 1], rect(0, 0, 3, 3)]],
]) out.boundary.push({ name, loops, r: fix(H.hatchBoundary({ type: 'hatch', loops })) });
out.boundary.push({ name: 'not-hatch', loops: [], r: fix(H.hatchBoundary({ type: 'line' })) });
// xorLoops
for (const [name, a, b] of [
  ['overlap', [rect(0, 0, 10, 10)], [rect(5, 0, 15, 10)]],
  ['inside', [rect(0, 0, 10, 10)], [rect(2, 2, 4, 4)]],
  ['half', [rect(0, 0, 10, 10)], [rect(0, 0, 10, 5)]],
  ['disjoint', [rect(0, 0, 1, 1)], [rect(5, 5, 6, 6)]],
  ['same', [rect(0, 0, 10, 10)], [rect(0, 0, 10, 10)]],
  ['circle-cut', [circ(0, 0, 5, 36)], [rect(-6, -6, 6, 0)]],
  ['holey', [rect(0, 0, 10, 10), rect(2, 2, 4, 4)], [rect(0, 0, 10, 5)]],
]) out.xor.push({ name, a, b, r: fix(H.xorLoops(a, b)), area: H.loopsArea(a) });
// trimHatchLoops
const line = (x1, y1, x2, y2) => ({ type: 'line', x1, y1, x2, y2 });
const circle = (cx, cy, r) => ({ type: 'circle', cx, cy, r });
for (const [name, loops, cutters, pick] of [
  ['split-rect', [rect(0, 0, 10, 10)], [line(5, -1, 5, 11)], { x: 2, y: 5 }],
  ['split-other', [rect(0, 0, 10, 10)], [line(5, -1, 5, 11)], { x: 8, y: 5 }],
  ['cross', [rect(0, 0, 10, 10)], [line(5, -1, 5, 11), line(-1, 5, 11, 5)], { x: 2, y: 2 }],
  ['outside', [rect(0, 0, 10, 10)], [line(5, -1, 5, 11)], { x: 20, y: 5 }],
  ['no-edges', [rect(0, 0, 10, 10)], [], { x: 2, y: 5 }],
  ['only-text', [rect(0, 0, 10, 10)], [{ type: 'text', x: 1, y: 1, text: 'a' }], { x: 2, y: 5 }],
  ['edge-misses', [rect(0, 0, 10, 10)], [line(20, 0, 20, 10)], { x: 2, y: 5 }],
  ['circle-cutter', [rect(0, 0, 10, 10)], [circle(5, 5, 3)], { x: 5, y: 5 }],
  ['circle-cutter-out', [rect(0, 0, 10, 10)], [circle(5, 5, 3)], { x: 1, y: 1 }],
  ['holey', [rect(0, 0, 10, 10), rect(2, 2, 4, 4)], [line(5, -1, 5, 11)], { x: 8, y: 5 }],
]) { const r = H.trimHatchLoops(loops, cutters, pick, null); out.trim.push({ name, loops, cutters, pick, r: fix(r) }); }
// trimHatchAt on a drawing
const mk = () => {
  const d = new Doc();
  d.load({ layers: [{ name: '0' }, { name: 'Locked', locked: true }], entities: [
    { type: 'hatch', layer: '0', loops: rect(0, 0, 10, 10) ? [rect(0, 0, 10, 10)] : [] },
    { type: 'line', layer: '0', x1: 5, y1: -1, x2: 5, y2: 11 },
    { type: 'line', layer: '0', x1: -1, y1: 7, x2: 11, y2: 7 },
    { type: 'line', layer: '0', x1: 100, y1: 0, x2: 100, y2: 10 },
    { type: 'hatch', layer: 'Locked', loops: [rect(30, 0, 40, 10)] },
    { type: 'line', layer: '0', x1: 35, y1: -1, x2: 35, y2: 11 },
    { type: 'text', layer: '0', x: 1, y: 1, text: 'x', h: 1 },
  ] });
  d.markSaved?.();
  return d;
};
const ids = () => { const d = mk(); return [...d.all()].map((e) => ({ id: e.id, type: e.type })); };
out.ids = ids();
for (const [name, id, pt, edges] of [
  ['quick', 1, { x: 2, y: 2 }, null],
  ['quick-right', 1, { x: 8, y: 9 }, null],
  ['edges-one', 1, { x: 2, y: 2 }, [2]],
  ['edges-other', 1, { x: 8, y: 2 }, [3]],
  ['outside', 1, { x: 50, y: 50 }, null],
  ['not-hatch', 2, { x: 5, y: 5 }, null],
  ['locked', 5, { x: 32, y: 5 }, null],
  ['no-cut', 1, { x: 2, y: 2 }, [4]],
  ['missing', 99, { x: 2, y: 2 }, null],
]) {
  const d = mk();
  const before = d.undoStack.length;
  const r = H.trimHatchAt(d, id, pt, edges ? new Set(edges) : null);
  out.at.push({ name, id, pt, edges, r: fix(r), loops: fix(d.get(id)?.loops ?? null), undo: d.undoStack.length - before, n: [...d.all()].length });
}
console.log(JSON.stringify(out));

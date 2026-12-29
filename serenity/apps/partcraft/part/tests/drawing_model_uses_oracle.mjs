// The Node oracle for the file-version tests of drawing-model.js (PartCraft 0.17.0) that an assembly's fileVersion asks of a drawing: usesDetailShapes,
// usesFreeViews, usesSheetCopyGrid, usesTypedScale, standardScale, sameScale. Writes tests/data/drawing_model_uses_oracle.json.
//   node tests/drawing_model_uses_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/drawing_model_uses_oracle.json
const appDir = new URL((process.argv[2].endsWith('/') ? process.argv[2] : process.argv[2] + '/'), 'file:///');
const M = await import(new URL('drawing-model.js', appDir).href);
const drawings = [
  undefined, null, 0, '', {}, [], { views: [] }, { views: [{ type: 'proj' }] }, { views: [{ type: 'standard', std: 'free' }] }, { views: [{ type: 'standard', std: 'front' }] },
  { views: [{ type: 'detail', shape: 'rect' }] }, { views: [{ type: 'detail' }] }, { views: [{ type: 'section', shape: 'x' }] }, { detail: { shape: 'rect' } }, { detail: { border: 1 } }, { detail: {} },
  { views: [{ type: 'detail', border: 'x' }, null] }, { grid: { step: 5 } }, { grid: 0 }, { dims: [{ tan: 1 }] }, { dims: [{}] }, { views: [{ main: true }] }, { views: [{ main: 0 }] },
  { dims: [{ refs: [{ k: 'il' }] }] }, { dims: [{ refs: [{ k: 'sk' }] }] }, { dims: [{ refs: [{ k: 'ed' }] }] }, { dims: [{}], scale: 1 }, { scale: 0.5 }, { scale: 0.3 }, { scale: 2.5 },
  { scale: null }, { scale: 1 / 25 }, { scale: 0.04 }, { scale: 0.0400000001 }, { scale: '1' }, { scale: NaN }, { scale: 1e8 }, { sheets: [{ scale: 0.3 }] }, { sheets: [{ scale: 1 }, { scale: 1 / 75 }] },
  { layout: { a: { scale: 7 } } }, { layout: { a: { scale: 10 }, b: null } }, { layout: { a: null } }, { sheets: [{}], layout: {} }, { scale: 1, sheets: [{ scale: 5 }], layout: { v: { scale: 1 / 1000 } } },
  { dims: [{ refs: null }] }, { dims: null }, { views: null },
];
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
// a drawing the JS cannot even look at (a null view, a null dimension: the drawing reader has cleaned those away before) is left out
const cases = [];
for (const d of drawings) {
  try { cases.push({ d: enc(d === undefined ? '$undef' : d), uses: { detail: M.usesDetailShapes(d), free: M.usesFreeViews(d), grid: M.usesSheetCopyGrid(d), typed: M.usesTypedScale(d) } }); } catch { /* left out */ }
}
const scales = [10, 5, 2, 1, 0.5, 0.4, 0.2, 0.1, 0.05, 0.04, 1 / 50, 1 / 75, 0.01, 0.005, 0.001, 3, 0, -1, 1e-12, 0.0400000001, '1', null, undefined, NaN, 1e8, 1e7, 0.1 + 1e-10];
const std = scales.map((s) => ({ s: enc(s === undefined ? '$undef' : s), std: M.standardScale(s) }));
const same = [[1, 1], [1, 1 + 1e-10], [1, 1 + 1e-8], [0.04, 1 / 25], [3, 3.0000001], [0, 0]].map(([a, b]) => ({ a, b, same: M.sameScale(a, b) }));
console.log(JSON.stringify({ scales: M.VIEW_SCALES, cases, std, same }));

// Node oracle for hole-shape.js (0.17.0): usesHoleShape, holeShapeProblem, holeShapeAt, holeOutline, holeShapeArea.
//   node tests/oracle_js/hole_shape.mjs <partcraft-0.17.0>/app > tests/data/hole_shape_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : ArrayBuffer.isView(x) ? Array.from(x) : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.message) }; } };
const H = await imp('hole-shape.js');
const out = { consts: { up: H.PRINT_UP, shapes: H.HOLE_SHAPES, tip: H.ROOF_TIP, min: H.ROOF_MIN, max: H.ROOF_MAX, upto: H.ROUND_UP_TO }, uses: [], problem: [], at: [], outline: [], area: [] };
for (const part of [{ features: [] }, { features: [{ type: 'hole' }] }, { features: [{ type: 'hole', printShape: 'teardrop' }] }, { features: [{ type: 'extrude', printShape: 'auto' }] }, { features: [{ type: 'hole', printShape: '' }, { type: 'hole', printShape: 'round' }] }]) out.uses.push({ part, r: tryit(() => H.usesHoleShape(part)) });
const holes = [{}, { printShape: 'round' }, { printShape: 'teardrop' }, { printShape: 'teardrop', kind: 'simple' }, { printShape: 'flatroof', kind: 'simple', taper: 3 }, { printShape: 'auto', kind: 'simple', far: 'cbore' }, { printShape: 'auto', kind: 'simple', far: 'csink' }, { printShape: 'auto', kind: 'simple', far: 'none', roofTip: 59 }, { printShape: 'auto', kind: 'simple', roofTip: 60 }, { printShape: 'auto', kind: 'simple', roofTip: 120 }, { printShape: 'auto', kind: 'simple', roofTip: 121 }, { printShape: 'teardrop', kind: 'simple', roofTip: null }, { printShape: 'teardrop', kind: 'simple', roofTip: 'x' }, { printShape: 'teardrop', kind: 'simple', roofTip: '90' }, { printShape: 'teardrop', kind: 'tapped' }, { printShape: 'teardrop', kind: 'simple', taper: 0 }];
for (const f of holes) out.problem.push({ f, r: tryit(() => H.holeShapeProblem(f)) });
const fr = (n, x, y) => ({ n, x, y });
const frames = [fr([0, 0, 1], [1, 0, 0], [0, 1, 0]), fr([0, 1, 0], [1, 0, 0], [0, 0, -1]), fr([1, 0, 0], [0, 0, -1], [0, 1, 0]), fr([Math.SQRT1_2, Math.SQRT1_2, 0], [0, 0, 1], [-Math.SQRT1_2, Math.SQRT1_2, 0]), fr([Math.SQRT1_2, -Math.SQRT1_2, 0], [1, 1, 0].map((v) => v * Math.SQRT1_2), [0.3, 0.2, 0.9]), fr([0, 0.7071067811865476, 0.7071067811865476], [1, 0, 0], [0, 0.7071067811865476, -0.7071067811865476]), fr([0, 0.8, 0.6], [1, 0, 0], [0, 0.6, -0.8]), fr([0, -1, 0], [1, 0, 0], [0, 0, 1])];
const shapes = ['round', 'teardrop', 'flatroof', 'auto', undefined];
const extras = [{}, { d: 5 }, { d: 20 }, { d: 16 }, { d: 16.0000000001 }, { d: 10, roundUpTo: 8 }, { d: 10, roundUpTo: 12 }, { d: 10, roofTip: 70 }, { d: 10, roofTip: 110 }, { d: 10, roundUpTo: null, roofTip: null }];
for (const ps of shapes) for (const e of extras) for (const [i, frm] of frames.entries()) { const f = { ...(ps ? { printShape: ps } : {}), ...e }; out.at.push({ f, i, frame: frm, r: tryit(() => H.holeShapeAt(f, frm)) }); }
for (const d of [undefined, 3, 8.5]) { const f = { printShape: 'teardrop', d: 12 }; out.at.push({ f, i: 0, frame: frames[0], dArg: d ?? null, r: tryit(() => H.holeShapeAt(f, frames[0], d)) }); }
const sh = [];
for (const shape of ['teardrop', 'flatroof']) for (const tip of [60, 90, 120]) for (const point of [0, 37, -135.5]) sh.push({ shape, why: '', point, tip });
for (const s of sh) for (const d of [2, 5.5]) for (const n of [undefined, 16]) { out.outline.push({ s, d, n: n ?? null, r: tryit(() => H.holeOutline(s, d, n)) }); }
for (const s of [{ shape: 'round', why: 'round', point: 0, tip: 90 }, ...sh]) for (const d of [1, 5.5, 20]) out.area.push({ s, d, r: tryit(() => H.holeShapeArea(s, d)) });
console.log(JSON.stringify(out));

// Oracle for laser/laser-plan.js (0.17.0): plan(job, input) on a set of jobs, each cleaned by cleanJob first (what the app plans),
// and placer / unplacer on a few places. Output: JSON { plans: [{ job, input, out }], places: [...] }.
// usage: JSAPP=<folder holding the 0.17.0 app/> node laser_plan_oracle.mjs > laser_plan_oracle.json   (default folder: partcraft-0.17.0)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || 'partcraft-0.17.0';
const at = (f) => import(pathToFileURL(path.resolve(app, 'app/laser', f)).href);
const M = await at('laser-model.js');
const P = await at('laser-plan.js');
const clean = (v) => JSON.parse(JSON.stringify(v));
const sq = (x, y, w, h) => [{ x, y }, { x: x + w, y }, { x: x + w, y: y + h }, { x, y: y + h }];
const circle = (cx, cy, r) => [{ x: cx - r, y: cy, b: 1 }, { x: cx + r, y: cy, b: 1 }];
const rnd = (() => { let a = 12345; return () => { a = (a * 1664525 + 1013904223) >>> 0; return a / 4294967296; }; })();
const grey = (w, h, f) => Array.from({ length: w * h }, (_, i) => Math.max(0, Math.min(255, Math.round(f(i % w, Math.floor(i / w), w, h)))));
const ramp = (w, h) => grey(w, h, (x, y) => (x + y) * 255 / (w + h - 2));
const rings = (w, h) => grey(w, h, (x, y) => 128 + 127 * Math.sin(((x - w / 2) ** 2 + (y - h / 2) ** 2) / 6));
const noise = (w, h) => grey(w, h, () => rnd() * 255);
const pic = (layer, x, y, w, h, pw, ph, gray) => ({ layer, x, y, w, h, pw, ph, gray });

const shapesA = [
  { layer: 'Cut', loops: [sq(0, 0, 40, 30), sq(8, 8, 10, 8)] },
  { layer: 'Cut', loops: [circle(60, 15, 9)] },
  { layer: 'Cut', loops: [[{ x: 0, y: 40 }, { x: 20, y: 45 }, { x: 40, y: 40 }]], closed: false },
  { layer: 'Score', loops: [sq(2, 2, 36, 26)] },
  { layer: 'Engrave', loops: [[{ x: 5, y: 5 }, { x: 35, y: 25 }], [{ x: 5, y: 25 }, { x: 35, y: 5 }]], closed: false },
  { layer: 'Fill', loops: [sq(0, 50, 20, 12), circle(40, 56, 5)] },
  { layer: 'Fill', loops: [sq(50, 50, 12, 12), sq(53, 53, 6, 6)] },
  { layer: 'Off', loops: [sq(0, 0, 5, 5)] },
];
const L = (name, mode, o = {}) => ({ name, mode, ...o });
const jobOf = (layers, extra = {}) => M.cleanJob({ machine: { bedW: 300, bedH: 200, tol: 0.25 }, layers, ...extra });
const cases = [];
const run = (job, input) => {
  const j = clean(job); const inp = clean(input);
  let out; try { out = clean(P.plan(clean(job), clean(input))); } catch (e) { return; }
  cases.push({ job: j, input: inp, out });
};
const base = () => [L('Cut', 'cut', { speed: 600, power: 80 }), L('Score', 'score'), L('Engrave', 'engrave'), L('Fill', 'fill', { interval: 1, angle: 30 }), L('Off', 'off')];
// plain modes
run(jobOf(base()), { shapes: shapesA });
run(jobOf(base().map((l) => ({ ...l, passes: 2 }))), { shapes: shapesA });
run(jobOf([L('Cut', 'cut'), L('Fill', 'fill', { interval: 2, crosshatch: true, bidirectional: false, overscan: 0 })]), { shapes: shapesA });
run(jobOf([L('Fill', 'fill', { interval: 1.5, angle: 90, overscan: 3 }), L('Cut', 'cut')], { origin: 'drawing' }), { shapes: shapesA });
run(jobOf(base()), { shapes: [] });
run(jobOf(base()), {});
run(jobOf([L('Cut', 'cut', { power: 0 })]), { shapes: shapesA });
run(jobOf([L('Nothing', 'cut'), L('Cut', 'cut')]), { shapes: shapesA });
run(jobOf(base(), { machine: { bedW: 50, bedH: 40, tol: 0.25 } }), { shapes: shapesA });
// leads, pierce, overcut, perforation, tabs
for (const lead of [{ kind: 'arc', length: 3 }, { kind: 'line', length: 2 }]) {
  run(jobOf([L('Cut', 'cut', { leadIn: lead, leadOut: lead, passes: 2 }), L('Score', 'score', { leadIn: lead })]), { shapes: shapesA });
}
run(jobOf([L('Cut', 'cut', { pierce: 0.4, overcut: 1.5, leadIn: { kind: 'line', length: 30 } })]), { shapes: shapesA });
run(jobOf([L('Cut', 'cut', { perf: { cut: 2, skip: 1 } })]), { shapes: shapesA });
run(jobOf([L('Cut', 'cut', { perf: { cut: 2, skip: 1 }, tabs: { count: 3, length: 1 } })]), { shapes: shapesA });
run(jobOf([L('Cut', 'cut', { tabs: { count: 4, length: 1.5 }, passes: 2 })]), { shapes: shapesA });
run(jobOf([L('Cut', 'cut', { tabs: { count: 30, length: 3 } })]), { shapes: shapesA });
run(jobOf([L('Cut', 'cut', { tabs: { count: 2, length: 1 }, kerf: 0.2 })], { tabAt: [{ layer: 'Cut', at: [20, 0] }, { layer: 'Cut', at: [40, 15], off: true }, { layer: 'Cut', at: [0, 15], off: true }] }), { shapes: shapesA });
run(jobOf([L('Cut', 'cut', { tabs: { count: 0, length: 1 } })], { tabAt: [{ layer: 'Cut', at: [20, 0] }, { layer: 'Cut', at: [20, 30] }, { layer: 'Cut', at: [500, 500] }] }), { shapes: shapesA });
// starts
run(jobOf([L('Cut', 'cut')], { starts: [{ layer: 'Cut', at: [40, 30], dir: 'cw' }, { layer: 'Cut', at: [8, 8], dir: 'ccw' }, { layer: 'Cut', at: [60, 24], dir: 'drawn', free: true }, { layer: 'Cut', at: [100, 100], dir: 'cw' }, { layer: 'Cut', at: [40, 30], dir: 'ccw' }] }), { shapes: shapesA });
run(jobOf([L('Cut', 'cut', { kerf: 0.3, leadIn: { kind: 'arc', length: 2 } })], { starts: [{ layer: 'Cut', at: [20, 0], dir: 'cw' }] }), { shapes: shapesA });
// kerf
for (const side of ['auto', 'inside', 'outside', 'none']) run(jobOf([L('Cut', 'cut', { kerf: 0.25, ...(side === 'auto' ? {} : { kerfSide: side }) }), L('Score', 'score')]), { shapes: shapesA });
run(jobOf([L('Cut', 'cut', { kerf: 2 })]), { shapes: [{ layer: 'Cut', loops: [sq(0, 0, 1.5, 1.5), sq(10, 10, 20, 20), sq(12, 12, 3, 3)] }] });
// extra operations
run(jobOf([L('Cut', 'cut', { more: [{ mode: 'score', power: 10 }, { mode: 'engrave' }] }), L('Fill', 'fill', { interval: 2, more: [{ mode: 'cut' }] })]), { shapes: shapesA });
run(jobOf([L('Cut', 'cut', { more: [{ mode: 'score' }, { mode: 'fill', interval: 2 }], together: true }), L('Engrave', 'engrave')]), { shapes: shapesA });
run(jobOf([L('Cut', 'cut'), L('Score', 'score'), L('Engrave', 'engrave'), L('Fill', 'fill', { interval: 2 })], { order: ['Cut', 'Fill', 'Score'] }), { shapes: shapesA });
run(jobOf([L('Cut', 'cut'), L('Score', 'score')], { order: ['Score', 'Cut', 'Cut'] }), { shapes: shapesA });
run(jobOf([L('Cut', 'cut'), L('Score', 'score')], { order: ['Cut'] }), { shapes: shapesA });
// offset fill
run(jobOf([L('Fill', 'offsetfill', { interval: 1.5 }), L('Cut', 'cut')]), { shapes: shapesA });
run(jobOf([L('Fill', 'offsetfill', { interval: 0.01 })]), { shapes: [{ layer: 'Fill', loops: [sq(0, 0, 100, 100)] }] });
run(jobOf([L('Fill', 'offsetfill', { interval: 0.01 })]), { shapes: [{ layer: 'Fill', loops: [sq(0, 0, 1000, 1000)] }], bigFill: ['Fill'] });
run(jobOf([L('Cut', 'cut', { kerf: 2, kerfSide: 'inside' })]), { shapes: [{ layer: 'Cut', loops: [sq(0, 0, 1.5, 1.5), sq(10, 10, 6, 6)] }] });
run(jobOf([L('Cut', 'cut', { kerf: 1, kerfSide: 'inside', tabs: { count: 3, length: 1 } })]), { shapes: [{ layer: 'Cut', loops: [sq(0, 0, 1.5, 1.5), sq(10, 10, 6, 6)] }] });
run(jobOf([L('Fill', 'offsetfill', { interval: 2 })]), { shapes: [{ layer: 'Fill', loops: [[{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 10 }]], closed: false }] });
// pictures
const pics = (m) => ({ shapes: [{ layer: 'Mask', loops: [circle(5, 5, 4)] }, { layer: 'Mask', loops: [[{ x: 0, y: 0 }, { x: 3, y: 3 }]], closed: false }, ...(m ? [] : shapesA.slice(0, 2))], pictures: [pic('Img', 0, 0, 10, 10, 12, 9, ramp(12, 9))] });
for (const dither of ['threshold', 'floyd', 'atkinson', 'bayer', 'gray', 'halftone', 'newsprint']) {
  run(jobOf([L('Img', 'image', { interval: 0.8, dither, levels: 4, minPower: 5 })]), pics(true));
}
run(jobOf([L('Img', 'image', { interval: 0.8, bidirectional: false, overscan: 0, invert: true, skipGap: 0 })]), pics(true));
run(jobOf([L('Img', 'image', { interval: 0.8, angle: 0, dither: 'halftone', lpi: 40, spot: 'diamond', screenAngle: 15 })]), pics(true));
run(jobOf([L('Img', 'image', { interval: 0.8, mask: { layer: 'Mask', side: 'inside', feather: 0 } })]), pics(false));
run(jobOf([L('Img', 'image', { interval: 0.8, mask: { layer: 'Mask', side: 'outside', feather: 2 } })]), pics(false));
run(jobOf([L('Img', 'image', { interval: 0.8, mask: { layer: 'Nope' } })]), pics(true));
run(jobOf([L('Img', 'image', { interval: 0.8, depth: { steps: 3, deep: 'dark', power0: 20, power1: 80, pause: 1 }, passes: 2 })], {}), pics(true));
run(jobOf([L('Img', 'image', { interval: 0.8, depth: { steps: 4, deep: 'light', power0: 20, power1: 80 }, mask: { layer: 'Mask', side: 'inside', feather: 0 } })]), pics(false));
run(jobOf([L('Img', 'image', { interval: 0.8, depth: { steps: 8, deep: 'dark', power0: 10, power1: 90 } })], {}), { shapes: [], pictures: [pic('Img', 0, 0, 10, 10, 8, 8, grey(8, 8, () => 255))] });
run(jobOf([L('Img', 'image', { interval: 0.8, depth: { steps: 3, deep: 'dark', power0: 10, power1: 90 } })], { machine: { zAxis: true, bedW: 300, bedH: 200, tol: 0.25 } }), pics(true));
run(jobOf([L('Cut', 'cut')]), { shapes: shapesA, pictures: [pic('Cut', 0, 0, 10, 10, 4, 4, noise(4, 4))] });
run(jobOf([L('Img', 'image', { interval: 1 })]), { shapes: shapesA, pictures: [pic('Img', 0, 0, 10, 10, 6, 6, noise(6, 6)), pic('Img', 20, 0, 0, 5, 3, 3, noise(3, 3)), pic('Off', 0, 0, 10, 10, 3, 3, noise(3, 3))] });
run(jobOf([L('Img', 'image', { interval: 1 })]), { shapes: [{ layer: 'Img', loops: [sq(0, 0, 5, 5)] }], pictures: [pic('Img', 0, 0, 10, 10, 6, 6, rings(6, 6))] });
// machines: plasma, Z, rotary, frame
run(jobOf(base(), { machine: { kind: 'plasma', bedW: 300, bedH: 200 } }), { shapes: shapesA });
run(jobOf([L('Cut', 'cut', { tabs: { count: 3 }, perf: { cut: 2, skip: 1 }, leadIn: { kind: 'arc', length: 2 } })], { machine: { kind: 'plasma' } }), { shapes: shapesA });
run(jobOf([L('Cut', 'cut', { passes: 3, zOffset: -1, zStep: 2 }), L('Fill', 'fill', { interval: 2, zOffset: 1 })], { machine: { zAxis: true, zMin: -3, zMax: 0.5, bedW: 300, bedH: 200 } }), { shapes: shapesA });
for (const axis of ['x', 'y']) {
  run(jobOf([L('Cut', 'cut'), L('Fill', 'fill', { interval: 2, angle: axis === 'x' ? 0 : 90 }), L('Fill2', 'fill', { interval: 2, crosshatch: true })], { machine: { rotary: { kind: 'chuck', axis, objectDia: 15 }, bedW: 300, bedH: 200 } }), { shapes: [...shapesA, { layer: 'Fill2', loops: [sq(0, 0, 10, 10)] }] });
}
run(jobOf(base()), { shapes: shapesA, frame: { x0: -5, y0: -5, x1: 200, y1: 150 } });
// place and register
for (const pl of [{ dx: 10, dy: 5 }, { turn: 90 }, { turn: 180, dx: 2 }, { turn: 270, dy: -3 }, { turn: 37, dx: 1 }, { turn: 90, dx: 400 }]) {
  run(jobOf([L('Cut', 'cut', { tabs: { count: 2 }, kerf: 0.2 }), L('Fill', 'fill', { interval: 2 })], { place: pl, machine: { bedW: 300, bedH: 200, rotary: undefined } }), { shapes: shapesA });
}
const regs = [{ a1: [0, 0], a2: [100, 0] }, { a1: [0, 0], a2: [100, 0], scale: true }, { a1: [0, 0], a2: [5, 0] }];
const places = [[[10, 10], [110, 10]], [[10, 10], [10, 110]], [[10, 10], [115, 12]], [[10, 10], [10.2, 10]], [[0, 0], [100, 0.2]]];
for (const r of regs) for (const [b1, b2] of places) run(jobOf([L('Cut', 'cut'), L('Fill', 'fill', { interval: 4, angle: 10 })], { register: r }), { shapes: [shapesA[0], shapesA[5]], register: { b1, b2 } });
run(jobOf([L('Cut', 'cut')], { register: regs[0] }), { shapes: [shapesA[0]] });
run(jobOf([L('Cut', 'cut')], { register: regs[0], machine: { rotary: { axis: 'x' } } }), { shapes: shapesA, register: { b1: [1, 1], b2: [101, 1] } });
// hostile
run(jobOf([L('Cut', 'cut')]), { shapes: [{ layer: 'Cut', loops: [[{ x: 1, y: 1 }]] }, { layer: 'Cut', loops: [] }, { layer: 'Cut' }, null, { layer: 'Cut', loops: [[{ x: 0, y: 0 }, { x: 0, y: 0 }, { x: 0, y: 0 }]] }] });
run(jobOf([L('Cut', 'cut', { leadIn: { kind: 'arc', length: 5 }, leadOut: { kind: 'arc', length: 5 }, overcut: 3 })]), { shapes: [{ layer: 'Cut', loops: [sq(0, 0, 4, 4), sq(1, 1, 2, 2), sq(10, 0, 20, 20), sq(12, 2, 4, 4)] }] });
const places2 = [{ dx: 3, dy: 4, turn: 90, cx: 10, cy: 10 }, { turn: 45, cx: 1, cy: 2 }, {}, { turn: -90, cx: 5, cy: 5, dx: 1 }, { turn: 720 }];
const pls = places2.map((p) => { const f = P.placer(p), u = P.unplacer(p); return { p, pts: [[0, 0], [3, 4], [-7, 2.5]].map(([x, y]) => ({ x, y, at: f(x, y), back: u(x, y) })) }; });
console.log(JSON.stringify({ plans: cases, places: pls }));

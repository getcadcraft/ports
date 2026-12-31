// The Node oracle for walk-hands.js (BimCraft 0.17.0). Writes <out-dir>/walk_hands_oracle.json.
// (walk-doors.js, which walk-hands imports, is loaded from the release folder too.)
//   node tests/oracle_js/walk_hands.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { imp, write } from './pure.mjs';
const W = await imp(process.argv[3], 'walk-hands.js');
const flat = (o) => JSON.parse(JSON.stringify(o, (k, v) => (v === Infinity ? '$Inf' : v === -Infinity ? '$-Inf' : typeof v === 'number' && Number.isNaN(v) ? '$NaN' : v instanceof Set ? [...v] : v)));
const out = { arm: [], legs: [], sample: [], mesh: [], closed: [], hand: [], wk: [], read: [], side: [], consts: { ARM: W.ARM, BODY: W.BODY, REACH_NEAR: W.REACH_NEAR, DELAY: W.DELAY, STRIDE: W.STRIDE, SWING: W.SWING } };
// arm
const shoulders = [[0, 1.38, 0], [1, 1.5, -2], [0.2, 1.38, 0.1]];
const targets = [null, [0.3, 1.0, 0.4], [0, 1.38, 0.5], [0, 0.2, 0], [2, 1.4, 0], [0, 1.38, 0], [0, 3, 0], [0.1, 1.38, 0.65], [-0.5, 1.2, 0.2]];
for (const s of shoulders) for (const t of targets) for (const w of [0, 0.3, 1, 2, -1]) for (const rest of [null, [0.1, 0.9, 0.1]]) out.arm.push({ s, t, w, rest, out: flat(W.armPose(s, t, undefined, undefined, w, rest)) });
out.arm.push({ s: [0, 1, 0], t: [0, 0, 0], w: 1, up: 0.5, fore: 0.2, rest: null, out: flat(W.armPose([0, 1, 0], [0, 0, 0], 0.5, 0.2, 1, null)) });
// legs
for (const seq of [[[0.1, 1, 0.016], [0.1, 1, 0.016], [0.05, 0.8, 0.016], [0, 0, 0.016], [0, 0, 0.5], [0, 0, 1]], [[3, 1, 0.016], [-1, 1, 0.016], [0.4, 0.04, 0.016], [0.4, 2, -1]]]) {
  let st = null; const steps = [];
  for (const [moved, speed, dt] of seq) { st = W.legSwing(st ? { ...st } : null, moved, speed, dt); steps.push({ moved, speed, dt, out: flat(st) }); }
  out.legs.push(steps);
}
out.legs.push([{ moved: 0.3, speed: 1, dt: 0.1, out: flat(W.legSwing({ phase: 6.2, amp: 0.3, angle: 0 }, 0.3, 1, 0.1)) }]);
// sampleAt
const smp = [{ t: 100, f: [0, 0, 0], h: 0.1, s: 0, e: 1.6, u: null }, { t: 200, f: [1, 0, 2], h: 3, s: 1, e: 1.5, u: { d: 5, p: [0, 1, 0], st: 'hold', w: 0.5 } }, { t: 300, f: [2, 0, 4], h: -3, s: 2, e: 1.4, u: { d: 5, p: [1, 1, 1], st: 'back', w: 1 } }, { t: 400, f: [3, 0, 6], h: 6, s: 0, e: 1.6, u: null }, { t: 400, f: [4, 0, 7], h: 0, s: 0, e: 1.6, u: { d: 1, p: [0, 0, 0], st: 'reach', w: 0.2 } }];
for (const list of [[], smp.slice(0, 1), smp, smp.slice(1, 3)]) for (const t of [-5, 50, 100, 150, 200, 250, 299.9, 300, 350, 399, 400, 450, NaN]) out.sample.push({ list, t: Number.isNaN(t) ? '$NaN' : t, out: (() => { try { return flat(W.sampleAt(list, t)); } catch (e) { return { threw: true }; } })() });
// doors
const door = { key: 7, cx: 2, cz: 3, ux: 1, uz: 0, len: 0.9, thick: 0.1, y0: 0, y1: 2.1 };
const door2 = { key: 8, cx: -1, cz: 0.5, ux: 0, uz: 1, len: 1.6, thick: 0.2, y0: 0.2, y1: 2.3 };
const door3 = { key: 9, cx: 0, cz: 0, ux: 0.6, uz: 0.8, len: 0.7, thick: 0.05, y0: 0, y1: 2 };
const doors = [door, door2, door3];
for (const d of doors) for (const [x, z] of [[2, 4], [2, 2], [-1, 0], [0, 0], [2.4, 3], [5, 5], [-3, 0.5]]) out.side.push({ d, x, z, side: W.sideOf(d, x, z), along: W.alongOf(d, x, z), across: W.acrossOf(d, x, z) });
const verts = (d, pts) => pts.flat();
const handleMesh = (d, side, up, du) => { const n = [d.uz, -d.ux]; const pts = []; for (const [u, v, y] of [[du, 0.04, up], [du + 0.05, 0.03, up + 0.02], [du - 0.04, 0.045, up - 0.03], [du, 0.04, up + 0.05]]) pts.push([d.cx + d.ux * u + n[0] * side * v, d.y0 + y, d.cz + d.uz * u + n[1] * side * v]); return pts.flat(); };
for (const d of doors) for (const side of [1, -1]) for (const [up, du] of [[1, 0.2], [1, 0], [0.9, -0.3], [0.5, 0.1], [1.1, 0.5], [1.2, 0.35], [1, -0.1]]) { const v = handleMesh(d, side, up, du); out.mesh.push({ d, side, v, out: flat(W.handleOnMesh(d, v, side)) }); }
out.mesh.push({ d: door, side: 1, v: [], out: flat(W.handleOnMesh(door, [], 1)) }, { d: door, side: 1, v: [2, 1, 3.1, 2.1, 1, 3.1, 2.2, 1, 3.1, 1.5, 1, 3.1, 2.5, 1, 3.1], out: flat(W.handleOnMesh(door, [2, 1, 3.1, 2.1, 1, 3.1, 2.2, 1, 3.1, 1.5, 1, 3.1, 2.5, 1, 3.1], 1)) });
const motions = [{ kind: 'swing', leaves: [{ hx: 1.55, hz: 3 }] }, { kind: 'swing', leaves: [{ hx: 2.45, hz: 3 }] }, { kind: 'swing', leaves: [] }, { kind: 'swing', leaves: [{ hx: 2, hz: 3 }] }, { kind: 'double', leaves: [{}, {}] }, { kind: 'slide', leaves: [], slide: { dx: 0.8, dz: 0 } }, { kind: 'slide', leaves: [], slide: { dx: -0.8, dz: 0 } }, { kind: 'slide', leaves: [], slide: { dx: 0, dz: 0 } }, { kind: 'fade', leaves: [] }];
for (const d of doors) for (const m of motions) for (const side of [1, -1]) for (const along of [0, 0.3, -0.3]) for (const hw of [null, [d.cx + 0.2, 1, d.cz], [d.cx - 0.2, 1, d.cz + 0.1]]) out.closed.push({ d, m, side, along, hw, out: flat(W.handleClosed(d, m, side, along, hw)) });
// hand sequences
const runHand = (d0, x, z, locked, frames) => {
  const h = W.createHand(); const steps = []; let door = { ...d0, s: { p: 0, want: true } };
  steps.push({ op: 'use', out: W.useDoor(h, door, x, z, locked), hand: flat(h) });
  for (const [dt, nx, nz, s, gone] of frames) { door = gone ? null : { ...d0, s }; steps.push({ op: 'step', dt, x: nx, z: nz, s: s || null, gone: !!gone, out: W.stepHand(h, dt, door, nx, nz), hand: flat(h) }); }
  return { d: d0, x, z, locked, steps };
};
const f1 = [[0.05, 2, 4, { p: 0, want: true }], [0.05, 2, 4, { p: 0.2, want: true }], [0.05, 2, 4, { p: 0.5, want: true }], [0.05, 2, 4, { p: 0.5, want: false }], [0.4, 2, 4, { p: 0.6, want: false }], [0.1, 2, 4, { p: 1, want: false }], [0.1, 2, 4, { p: 1, want: false }], [0.1, 2, 4, { p: 1, want: false }], [0.1, 2, 4, { p: 1, want: false }], [0.1, 2, 4, { p: 1, want: false }]];
out.hand.push(runHand(door, 2, 4, false, f1), runHand(door, 2, 4, true, f1), runHand(door, 2, 4, false, [[0.05, 2, 4, { p: 0, want: true }], [0.05, 2, 1, { p: 0, want: true }], [0.1, 2, 1, { p: 0, want: true }], [0.1, 2, 1, { p: 0, want: true }], [0.3, 2, 1, { p: 0, want: true }]]), runHand(door, 2, 4, false, [[0.05, 2, 4, { p: 0, want: true }], [0.05, 9, 9, { p: 0, want: true }], [0.2, 9, 9, { p: 0, want: true }], [0.2, 9, 9, null, true], [0.2, 9, 9, null, true]]), runHand(door2, -3, 0.5, true, f1), runHand(door3, 0.3, -0.4, false, [[0.2, 0.3, -0.4, { p: 0, want: true }], [0.1, 0.3, -0.4, { p: 0, want: true }], [0.3, 0.3, -0.4, { p: 0.4, want: true }], [0.4, 0.3, -0.4, { p: 0.4, want: false }], [0.5, 0.3, -0.4, { p: 0.4, want: false }], [0.2, 0.3, -0.4, { p: 0.4, want: false }]]));
// useDoor guards
const g = W.createHand(); const gd = { ...door, s: { p: 1, want: false } };
out.guard = [{ op: 'open locked=false', out: W.useDoor(g, gd, 2, 4, false), hand: flat(g) }, { op: 'open locked=true', out: W.useDoor(g, gd, 2, 4, true), hand: flat(g) }, { op: 'again', out: W.useDoor(g, gd, 2, 4, true), hand: flat(g) }, { op: 'nodoor-state', out: W.useDoor(W.createHand(), { ...door }, 2, 4, false) }];
out.guardStep = [{ out: W.stepHand(W.createHand(), 0.1, door, 2, 4) }];
// wk
for (const a of [{ k: 3, feet: [1.23456, 0, 2.34567], yaw: 1.23456, speed: 1.23456, eye: 1.6789, use: { key: 5, point: [1.0004, 2.9996, 3], st: 'hold', w: 0.12345 } }, { feet: [0, 0, 0] }, { feet: [0, 0] }, { feet: [0, 0, NaN] }, { feet: null, yaw: 1 }, { feet: [1, 2, 3], use: { key: 1, point: [1, 2], st: 'reach', w: 1 } }, { feet: [1, 2, 3], use: null }, { feet: ['1', 2, 3] }, { feet: [1e9, -1e9, 0.0005], speed: -3, eye: 0 }]) out.wk.push({ a: flat(a), out: flat(W.wkBody(a)) });
for (const w of [null, 5, 'x', [], {}, { f: [1, 2, 3], h: 1, e: 1.6 }, { f: [1, 2, 3], h: 1, e: 0.2 }, { f: [1, 2, 3], h: 1, e: 10 }, { f: [1, 2, 3], h: 1, e: 1.6, k: 4, s: 99 }, { f: [1, 2, 3], h: 1, e: 1.6, s: -2 }, { f: [1, 2, 3], h: 1, e: 1.6, s: '3' }, { f: [1, 2, 3], h: 'x', e: 1.6 }, { f: [1.00049, 2, 3.0005], h: 1, e: 1.6, u: { d: '7', p: [1, 2, 3], st: 'hold', w: 2 } }, { f: [1, 2, 3], h: 1, e: 1.6, u: { d: 'z', p: [1, 2, 3], st: 'bogus', w: -1 } }, { f: [1, 2, 3], h: 1, e: 1.6, u: { p: [1, 2, 3] } }, { f: [1, 2, 3], h: 1, e: 1.6, u: { p: [1, 2] } }, { f: [1, 2, 3], h: 1, e: 1.6, u: 5 }, { f: [1, 2, 3], h: 1, e: 1.6, u: [] }, { f: [1, 2, 3], h: 1, e: 1.6, u: { d: 3, p: [1, 2, 3], st: 'tried', w: 0.5 } }, { f: [1, 2, 3, 4], h: 1, e: 1.6 }, { f: [1, 2, 3], h: 1, e: 1.6, k: 'a' }]) out.read.push({ w, out: flat(W.readWk(w)) });
write(process.argv[2] || '.', 'walk_hands_oracle.json', out);

// Node oracle for walk-drive-model.js (BimCraft 0.17.0). The worlds are described in data (boxes, floors, people) and both sides build
// the same ray/floor/people from the description. Writes data/fp22_b2_drive_oracle.json:
//   node tests/fp22_b2_drive_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
import { imp, run, save } from './fp22_b2_lib.mjs';
const D = await imp('walk-drive-model.js');
const mkWorld = (w) => ({
  ray: (from, dir, far) => {
    let best = null;
    for (const b of w.boxes) {
      let t0 = 0, t1 = far, ok = true;
      for (let i = 0; i < 3; i++) {
        const lo = b[i], hi = b[i + 3];
        if (Math.abs(dir[i]) < 1e-12) { if (from[i] < lo || from[i] > hi) { ok = false; break; } }
        else { let a = (lo - from[i]) / dir[i], c = (hi - from[i]) / dir[i]; if (a > c) { const t = a; a = c; c = t; } t0 = Math.max(t0, a); t1 = Math.min(t1, c); if (t0 > t1) { ok = false; break; } }
      }
      if (ok && (best === null || t0 < best)) best = t0;
    }
    return best;
  },
  floor: (x, z, fromY) => { let best = null; for (const f of w.floors) if (x >= f.x0 && x <= f.x1 && z >= f.z0 && z <= f.z1 && f.y <= fromY + 1e-9 && (best === null || f.y > best)) best = f.y; return best; },
  people: () => w.people || [],
});
const worlds = {
  open: { boxes: [], floors: [{ x0: -1000, z0: -1000, x1: 1000, z1: 1000, y: 0 }] },
  wall: { boxes: [[-50, 0, -20, 50, 3, -19]], floors: [{ x0: -1000, z0: -1000, x1: 1000, z1: 1000, y: 0 }] },
  corner: { boxes: [[-50, 0, -30, 50, 3, -29], [8, 0, -50, 9, 3, 50]], floors: [{ x0: -1000, z0: -1000, x1: 1000, z1: 1000, y: 0 }] },
  step: { boxes: [], floors: [{ x0: -1000, z0: -1000, x1: 1000, z1: 1000, y: 0 }, { x0: -1000, z0: -1000, x1: 1000, z1: -15, y: 0.5 }] },
  ramp: { boxes: [], floors: [{ x0: -1000, z0: -1000, x1: 1000, z1: 1000, y: 0 }, { x0: -1000, z0: -20, x1: 1000, z1: -10, y: 0.1 }, { x0: -1000, z0: -30, x1: 1000, z1: -20, y: 0.2 }] },
  edge: { boxes: [], floors: [{ x0: -10, z0: -25, x1: 10, z1: 10, y: 0 }] },
  person: { boxes: [], floors: [{ x0: -1000, z0: -1000, x1: 1000, z1: 1000, y: 0 }], people: [[0, 0, -12]] },
  personNear: { boxes: [], floors: [{ x0: -1000, z0: -1000, x1: 1000, z1: 1000, y: 0 }], people: [[1.2, 0, -0.5], [30, 0, 30]] },
  tight: { boxes: [[-0.9, 0, -1, -0.8, 3, 1], [0.8, 0, -1, 0.9, 3, 1]], floors: [{ x0: -1000, z0: -1000, x1: 1000, z1: 1000, y: 0 }] },
  hole: { boxes: [], floors: [{ x0: -1000, z0: -1000, x1: 1000, z1: 1000, y: 0 }], people: [] },
};
const car = { L: 4.4, W: 1.8, H: 1.5 };
const dimsets = [car, { L: 7, W: 2.5, H: 3, wb: 4 }, { L: 2, W: 1, H: 0.5, wr: 0.1 }, { L: 4, W: 2, H: 1 }, { L: 4.4, W: 1.8 }];
for (const o of dimsets) run('dimsOf', [o], D.dimsOf);
for (const o of [undefined, {}, { x: 1, z: 2, y: 3 }, { x: 1, z: 2, y: 3, yf: 4, h: 0.5, v: -2, steer: 0.1, turn: 7 }, { yf: 2 }]) run('createState', [o], D.createState);
const d = D.dimsOf(car);
const states = [D.createState({}), D.createState({ x: 3, z: -4, h: 0.7 }), D.createState({ x: 1, z: 1, y: 0.2, yf: 0.5, h: -2.1, steer: 0.3 }), D.createState({ x: -2, z: 5, h: 3.14159, steer: -0.5, y: 1, yf: 1 })];
for (const s of states) {
  for (const h of [0, 1, -1, 3.2, 100]) { run('forward', [h], D.forward); run('right', [h], D.right); }
  for (const [u, w, up] of [[0, 0, 0], [2.64, 0.9, 0.5], [-0.8, -0.9, 1], [1, 0, undefined], [4.4, 3, 0]]) run('pointOf', [s, d, u, w, up], D.pointOf);
  for (const [x, z] of [[0, 0], [3, -4], [10, 10], [-3, 4], [0.5, -2.5], [s.x + 1.2, s.z]]) run('vehicleGap', [s, d, x, z], D.vehicleGap);
  for (const ds of [0, 1, -1, 5, -5, 0.001, 20]) run('advance', [s, d, ds], D.advance);
  run('driverSeat', [s, d], D.driverSeat);
}
const stepRun = (worldKey, s0, frames) => {
  const w = mkWorld(worlds[worldKey]), s = D.createState(s0), dims = D.dimsOf(car), out = [];
  for (const [inp, dt] of frames) { const why = D.step(s, inp, dt, w, dims); out.push({ why, s: { ...s } }); }
  return out;
};
const script = (n, inp, dt = 1 / 30) => Array.from({ length: n }, () => [inp, dt]);
const scenes = [
  ['open', {}, [...script(60, { fwd: true }), ...script(30, { fwd: true, right: true }), ...script(30, { back: true, left: true }), ...script(40, { brake: true })]],
  ['open', { h: 1 }, [...script(40, { fwd: true, fast: true }, 0.05), ...script(20, { left: true }, 0.05)]],
  ['wall', { z: 0 }, script(120, { fwd: true, fast: true })], ['wall', { z: -30, h: 3.14159265 }, script(120, { fwd: true })], ['corner', { x: 0, z: 0 }, [...script(80, { fwd: true }), ...script(80, { fwd: true, right: true })]],
  ['step', {}, script(120, { fwd: true })], ['ramp', {}, script(160, { fwd: true })], ['edge', {}, script(200, { fwd: true, fast: true })], ['person', {}, script(120, { fwd: true })], ['personNear', {}, [...script(10, { fwd: true }), ...script(30, { back: true })]],
  ['tight', { z: 3 }, script(60, { fwd: true })], ['open', {}, [[{ fwd: true }, 2], [{ fwd: true }, 0], [{ fwd: true }, -1], [{}, 0.5]]], ['open', { v: 4 }, script(30, {}, 0.1)], ['hole', {}, script(5, { fwd: true })],
];
for (const [wk, s0, frames] of scenes) run('step', [wk, s0, frames], stepRun);
const exitRun = (worldKey, s0, radius) => { const w = mkWorld(worlds[worldKey]); return D.exitSpot(D.createState(s0), D.dimsOf(car), w, radius); };
for (const wk of Object.keys(worlds)) for (const s0 of [{}, { h: 1.5, x: 2, z: 2 }, { h: 3.14159, z: -18 }, { x: 8.5, z: -1 }]) for (const r of [undefined, 0.25, 0.6]) run('exitSpot', [wk, s0, r], exitRun);
// keepTransform: place maps a file point (mm, z up) to viewer metres (x right, y up, z toward the viewer = minus file y), through a matrix and offset
const placeOf = (m, off) => (p) => [0, 1, 2].map((i) => (m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2]) / 1000 + off[i]);
const places = { std: [[[1, 0, 0], [0, 0, 1], [0, -1, 0]], [0, 0, 0]], moved: [[[1, 0, 0], [0, 0, 1], [0, -1, 0]], [10, 0.5, -3]], rot: [[[0.8, 0.6, 0], [0, 0, 1], [-0.6, 0.8, 0]], [1, 2, 3]], flip: [[[-1, 0, 0], [0, 0, 1], [0, -1, 0]], [0, 0, 0]], scaled: [[[2, 0, 0], [0, 0, 2], [0, -2, 0]], [0, 0, 0]] };
const keepRun = (pk, home, to, pts) => { const k = D.keepTransform(home, to, placeOf(...places[pk])); return { deg: k.deg, centre: k.centre, dx: k.dx, dy: k.dy, dz: k.dz, pts: pts.map((p) => k.pt(p)) }; };
const poses = [[D.createState({ x: 1, z: 2, h: 0.2 }), D.createState({ x: 3, z: -1, h: 0.2 })], [D.createState({ x: 1, z: 2, h: 0.2 }), D.createState({ x: 1, z: 2, h: 1.2 })], [D.createState({ x: 0, z: 0, y: 0, yf: 0 }), D.createState({ x: 0, z: 0, y: 1, yf: 1.2 })], [D.createState({ x: 5, z: 5, h: 3 }), D.createState({ x: -5, z: 2, h: -2, y: 0.001, yf: 0.002 })], [D.createState({}), D.createState({})], [D.createState({ h: 0 }), D.createState({ h: 0.0001 })]];
for (const pk of Object.keys(places)) for (const [h, t] of poses) run('keepTransform', [pk, h, t, [[0, 0], [1000, 0], [0, 1000], [-2500, 3300]]], keepRun);
for (const [h, s] of [[poses[0][0], poses[0][1]], [poses[0][0], poses[0][0]], [poses[1][0], poses[1][1]], [D.createState({ x: 1 }), D.createState({ x: 1.005 })], [D.createState({ x: 1 }), D.createState({ x: 1.02 })], [D.createState({ h: 1 }), D.createState({ h: 1.0015 })], [D.createState({ h: 1 }), D.createState({ h: 1.003 })]]) run('movedFrom', [h, s], D.movedFrom);
// presence
for (const [g, s, n] of [['g1', states[0], 0], ['car-7', states[1], 5], ['x', states[2], undefined], ['y', D.createState({ x: 1.23456789, z: -0.00004, h: 2.000049 }), 3]]) run('poseBody', [g, s, n], D.poseBody);
const body = (o = {}) => ({ g: 'v1', n: 2, x: 1, y: 2, yf: 3, z: 4, h: 5, v: 6, steer: 7, turn: 8, ...o });
// readPose is not exported: readDr runs it (as `d`)
for (const p of [body(), body({ n: 'x' }), body({ n: undefined }), body({ g: '' }), body({ g: 'x'.repeat(64) }), body({ g: 'x'.repeat(65) }), body({ g: 5 }), body({ x: '1' }), body({ x: 1e7 }), body({ x: 9999999 }), body({ y: null }), body({ v: -1e7 }), null, 5, 'x', [], {}, { ...body(), extra: 1 }, body({ steer: Infinity })]) run('readDr', [{ k: 1, d: p }], D.readDr);
for (const dr of [null, undefined, 5, {}, { k: 1 }, { k: 2, d: body() }, { d: body({ g: '' }), p: [body(), body({ g: '' }), null, body({ g: 'b' })] }, { k: 'x', p: [body()] }, { k: 3, p: Array.from({ length: 20 }, (_, i) => body({ g: 'v' + i })) }, { k: 4, d: body(), p: 5 }, { p: [] }, { d: 5, p: [5] }, []]) run('readDr', [dr], D.readDr);
for (const [k, driving, parked] of [[1, null, []], [2, body(), [body()]], [undefined, undefined, undefined], [3, null, Array.from({ length: 20 }, (_, i) => i)]]) run('drBody', [{ k, driving, parked }], D.drBody);
run('drBody', [{}], D.drBody);
save('fp22_b2_drive_oracle.json', { worlds, places });

// Node oracle for view-turn.js (0.17.0): the stored choices, the mouse sets, the touchpad rule and the turning maths.
//   node tests/oracle_js/view_turn.mjs <partcraft-0.17.0>/app > tests/data/view_turn_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : x === undefined ? null : x)));
const V = await imp('view-turn.js');
const out = { clean: [], map: [], chord: [], describe: [], pad: [], drag: [], q: [], roll: [], level: [], hold: [], levelKey: [], wheel: [], consts: { sets: V.SETS, actions: V.ACTIONS, steps: V.STEPS, roll: V.ROLL_STEPS, defaults: jn(V.VIEW_DEFAULTS), min: V.SPEED_MIN, max: V.SPEED_MAX, level: V.LEVEL_KEY } };
const views = [undefined, null, 0, 'x', [], {}, { turnStyle: 'free' }, { turnStyle: 'x', turnSpeed: 9, panSpeed: 0.1, zoomSpeed: 2.5 }, { turnSpeed: '2', panSpeed: NaN, zoomSpeed: Infinity }, { turnSpeed: -1, panSpeed: 0.25, zoomSpeed: 4 }, { mouseSet: 'own', ownButtons: { left: 'zoom', middle: 'none', right: 'x' } }, { mouseSet: 'touchpad', ownButtons: 'x' }, { mouseSet: 'nope' }, { ownButtons: null }, { ownButtons: [] },
  { touchTwo: 'turn' }, { touchTwo: 'x' }, { turnStep: 45, rollStep: 90 }, { turnStep: 7, rollStep: 0 }, { turnStep: '5', rollStep: '10' }, { turnStep: 0 }, { aboutSel: true, autoPad: true }, { aboutSel: 1, autoPad: 'yes' }, { fineStep: 0.1 }, { fineStep: 5 }, { fineStep: 0.09 }, { fineStep: 5.1 }, { fineStep: '2' }, { fineStep: null }];
const base2 = { ...V.VIEW_DEFAULTS, turnSpeed: 2, turnStep: 30, ownButtons: { left: 'pan', middle: 'zoom', right: 'orbit' }, aboutSel: true };
for (const v of views) for (const b of [undefined, base2]) out.clean.push({ v: jn(v ?? null), undef: v === undefined, base: b ? jn(b) : null, r: jn(V.cleanView(v, b)) });
const own = { left: 'orbit', middle: 'none', right: 'zoom' };
const prefsList = [undefined, null, {}, { mouseSet: 'partcraft' }, { mouseSet: 'right' }, { mouseSet: 'middle' }, { mouseSet: 'both' }, { mouseSet: 'click' }, { mouseSet: 'touchpad' }, { mouseSet: 'own', ownButtons: own }, { mouseSet: 'own', ownButtons: { left: 'orbit' } }, { mouseSet: 'own', ownButtons: {} }, { mouseSet: 'own' }, { mouseSet: 'bogus' }];
const profiles = [null, undefined, { left: 'pan', middle: 'orbit', right: 'zoom' }, { left: 'orbit' }, {}];
const maps = [];
for (const p of prefsList) for (const pr of profiles) for (const ob of [undefined, 'left', 'middle']) { let r; try { r = jn(V.mouseMap(p, pr, ob)); } catch (e) { r = { threw: String(e.message) }; } out.map.push({ p: jn(p ?? null), undefP: p === undefined, pr: jn(pr ?? null), undefPr: pr === undefined, ob: ob ?? null, r }); if (!r.threw) maps.push(V.mouseMap(p, pr, ob)); }
const uniq = [...new Map(maps.map((m) => [JSON.stringify(m), m])).values()];
for (const m of uniq) { for (let b = 0; b < 9; b++) out.chord.push({ m: jn(m), b, r: V.chordAction(m, b) }); out.describe.push({ m: jn(m), r: jn(V.describe(m)) }); }
out.chord.push({ m: jn(uniq[0]), b: -1, r: V.chordAction(uniq[0], -1) }, { m: jn(uniq[0]), b: 4 + 8, r: V.chordAction(uniq[0], 12) });
out.describe.push({ m: { orbit3d: { left: 'zoom', middle: 'x', right: 'orbit' }, chords: { 'left+right': 'zoom', 'a+b': 'q' }, middleClick: 'center', shiftPan: 'right', pad: true }, r: jn(V.describe({ orbit3d: { left: 'zoom', middle: 'x', right: 'orbit' }, chords: { 'left+right': 'zoom', 'a+b': 'q' }, middleClick: 'center', shiftPan: 'right', pad: true })) });
// the touchpad rule: sequences of events
const w = (t, dx, dy, o = {}) => ({ type: 'wheel', t, deltaX: dx, deltaY: dy, deltaMode: 0, pad: true, down: false, ...o });
const seqs = [[w(0, 1, 2), w(100, 3, 4), w(200, 2, 2)], [w(0, 1, 2), w(1000, 3, 4), w(2500, 2, 2)], [w(0, 1, 2), w(100, 3, 4), w(200, 2, 2), { type: 'middle', t: 300, down: false }], [w(0, 0, 100, { pad: false }), w(10, 0, 120)], [w(0, 1, 2), w(10, 0, 100), w(500, 0, 100), w(520, 0, 100)],
  [w(0, 1, 2), w(100, 3, 4), w(200, 2, 2, { down: true }), { type: 'up', t: 300, down: false }], [w(0, 0, 3, { deltaMode: 1 }), w(10, 1, 2)], [w(0, 0, 0), w(1, 0, 0), w(2, 0, 0)], [w(0, 1, 0, { pad: false }), w(10, 1, 1, { pad: false })], [w(0, 1, 2), w(1, 1, 2), w(2, 1, 2), w(3, 1, 2), w(4, 1, 2), w(100, 0, 60)], [{ type: 'up', t: 5, down: true }, { type: 'middle', t: 6, down: true }], [w(0, NaN, 5), w(5, 0, 50.5), w(9, 0, -75)]];
for (const seq of seqs) { let s = V.padStart(); const steps = []; for (const ev of seq) { s = V.padStep(s, ev); steps.push({ ev: jn(ev), s: jn(s) }); } out.pad.push({ start: jn(V.padStart()), steps }); }
for (const e of [{ deltaMode: 1 }, { deltaMode: 0, deltaX: 0, deltaY: 50 }, { deltaMode: 0, deltaX: 0, deltaY: -100 }, { deltaMode: 0, deltaX: 0, deltaY: 49 }, { deltaMode: 0, deltaX: 0, deltaY: 50.5 }, { deltaMode: 0, deltaX: 1, deltaY: 100 }, { deltaMode: 2 }, {}, { deltaMode: 0, deltaY: 100 }, { deltaMode: 0, deltaX: 0 }]) out.wheel.push({ e, r: V.mouseWheelLike(e) });
for (const ev of [null, undefined, {}, { shiftKey: true, altKey: true }, { shiftKey: true }, { altKey: true }, { shiftKey: true, altKey: true, ctrlKey: true }, { shiftKey: true, altKey: true, metaKey: true }, { shiftKey: 1, altKey: 'x' }]) out.levelKey.push({ ev: jn(ev ?? null), r: V.levelKey(ev), flags: ev ? [!!ev.shiftKey, !!ev.altKey, !!ev.ctrlKey, !!ev.metaKey] : null });
// the maths
const size = { w: 800, h: 600 };
for (const [p, n] of [[[400, 300], [410, 305]], [[400, 300], [400, 300]], [[100, 100], [120, 90]], [[700, 300], [700, 340]], [[790, 590], [770, 599]], [[0, 0], [5, 5]], [[600, 300], [610, 330]], [[500, 100], [520, 100]], [[400, 560], [380, 565]], [[400, 300], [200, 100]]]) for (const sp of [undefined, 1, 0.5, 2]) for (const sz of [size, { w: 300, h: 900 }, { w: 0, h: 0 }]) out.drag.push({ p, n, sz, sp: sp ?? null, r: jn(V.dragTurn(p, n, sz, sp)) });
const vecs = [[0, 0, 0], [1e-16, 0, 0], [0.1, 0, 0], [0, 0.5, 0.2], [1, 2, 3], [-3, 0.1, 0.1], [Math.PI, 0, 0], [0, 0, 2 * Math.PI], [0, 0, 7]];
for (const v of vecs) out.q.push({ op: 'fromVector', v, r: jn(V.qFromVector(v)) });
const qs = vecs.map((v) => V.qFromVector(v)).concat([[0, 0, 0, 1], [0, 0, 0, -1], [0.5, 0.5, 0.5, -0.5], [0, 0, 0, 0]]);
for (const a of qs.slice(0, 6)) for (const b of qs.slice(3, 9)) out.q.push({ op: 'mul', a, b, r: jn(V.qMul(a, b)) });
for (const q of qs) for (const v of [[1, 0, 0], [0, 1, 0], [1, 2, 3], [0, 0, 0]]) out.q.push({ op: 'rotate', q, v, r: jn(V.qRotate(q, v)) });
for (const q of qs) for (const s of [0, 5, 15, 45, 90, -5, NaN, 1.5]) out.q.push({ op: 'snap', q, s: jn(s), r: jn(V.qSnap(q, s)) });
for (const a of [0, 0.1, 0.26, -0.26, 1, 3.14159, -7, 100]) for (const s of [0, 5, 15, 45, 90, -5, NaN]) out.q.push({ op: 'snapAngle', a, s: jn(s), r: jn(V.snapAngle(a, s)) });
for (const [dir, up] of [[[0, 0, -1], [0, 1, 0]], [[1, 0, 0], [0, 1, 0]], [[1, 1, 1], [0, 1, 0]], [[0, -1, 0], [0, 0, -1]], [[0, 0, 1], [0, 0, 1]], [[0, 0, 0], [0, 1, 0]], [[2, -1, 0.5], [0.1, 1, 0.2]]]) for (const deg of [0, 15, -15, 90, 180, 7.5]) out.roll.push({ dir, up, deg, r: jn(V.rollUp(dir, up, deg)) });
for (const [dir, mu] of [[[0, 0, -1], undefined], [[0, -1, 0], undefined], [[0, 1, 0], undefined], [[0, -1, 0.01], undefined], [[0, -1, 0.02], undefined], [[1, 1, 1], undefined], [[0, 0, 1], [0, 0, 1]], [[1, 0, 0], [0, 0, 1]], [[0, 0, 0], undefined], [[0.3, -0.9, 0.1], [0, 1, 0]]]) out.level.push({ dir, mu: mu ?? null, r: jn(V.levelUp(dir, mu)) });
const cams = [{ pos: [0, 0, 10], right: [1, 0, 0], up: [0, 1, 0] }, { pos: [10, 0, 0], right: [0, 0, -1], up: [0, 1, 0] }, { pos: [5, 5, 5], right: [0.7071067811865476, 0, -0.7071067811865476], up: [0, 1, 0] }, { pos: [1, 2, 3], right: [1, 0, 0], up: [0, 0.8, 0.6] }];
for (const P of [[0, 0, 0], [1, 2, 3], [-4, 0.5, 9]]) for (const a of cams) for (const b of cams) out.hold.push({ P, a, b, r: jn(V.holdShift(P, a, b)) });
console.log(JSON.stringify(out));

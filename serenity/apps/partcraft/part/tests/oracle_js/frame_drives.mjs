// Node oracle for frame-drives.js (0.17.0): face list, reach, whole belt centre, cover warnings, drive spot, the new steps and the size text.
// It runs without a catalog, so a message is its language key (the Rust test compares against t(key, vars) of the part catalog).
//   node tests/oracle_js/frame_drives.mjs <partcraft-0.17.0>/app > tests/data/frame_drives_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : ArrayBuffer.isView(x) ? Array.from(x) : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.message) }; } };
const F = await imp('frame-drives.js'), G = await imp('gear-math.js'), Hw = await imp('hardware.js');
const out = { consts: { wide: F.BELT_WIDE, belt: F.BELT_START, gear: F.GEAR_START }, faces: [], reach: [], longest: [], whole: [], cover: [], spot: [], belt: [], gearPair: [], problem: [], size: [] };
const face = (dir, entity, outer, x, o, n) => ({ dir, entity, ...(outer ? { outer: true } : {}), x, o, n });
const members = [{ a: [0, 0, 0], b: [300, 0, 0], length: 300 }, { a: [0, 0, 0], b: [0, 200, 0], length: 200 }, { a: [300, 0, 0], b: [300, 200, 0], length: 200 }];
const info = {
  display: 'EN 30x30', members,
  drive: { feature: 'f1', faces: [[face('+u', 'm0u', false, [1, 0, 0], [0, 0, 0], [0, 1, 0]), face('+v', 'm0v', true, [1, 0, 0], [0, 0, 15], [0, 0, 1]), face('-u', 'm0w', false, [1, 0, 0], [0, 0, 0], [0, -1, 0])], [face('+u', 'm1u', true, [0, 1, 0], [0, 0, 0], [1, 0, 0])], [face('+u', 'm2u', false, [0, 1, 0], [300, 0, 0], [-1, 0, 0]), face('-u', 'm2w', true, [0, 1, 0], [300, 0, 0], [1, 0, 0])]] },
  panels: [{ members: [0, 1], centre: [150, 100, 0] }, { members: [2], centre: [300, 100, 40] }],
  joints: [{ a: 0, b: 1, type: 'bracket', key: '0,0,0/x' }, { a: 0, b: 2, type: 'end', key: '300,0,0/y' }, { a: 1, b: 0, type: 'none', key: '0,200,0/z' }, { a: 2, b: 1, type: 'hidden', key: '300,200,0/q' }, { a: 1, b: 2, type: 'end', key: '0,200,0/z' }, { a: 0, b: 2, type: 'bracket', key: '150,0,0/w' }],
};
const infos = { full: info, noPanels: { ...info, panels: undefined }, noJoints: { ...info, joints: undefined }, noDisplay: { ...info, display: undefined }, display12: { ...info, display: 'slot 12' }, none: undefined, empty: {} };
out.infos = jn(infos);
for (const [k, inf] of Object.entries(infos)) for (let i = 0; i < 4; i++) out.faces.push({ k, i, r: tryit(() => F.faceList(inf, i)) });
const drives = [{ module: 1, teeth: 20, mateTeeth: 40, pitch: 2, centre: 100 }, { module: 2.5, teeth: 17, mateTeeth: 33, pitch: 5, centre: 140 }, { module: 1, teeth: 20, mateTeeth: 20, pitch: 2, centre: 100 }, { module: 1, teeth: 16, mateTeeth: 60, pitch: 3, centre: 90 }, { module: 1, teeth: 20, mateTeeth: 0, pitch: 2, centre: 100 }, { module: 1, teeth: 20, mateTeeth: 20.5, pitch: 2, centre: 100 }, { module: 1, teeth: 20, mateTeeth: 20, pitch: 2 }, { teeth: 20, mateTeeth: 20, pitch: 2, centre: 5 }, { teeth: 20, mateTeeth: 20, pitch: 2, centre: 1e4 }];
for (const kind of ['gear', 'belt']) for (const n of drives) out.reach.push({ kind, n, r: tryit(() => F.driveReach(kind, n)) });
for (const [k, inf] of [['full', info], ['none', undefined]]) for (const i of [0, 1, 5]) for (const d of [0, 100, 290, 400]) for (const r2 of [undefined, 0, 12]) out.longest.push({ k, i, d, r2: r2 ?? null, r: tryit(() => F.longestCentre(inf, i, d, r2)) });
for (const [t1, t2, p, w] of [[20, 20, 2, undefined], [20, 20, 2, 100], [20, 40, 2, 80], [16, 16, 3, 40], [20, 20, 2, 1000], [0, 20, 2, 100], [20, 0, 2, 100], [20, 20.5, 2, 100], [20, 20, 0, 100], [60, 60, 5, 400]]) out.whole.push({ t1, t2, p, w: w ?? null, r: tryit(() => F.wholeCentre(t1, t2, p, w)) });
for (const [k, inf] of [['full', info], ['noPanels', infos.noPanels], ['noJoints', infos.noJoints], ['noDisplay', infos.noDisplay], ['display12', infos.display12]]) for (const i of [0, 1, 2]) for (let fi = 0; fi < inf.drive.faces[i].length; fi++) for (const [from, to] of [[0, 300], [0, 10], [50, 100], [140, 160], [250, 300], [-20, 5], [290, 330], [100, 100]]) out.cover.push({ k, i, fi, from, to, r: tryit(() => F.coverAt(inf, i, inf.drive.faces[i][fi], from, to)) });
const reaches = [null, { centre: 100, r1: 20, r2: 20 }, { centre: 250, r1: 10, r2: 10 }, { centre: 60, r1: 8, r2: 12 }, { centre: 300, r1: 0, r2: 0 }];
for (const [k, inf] of [['full', info], ['none', undefined], ['noPanels', infos.noPanels]]) for (const i of [0, 1, 2, 3]) for (const dir of ['+u', '+v', '-u', '-v']) for (const d of [0, 30, 120, 299.9999999, 300, 301, -1, NaN, Infinity]) for (const [ri, r] of reaches.entries()) if (ri < 3 || d === 30) out.spot.push({ k, i, dir, d: Number.isNaN(d) ? 'NaN' : d === Infinity ? 'Inf' : d, ri, r: tryit(() => F.driveSpot(inf, i, d, dir, r)) });
const spots = [{ plane: { kind: 'face', feature: 'f1', face: 'side', entity: 'e~' }, at: [20, 0], angle: 0, warnings: [] }, { plane: { kind: 'base', name: 'top' }, at: [5, 6], angle: 90 }];
for (const s of spots) for (const n of [F.BELT_START, { teeth: 16, mateTeeth: 32, pitch: 3, centre: 80 }]) { out.belt.push({ s, n, r: tryit(() => F.newBeltDrive(s, n)) }); out.gearPair.push({ s, n: { module: 1.5, teeth: 18, mateTeeth: 36, width: 10 }, r: tryit(() => F.newGearPair(s, { module: 1.5, teeth: 18, mateTeeth: 36, width: 10 })) }); }
const sizes = [{}, { module: 1, teeth: 20 }, { module: '2.50012', teeth: 20, starts: 2, od: 33.3333333, pitch: 2, length: 123.456, width: 8, bore: 5, seat: 6.35 }, { length: 100 }, { length: '12.34' }, { teeth: 0 }, { module: 0 }, { bore: 5.0005, seat: 1e-4 }, { starts: 1 }, { width: 8.0004 }];
for (const s of sizes) out.size.push({ s, r: tryit(() => F.driveSizeText({ size: s })) });
const GD = await imp('gear.js');
const mk = (extra) => ({ ...GD.GEAR_DEFAULTS.gear('spur'), module: 1, teeth: 20, mate: 40, width: 8, bore: 5, pair: true, ...extra });
for (const p of [mk({}), mk({ teeth: 3 }), mk({ mate: 3 }), mk({ module: 0 }), mk({ bore: 100 }), mk({ width: 0 }), mk({ mate: 4 }), mk({ teeth: 1000, mate: 1000 }), mk({ pressure: 50 }), mk({ backlash: -1 }), mk({ helix: 80 })]) { const bad = G.gearProblem(p), bad2 = G.gearProblem({ ...p, teeth: p.mate }); out.problem.push({ kind: 'gear', props: p, key: jn(bad || bad2 || null), r: tryit(() => F.driveProblem('gear', p)) }); }
const bp = F.newBeltDrive(spots[0], F.BELT_START);
for (const extra of [{}, { beltTeeth: 3 }, { mateTeeth: 3 }, { beltPitch: 0 }, { width: 0 }, { centreDist: 1 }, { mateTeeth: 400 }, { beltTeeth: 20.5 }, { bore: 50 }, { toothFit: -3 }]) { const props = { ...bp, ...extra }; out.problem.push({ kind: 'belt', props, r: tryit(() => F.driveProblem('belt', props)), hp: jn(Hw.hardwareProblem(props)) }); }
console.log(JSON.stringify(out));

// Node oracle for pulley.js (0.17.0).
//   node tests/pulley_oracle.mjs <partcraft-0.17.0>/app > tests/data/pulley_oracle.json
// (A JSON null or a string where a number belongs is JS coercion, not compared: the Rust reads such a field as NaN.)
// The screws table is hardware.js's SCREWS and its shaft lists, which this script reads from the module.
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const P = await import(new URL('pulley.js', appDir).href);
const H = await import(new URL('hardware.js', appDir).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const pos = (v) => Number.isFinite(v) && v > 0, nn = (v) => Number.isFinite(v) && v >= 0;
const D = { ...P.PULLEY_DEFAULTS, wall: 1.2 };
const T = { ...D, groove: 'teeth', grooveDepth: 0.8, bore: 5, flat: 4.5, hubOd: 10, collarD: 16 };
const C = { ...T, toothForm: 'curved', ...P.PULLEY_PROFILES.c2, beltTeeth: 24 };
const feats = [
  D, { ...D, groove: 'round' }, { ...D, groove: 'round', grooveDepth: 1 }, { ...D, vAngle: 5 }, { ...D, vAngle: 160 }, { ...D, vAngle: 170, vTop: 30, grooveDepth: 6 }, { ...D, od: 0 }, { ...D, od: 12, grooveDepth: 6 },
  { ...D, collar: 'one' }, { ...D, collar: 'both', collarD: 50 }, { ...D, collar: 'both', collarD: 5 }, { ...D, collar: 'one', collarD: 10, hubOd: 12 },
  { ...D, shaft: 'd' }, { ...D, shaft: 'd', flat: 9 }, { ...D, shaft: 'hex' }, { ...D, shaft: 'spline' }, { ...D, shaft: 'spline', splines: 3 }, { ...D, shaft: 'spline', splineRoot: 9 }, { ...D, shaft: 'hex', boreTurn: 400 }, { ...D, shaft: 'd', boreTurn: 30 },
  { ...D, setScrew: 'typed' }, { ...D, setScrew: 'tap', screw: 'M3' }, { ...D, setScrew: 'tap', screw: 'M99' }, { ...D, setScrew: 'typed', setH: 100 }, { ...D, setScrew: 'typed', hubLen: 0 }, { ...D, setScrew: 'typed', setD: 0 }, { ...D, setScrew: 'typed', setH: 0.1 },
  { ...D, hubLen: 8, hubOd: 8 }, { ...D, hubOd: 100 }, { ...D, hubLen: -1 }, { ...D, bore: 0 }, { ...D, bore: 40 }, { ...D, clearance: -1 }, { ...D, groove: 'x' }, { ...D, centre: 'x' }, { ...D, collar: 'x' }, { ...D, shaft: 'x' }, { ...D, setScrew: 'x' },
  { ...D, centre: 'bearing' }, { ...D, centre: 'bearing', lipW: 12 }, { ...D, centre: 'bearing', seatD: 60 }, { ...D, centre: 'bearing', seatW: 15 }, { ...D, centre: 'bearing', seatD: 0 }, { ...D, centre: 'bearing', collar: 'one', collarD: 30 },
  { ...D, groove: 'round', ropeD: 30 }, { ...D, vTop: 30 }, { ...D, width: 0 }, { ...D, wall: 20 }, { ...D, width: 10, vTop: 9 },
  T, { ...T, toothForm: 'flat' }, { ...T, toothForm: 'flat', toothAngle: 70 }, { ...T, toothForm: 'flat', grooveBottomW: 0 }, { ...T, beltTeeth: 9 }, { ...T, beltTeeth: 201 }, { ...T, beltTeeth: 20.5 }, { ...T, beltTeeth: 60 }, { ...T, beltTeeth: 10 }, { ...T, beltPitch: 5, beltTeeth: 10, toothR: 3 },
  { ...T, toothR: 5 }, { ...T, pitchOffset: 20 }, { ...T, toothFit: -1 }, { ...T, grooveDepth: 9 }, { ...T, collar: 'one', collarD: 10 }, { ...T, collar: 'both', collarD: 18 }, { ...T, toothForm: 'wavy' }, { ...T, centre: 'bearing' }, { ...T, bore: 11 },
  { ...T, toothR: 0.3, grooveDepth: 0.4 }, { ...T, toothR: 1.2, grooveDepth: 0.5, beltTeeth: 14 },
  C, { ...C, beltTeeth: 40 }, { ...C, curveR: 5 }, { ...C, flankR: 0.2 }, { ...C, grooveDepth: 0.3 }, { ...C, grooveDepth: 5 }, { ...C, tipR: 0 }, { ...C, tipR: 2 }, { ...C, toothFit: 0.2 }, { ...C, toothFit: 1.5 }, { ...C, ...P.PULLEY_PROFILES.c3, beltTeeth: 30 }, { ...C, pitchOffset: 0.9 },
  { ...T, mateTeeth: 30, drive: true }, { ...T, mateTeeth: 30, drive: true, driveFit: 'belt' }, { ...T, mateTeeth: 30, drive: true, beltForm: 'plain' }, { ...T, mateTeeth: 30, drive: true, centreDist: 20 }, { ...T, mateTeeth: 30, drive: true, centreDist: 37.3 }, { ...T, mateTeeth: 5, drive: true }, { ...T, mateTeeth: 30, drive: true, beltT: 0.5 }, { ...T, mateTeeth: 30, drive: true, width: 2.2, toothFit: 0.5 }, { ...T, mateTeeth: 30, drive: true, driveFit: 'zz' }, { ...T, mateTeeth: 30, drive: true, mateBore: 40 },
  { ...T, mateTeeth: 30, drive: true, collar: 'one', collarD: 16, centreDist: 22 }, { ...T, mateTeeth: 30, drive: false }, { ...T, mateTeeth: 12, centreDist: 30 }, { ...T, mateTeeth: 12, centreDist: 5 }, { ...T, mateTeeth: 12.5 }, { ...T, mateTeeth: 300 }, { ...T, mateTeeth: 30, drive: true, collar: 'both', collarD: 18 },
  { ...D, vAngle: NaN }, { ...D, wall: undefined },
];
const screws = H.SCREWS;
const out = [];
for (const [i, f] of feats.entries()) {
  const c = { i, f: jn(f) };
  const t = (fn) => { try { return jn(fn()); } catch (e) { return { threw: String(e.message) }; } };
  c.problem = t(() => P.pulleyProblem(f, pos, nn, screws, H.PULLEY_SHAFTS, H.KNOB_SCREWS));
  c.geometry = t(() => P.pulleyGeometry(f, screws));
  c.facts = t(() => P.pulleyFacts(f, screws));
  c.tooth = t(() => P.toothGroove(f));
  c.belt = t(() => P.beltFacts(f));
  c.drive = t(() => P.driveFacts(f));
  c.mate = t(() => P.matePulley(f));
  c.profile = t(() => P.profileOf(f));
  c.turn = t(() => [P.pulleyTurnOf({ ...f, type: 'hardware', kind: 'pulley' }), P.pulleyTurned({ ...f, type: 'hardware', kind: 'pulley' })]);
  c.shows = t(() => P.PULLEY_FIELDS.concat(['ropeD', 'toothR', 'other']).map((k) => P.pulleyShows(f, k)));
  if (f.toothForm === 'curved') {
    c.range = t(() => P.curveDepthRange(f));
    const Ro = (f.beltTeeth * f.beltPitch / Math.PI) / 2 - f.pitchOffset;
    c.chain = t(() => P.curveChain(Ro, f));
    c.chain2 = t(() => P.curveChain(Ro, f, 1.1));
  }
  out.push(c);
}
const sw = (name, from, f, arg) => { const g = { ...f }; P[name](g, arg); return jn(g); };
const switches = [];
for (const f of [D, T, { ...D, bore: 5, flat: 4.5, hubOd: 10, collarD: 16 }, { ...T, bore: 8 }, C, { ...T, toothForm: 'curved' }, { ...C, curveR: 0.6 }]) {
  for (const v of ['teeth', 'v', 'round']) switches.push({ op: 'groove', f: jn(f), v, out: sw('pulleyGrooveSwitch', 0, f, v) });
  for (const v of ['curved', 'round', 'flat']) switches.push({ op: 'form', f: jn(f), v, out: sw('pulleyFormSwitch', 0, f, v) });
  for (const v of ['c2', 'c3', 'typed']) switches.push({ op: 'profile', f: jn(f), v, out: sw('pulleyProfileSet', 0, f, v) });
}
const parts = [{ features: [] }, { features: [{ type: 'hardware', kind: 'pulley' }] }, { features: [{ type: 'hardware', kind: 'pulley', drive: true }, { type: 'box' }] }, { features: [{ type: 'hardware', kind: 'pulley', groove: 'teeth' }] }, { features: [{ type: 'hardware', kind: 'knob', drive: true }] }]
  .map((p) => ({ p, out: [P.usesPulley(p), P.usesBeltDrive(p), P.usesPulleyTeeth(p)] }));
const bl = [[10, 10, 30], [10, 20, 30], [5, 25, 31], [10, 20, 100]].map(([a, b, c]) => ({ a, b, c, out: P.beltLength(a, b, c) }));
console.log(JSON.stringify({ cases: out, switches, parts, bl, defaults: jn(P.PULLEY_DEFAULTS), curve: jn(P.PULLEY_CURVE_DEFAULTS), profiles: jn(P.PULLEY_PROFILES), consts: jn({ G: P.PULLEY_GROOVES, F: P.PULLEY_FORMS, T: P.PULLEY_TEETH, C: P.PULLEY_CENTRES, CO: P.PULLEY_COLLARS, N: P.PULLEY_NUMBERS, DF: P.PULLEY_DRIVE_FITS, BF: P.PULLEY_BELT_FORMS, FI: P.PULLEY_FIELDS, K: P.PULLEY_PROFILE_KEYS, J: P.CURVE_JOIN, CH: P.PULLEY_PROFILES_CHECKED }) }));

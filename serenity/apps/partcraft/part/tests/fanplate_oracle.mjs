// Node oracle for fanplate.js (0.17.0): a list of { fn, i (index into feats), arg, out }.
//   node tests/fanplate_oracle.mjs <partcraft-0.17.0>/app > tests/data/fanplate_oracle.json
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const F = await import(new URL('fanplate.js', appDir).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const pos = (v) => Number.isFinite(v) && v > 0, nn = (v) => Number.isFinite(v) && v >= 0;
const calls = [], feats = [], seen = new Map();
const idOf = (f) => { const k = JSON.stringify(f); if (!seen.has(k)) { seen.set(k, feats.length); feats.push(jn(f)); } return seen.get(k); };
const call = (fn, f, arg) => {
  let out;
  try { out = jn({ fanplateProblem: () => F.fanplateProblem(f, pos, nn), fanplateShows: () => F.fanplateShows(f, arg), fanSizes: () => F.fanSizes(f), fanblankGeometry: () => F.fanblankGeometry(f), fanblankFacts: () => F.fanblankFacts(f),
    plateHole: () => F.plateHole(f), plateSquares: () => F.plateSquares(f), plateHoles: () => F.plateHoles(f), monitorFacts: () => F.monitorFacts(f) }[fn]()); } catch (e) { out = { threw: String(e.message) }; }
  calls.push({ fn, i: idOf(f), arg: jn(arg), out });
};
const bases = [];
for (const k of F.FANPLATE_KINDS) bases.push({ kind: k, wall: 1.2, ...F.FANPLATE_DEFAULTS[k] });
for (const frame of F.FAN_SIZES) { bases.push({ kind: 'fanmount', wall: 1.2, ...F.FANPLATE_DEFAULTS.fanmount, frame }, { kind: 'fanblank', wall: 1.2, ...F.FANPLATE_DEFAULTS.fanblank, frame }); }
for (const grille of ['round', 'rings', 'bars', 'hex', 'x']) for (const guard of [0, 3]) bases.push({ kind: 'fanmount', wall: 1.2, ...F.FANPLATE_DEFAULTS.fanmount, grille, guard });
for (const squares of ['75', '100', 'both', 'x']) for (const r of [0, 5, 60]) bases.push({ kind: 'monitorplate', wall: 1.2, ...F.FANPLATE_DEFAULTS.monitorplate, squares, radius: r });
bases.push({ kind: 'fanmount', wall: 1.2, ...F.FANPLATE_DEFAULTS.fanmount, op: 'new' }, { kind: 'fanblank', wall: 1.2, ...F.FANPLATE_DEFAULTS.fanblank, op: 'cut' }, { kind: 'monitorplate', wall: 1.2, ...F.FANPLATE_DEFAULTS.monitorplate, op: 'cut' }, { kind: 'fanmount', wall: 1.2, ...F.FANPLATE_DEFAULTS.fanmount, frame: 81 });
const heads = bases.slice(0, 3);
const feats2 = [];
for (const f of bases) {
  feats2.push(f);
  if (heads.includes(f)) for (const k of Object.keys(f).filter((x) => typeof f[x] === 'number')) for (const x of [0, -1, 0.5, 2, 10, 100, NaN]) feats2.push({ ...f, [k]: x });
}
for (const f of feats2) for (const fn of ['fanplateProblem', 'fanSizes', 'fanblankGeometry', 'fanblankFacts', 'plateHole', 'plateSquares', 'plateHoles', 'monitorFacts']) call(fn, f);
for (const f of bases) for (const k of ['rib', 'air', 'cell', 'guard', 'holeD', 'zzz']) call('fanplateShows', f, k);
const holes = [0, 1, 32, 75.5, -4, NaN].map((s) => ({ s, out: jn(F.fanHoles(s)) }));
const consts = jn({ FAN_FRAMES: F.FAN_FRAMES, FAN_SIZES: F.FAN_SIZES, FAN_GRILLES: F.FAN_GRILLES, PLATE_SQUARES: F.PLATE_SQUARES, FANPLATE_KINDS: F.FANPLATE_KINDS, MONITOR_HOLE: F.MONITOR_HOLE, GUARD_MAX: F.GUARD_MAX, FANPLATE_DEFAULTS: F.FANPLATE_DEFAULTS, FANPLATE_FIELDS: F.FANPLATE_FIELDS });
console.log(JSON.stringify({ consts, holes, feats, calls }));

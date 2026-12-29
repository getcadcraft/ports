// Node oracle for cable-parts.js and cable-path.js (0.17.0): many channels, chains and paths, answered by the JS.
//   node tests/cable_parts_oracle.mjs <partcraft-0.17.0>/app > tests/data/cable_parts_oracle.json
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const C = await import(new URL('cable-parts.js', appDir).href);
const P = await import(new URL('cable-path.js', appDir).href);
const H = await import(new URL('hardware.js', appDir).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const pos = (v) => Number.isFinite(v) && v > 0, nn = (v) => Number.isFinite(v) && v >= 0;
const S = H.SCREWS;
const feats = [], seen = new Map(), calls = [];
const idOf = (f) => { const k = JSON.stringify(f); if (!seen.has(k)) { seen.set(k, feats.length); feats.push(jn(f)); } return seen.get(k); };
const call = (fn, f, arg) => {
  let out;
  try {
    const plan = () => C.channelPlan(f);
    out = jn({
      channelProblem: () => C.channelProblem(f, pos, nn), chainProblem: () => C.chainProblem(f, pos, nn, S), channelPlan: plan, channelArms: () => C.channelArms(f), channelSpan: () => C.channelSpan(f), lidFacts: () => C.lidFacts(f),
      endFacts: () => C.endFacts(f, S), chainFacts: () => C.chainFacts(f), chainFactsEnds: () => C.chainFacts(f, S), chainPose: () => C.chainPose(f, arg), cableShows: () => C.cableShows(f, arg), chainEnded: () => C.chainEnded(f),
      pathOf: () => P.pathOf(f.path), pathAt: () => P.pathAt(P.pathOf(f.path), arg), pathStations: () => P.pathStations(P.pathOf(f.path), 0, P.pathOf(f.path).total, arg), pathPlanar: () => P.pathPlanar(P.pathOf(f.path)),
      pathSpan: () => { const pp = P.pathOf(f.path); return P.pathSpan(pp, arg[0] * pp.total, arg[1] * pp.total, arg[2], arg[3]); }, pathPieces: () => P.pathPieces(f, plan()), pathRoom: () => P.pathRoom(f, plan()),
      leastRadius: () => P.leastRadius(f, plan(), arg), pathProblem: () => P.pathProblem(f, plan()), goodRows: () => P.goodRows(f.path), rollOf: () => P.rollOf(arg),
    }[fn]());
  } catch (e) { out = { threw: String(e.message) }; }
  calls.push({ fn, i: idOf(f), arg: jn(arg), out });
};
const CH = { kind: 'cablechannel', op: 'new', width: 20, height: 15, wall: 2, baseT: 2.4, baseStyle: 'screw', hole: 3.4, thick: 1.2, skirtH: 6, hook: 0.6, clearance: 0.2, length: 40, gap: 4, fitting: 'straight', run: 200, bed: 220, pieceLen: 0, tongue: 10, allow: 4, lid: true };
const paths = {
  default: P.PATH_DEFAULT, straight: [{ len: 100, angle: 0, radius: 30, dir: 'left' }], one: [{ len: 60, angle: 90, radius: 30, dir: 'left' }], long: [{ len: 400, angle: 0, radius: 30, dir: 'up' }], longbend: [{ len: 300, angle: 90, radius: 40, dir: 'left' }, { len: 300, angle: 0, radius: 40, dir: 'left' }],
  up: [{ len: 50, angle: 90, radius: 40, dir: 'up' }, { len: 50, angle: 0, radius: 40, dir: 'up' }], down: [{ len: 50, angle: 90, radius: 40, dir: 'down' }, { len: 50, angle: 0, radius: 40, dir: 'up' }], typed: [{ len: 40, angle: 60, radius: 40, dir: 45 }, { len: 40, angle: 60, radius: 40, dir: -30 }, { len: 40, angle: 0, radius: 40, dir: 'left' }],
  loop: [{ len: 20, angle: 270, radius: 25, dir: 'left' }, { len: 100, angle: 0, radius: 25, dir: 'left' }], cross: [{ len: 20, angle: 180, radius: 25, dir: 'left' }, { len: 20, angle: 180, radius: 25, dir: 'left' }, { len: 60, angle: 0, radius: 25, dir: 'left' }], tight: [{ len: 20, angle: 90, radius: 5, dir: 'left' }],
  zero: [{ len: 20, angle: 90, radius: 0, dir: 'left' }], big: [{ len: 20, angle: 300, radius: 40, dir: 'left' }], empty: [], notarray: 5, badrow: [{ len: 'a', angle: 0, radius: 1, dir: 'left' }], baddir: [{ len: 10, angle: 0, radius: 1, dir: 'sideways' }], zerolen: [{ len: 0, angle: 0, radius: 0, dir: 'left' }],
  helix: [{ len: 10, angle: 200, radius: 40, dir: 'left' }, { len: 10, angle: 200, radius: 40, dir: 'up' }, { len: 10, angle: 0, radius: 40, dir: 'left' }], many: Array.from({ length: 41 }, () => ({ len: 10, angle: 0, radius: 30, dir: 'left' })), huge: [{ len: 2e5, angle: 0, radius: 30, dir: 'left' }],
  headless: [{ len: 0, angle: 90, radius: 40, dir: 'left' }, { len: 150, angle: 0, radius: 40, dir: 'left' }], endbend: [{ len: 150, angle: 0, radius: 40, dir: 'left' }, { len: 0, angle: 90, radius: 40, dir: 'left' }], s: [{ len: 120, angle: 90, radius: 40, dir: 'left' }, { len: 80, angle: 90, radius: 40, dir: 'right' }, { len: 120, angle: 0, radius: 40, dir: 'right' }],
};
const channels = [CH, { ...CH, baseStyle: 'flat' }, { ...CH, fitting: 'corner' }, { ...CH, fitting: 'tee' }, { ...CH, fitting: 'x' }, { ...CH, baseStyle: 'x' }, { ...CH, lid: false }, { ...CH, pieceLen: 80 }, { ...CH, run: 1000, pieceLen: 50 }, { ...CH, run: 20 }, { ...CH, length: 10, fitting: 'corner' }, { ...CH, length: 300, fitting: 'corner', bed: 120 }, { ...CH, length: 300, fitting: 'tee', bed: 120 }];
for (const [name, rows] of Object.entries(paths)) for (const [lid, style] of [[true, 'screw'], [true, 'flat'], [false, 'screw']]) for (const extra of [{}, { pieceLen: 90, bed: 150 }]) channels.push({ ...CH, fitting: 'path', path: rows, lid, baseStyle: style, ...extra });
channels.push({ ...CH, fitting: 'path', path: P.PATH_DEFAULT, pathLid: 'on' }, { ...CH, fitting: 'path', path: P.PATH_DEFAULT, pathLid: 'x' }, { ...CH, fitting: 'path', path: P.PATH_DEFAULT, pathLid: 'beside' });
const nums = ['width', 'height', 'wall', 'baseT', 'hole', 'thick', 'skirtH', 'hook', 'clearance', 'length', 'gap', 'run', 'bed', 'pieceLen', 'tongue', 'allow'];
const muts = [];
for (const k of nums) for (const x of [0, -1, 0.5, 3, 60, 1e3, NaN]) muts.push({ ...CH, [k]: x });
for (const k of nums) for (const x of [0, 1, 30]) muts.push({ ...CH, fitting: 'corner', [k]: x }, { ...CH, fitting: 'path', path: P.PATH_DEFAULT, [k]: x });
const chans = channels.concat(muts);
const CN = { kind: 'cablechain', op: 'new', width: 15, height: 10, wall: 1.6, pitch: 0, bend: 40, pin: 4, clearance: 0.3, layer: 0.1, links: 12 };
const chains = [CN, { ...CN, links: 2 }, { ...CN, links: 60 }, { ...CN, links: 61 }, { ...CN, links: 1.5 }, { ...CN, pitch: 20 }, { ...CN, ends: 'none' }, { ...CN, ends: 'both', ...C.CHAIN_END_DEFAULTS }, { ...CN, ends: 'fixed', ...C.CHAIN_END_DEFAULTS, endCover: true },
  { ...CN, ends: 'moving', ...C.CHAIN_END_DEFAULTS, endScrew: 'M4', width: 30, wall: 3 }, { ...CN, ends: 'both', ...C.CHAIN_END_DEFAULTS, endCover: true, width: 30, wall: 3, endLen: 20 }, { ...CN, ends: 'x', ...C.CHAIN_END_DEFAULTS }, { ...CN, ends: 'both', ...C.CHAIN_END_DEFAULTS, endScrew: 'M5' },
  { ...CN, ends: 'both', ...C.CHAIN_END_DEFAULTS, width: 30, wall: 3, endCover: true, coverT: 1 }, { ...CN, ends: 'both', ...C.CHAIN_END_DEFAULTS, width: 30, wall: 3, endLen: 5 }, { ...CN, ends: 'both', ...C.CHAIN_END_DEFAULTS, width: 30, wall: 3, coverT: 0 }];
for (const k of ['width', 'height', 'wall', 'pitch', 'bend', 'pin', 'clearance', 'layer', 'links']) for (const x of [0, -1, 0.05, 2, 5, 20, 100, NaN]) chains.push({ ...CN, [k]: x });
for (const k of ['width', 'wall', 'endLen', 'coverT', 'clearance', 'height']) for (const x of [0, 1, 3, 12, 30, 60, NaN]) chains.push({ ...CN, ends: 'both', ...C.CHAIN_END_DEFAULTS, endCover: true, width: 30, wall: 3, [k]: x });
for (const f of chans) { call('channelProblem', f); }
for (const f of chans.slice(0, 13).concat(muts.filter((_, i) => i % 9 === 0))) for (const fn of ['channelPlan', 'channelArms', 'channelSpan', 'lidFacts']) call(fn, f);
for (const f of chans.filter((x) => x.fitting === 'path')) { for (const fn of ['pathProblem', 'pathPieces']) { if (fn === 'pathPieces' && Array.isArray(f.path) && f.path.some((r) => r.len > 1e4)) continue; call(fn, f); } }
for (const f of chans.slice(0, 13).concat(channels.filter((x) => x.fitting === 'path').slice(0, 60))) for (const k of ['run', 'bed', 'pieceLen', 'length', 'hole', 'thick', 'skirtH', 'hook', 'allow', 'width']) call('cableShows', f, k);
for (const f of chains) { call('chainProblem', f); call('chainEnded', f); }
for (const f of chains.filter((_, i) => i < 16 || i % 4 === 0)) for (const fn of ['chainFacts', 'chainFactsEnds', 'endFacts']) call(fn, f);
for (const f of chains.slice(0, 16)) { for (const s of [0, 10, 55, 200]) call('chainPose', f, s); for (const k of ['endLen', 'coverT', 'width']) call('cableShows', f, k); }
const rowsOf = Object.entries(paths).map(([name, path]) => ({ ...CH, fitting: 'path', path, _name: name }));
for (const f of rowsOf) { call('pathRoom', f); call('goodRows', f); call('pathOf', f); call('pathPlanar', f); call('pathStations', f, 0.4); for (const s of [-5, 0, 1, 30, 75, 120, 210, 1e9]) call('pathAt', f, s); for (const a of [[0, 1, 15, 0], [0, 1, 25, 10], [0.2, 0.7, 12, 0], [0.5, 0.5, 12, 3], [0, 0.4, 10, 10]]) call('pathSpan', f, a); for (const d of ['left', 'right', 'up', 'down', 0, 45, 180, 270, -90, 'x', 400]) call('leastRadius', f, d); }
for (const d of ['left', 'right', 'up', 'down', 0, 45, 180, 270, -90, 'x', 400, null, undefined, true]) call('rollOf', CH, d);
const consts = jn({ CABLE_FITTINGS: C.CABLE_FITTINGS, CABLE_KINDS: C.CABLE_KINDS, CHANNEL_LEAST_LEFT: C.CHANNEL_LEAST_LEFT, CHANNEL_MAX_PIECES: C.CHANNEL_MAX_PIECES, CHAIN_LEAST_WALL: C.CHAIN_LEAST_WALL, CHAIN_LEAST_PIN: C.CHAIN_LEAST_PIN, CHAIN_MAX_LINKS: C.CHAIN_MAX_LINKS,
  CHAIN_ENDS: C.CHAIN_ENDS, CHAIN_END_SCREWS: C.CHAIN_END_SCREWS, CHAIN_END_DEFAULTS: C.CHAIN_END_DEFAULTS, CHAIN_END_SIDE: C.CHAIN_END_SIDE, CHAIN_END_SKIN: C.CHAIN_END_SKIN, CHAIN_END_UNDER: C.CHAIN_END_UNDER,
  CHANNEL_MAX_ROWS: P.CHANNEL_MAX_ROWS, PATH_DIRS: P.PATH_DIRS, PATH_DEFAULT: P.PATH_DEFAULT, PATH_PLACES: P.PATH_PLACES });
console.log(JSON.stringify({ consts, feats, calls }));

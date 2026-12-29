// Node oracle for wallmount.js (0.17.0): a list of { fn, f, [step], out } over many features.
//   node tests/wallmount_oracle.mjs <partcraft-0.17.0>/app > tests/data/wallmount_oracle.json
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const W = await import(new URL('wallmount.js', appDir).href);
const H = await import(new URL('hardware.js', appDir).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const pos = (v) => Number.isFinite(v) && v > 0, nn = (v) => Number.isFinite(v) && v >= 0;
const S = H.SCREWS;
const calls = [], featList = [], seen = new Map();
const idOf = (f) => { const k = JSON.stringify(f); if (!seen.has(k)) { seen.set(k, featList.length); featList.push(jn(f)); } return seen.get(k); };
const call = (fn, f, ...rest) => {
  let out;
  try {
    const g = { wallmountProblem: () => W.wallmountProblem(f, pos, nn, S, undefined), wallmountProblemBoard: () => W.wallmountProblem(f, pos, nn, S, H.bracketHole), wallmountVolume: () => W.wallmountVolume(f, S, rest[0]), wallmountOps: () => W.wallmountOps(f), wallmountShows: () => W.wallmountShows(f, rest[0]),
      pegGeometry: () => W.pegGeometry(f), lockGeometry: () => W.lockGeometry(f), tongueGeometry: () => W.tongueGeometry(f), wireGeometry: () => W.wireGeometry(f), joinPlateGeometry: () => W.joinPlateGeometry(f),
      joinSlotGeometry: () => W.joinSlotGeometry(f), joinClipGeometry: () => W.joinClipGeometry(f), cleatGeometry: () => W.cleatGeometry(f, S), zipGeometry: () => W.zipGeometry(f), keyholeGeometry: () => W.keyholeGeometry(f, S),
      placesOf: () => W.placesOf(f), pegPlaceList: () => W.pegPlaceList(f, rest[0]), pegLocked: () => W.pegLocked(f) };
    out = jn(g[fn]());
  } catch (e) { out = { threw: String(e.message) }; }
  calls.push({ fn, i: idOf(f), arg: jn(rest[0]), out });
};
const bases = [];
for (const k of Object.keys(W.WALLMOUNT_DEFAULTS)) bases.push({ kind: k, ...W.WALLMOUNT_DEFAULTS[k] });
const b = (kind, o) => bases.push({ kind, ...W.WALLMOUNT_DEFAULTS[kind], ...o });
b('keyhole', { screw: 'M3' }); b('keyhole', { screw: 'M8', keyD: 20, keyS: 9, pocket: 3 }); b('keyhole', { screw: 'M9' });
b('cleat', { side: 'wall' }); b('cleat', { side: 'part', holes: 0 }); b('cleat', { holes: 5, length: 40 }); b('cleat', { plane: { kind: 'face' } }); b('cleat', { bevel: 60, height: 12 }); b('cleat', { screw: 'M9' }); b('cleat', { side: 'x' });
b('zipslot', { zipStyle: 'bridge' }); b('zipslot', { zipStyle: 'x' }); b('zipslot', { op: 'add', zipStyle: 'bridge' });
b('boardpegs', { lock: true, lockCatch: 0.6, lockT: 1.6, allow: 0 }); b('boardpegs', { lock: true, lockCatch: 0.6, lockT: 1.6, allow: 2.5 }); b('boardpegs', { lock: true, lockCatch: 1.2, lockT: 3, allow: 1 });
b('boardpegs', { lock: true, lockCatch: 0.3, lockT: 1.6, allow: 0 }); b('boardpegs', { lock: true, lockCatch: 3, lockT: 1.6 }); b('boardpegs', { lock: 'yes' });
b('boardpegs', { pegStyle: 'wire' }); b('boardpegs', { pegStyle: 'wire', lower: false }); b('boardpegs', { pegStyle: 'wire', spacing: 5 });
b('boardpegs', { pegStyle: 'slots', ...W.TONGUE_DEFAULTS }); b('boardpegs', { pegStyle: 'slots', ...W.TONGUE_DEFAULTS, turnDir: 'up' }); b('boardpegs', { pegStyle: 'slots', ...W.TONGUE_DEFAULTS, turnDir: 'up', turnL: 12 });
for (const places of ['hh', 'hhpp', 'hp-p', 'ppp', '--', 'hhhhhh', 'h-h-', 'hxph', 'hhphhp']) for (const rows of [undefined, 1, 2, 3]) {
  b('boardpegs', { places, rows, columns: 2 }); b('boardpegs', { places, rows, columns: 3, lock: true, lockCatch: 0.6, lockT: 1.6 }); b('boardpegs', { pegStyle: 'slots', ...W.TONGUE_DEFAULTS, places, rows, columns: 2 });
}
b('boardpegs', { places: 'hp', rows: 2, columns: 1, tipH: 1, spacing: 8 });
b('boardjoiner', { joinStyle: 'clip' }); b('boardjoiner', { joinStyle: 'x' }); b('boardjoiner', { ...W.JOIN_SLOT_DEFAULTS }); b('boardjoiner', { ...W.JOIN_SLOT_DEFAULTS, joinFor: 'x' });
b('slotback', {}); b('slotback', { rows: 3, columns: 3 }); b('wallpeg', { strip: true, count: 3 }); b('wallpeg', { screw: 'M5' });
b('slotpeg', {}); b('slotpeg', { front: 'hook' }); b('slotpeg', { front: 'none', legs: 1 });
const nums = (f) => Object.keys(f).filter((k) => typeof f[k] === 'number');
const feats = [];
const heads = new Set(Object.keys(W.WALLMOUNT_DEFAULTS).map((k) => JSON.stringify({ kind: k, ...W.WALLMOUNT_DEFAULTS[k] })));
const extraHeads = [18, 19, 20, 21, 22, 23, 24].map((i) => JSON.stringify(bases[11 + i] || bases[0]));
for (const f of bases) {
  feats.push(f);
  const full = heads.has(JSON.stringify(f)) || extraHeads.includes(JSON.stringify(f));
  if (full) for (const k of nums(f)) for (const m of [(x) => 0, (x) => -1, (x) => x * 0.4, (x) => x * 3]) feats.push({ ...f, [k]: m(f[k]) });
}
for (const f of bases) if (heads.has(JSON.stringify(f))) for (const op of ['cut', 'add', 'new', 'x']) feats.push({ ...f, op });
feats.push({ kind: 'nothing', op: 'new' }, { kind: 'cleat' }, { kind: 'boardpegs' }, { kind: 'zipslot', op: 'cut' });
const seenOps = new Set();
for (const f of feats) {
  call('wallmountProblem', f);
  if (f.kind === 'boardpanel') call('wallmountProblemBoard', f);
  if (seenOps.has(f.kind + f.op + f.zipStyle)) continue;
  seenOps.add(f.kind + f.op + f.zipStyle); call('wallmountOps', f);
}
for (const f of feats) { call('wallmountVolume', f, 12); }
// geometries: for the bases and every mutated feature of the matching kind
const geo = { boardpegs: ['pegGeometry', 'lockGeometry', 'tongueGeometry', 'wireGeometry', 'placesOf'], boardjoiner: ['joinPlateGeometry', 'joinSlotGeometry', 'joinClipGeometry'], cleat: ['cleatGeometry'], zipslot: ['zipGeometry'], zipanchor: ['zipGeometry'], keyhole: ['keyholeGeometry'] };
let n = 0;
for (const f of feats) for (const g of geo[f.kind] || []) { if (g === 'placesOf' || n++ % 9 === 0 || heads.has(JSON.stringify(f))) call(g, f); }
for (const f of bases) { call('pegLocked', f); if (heads.has(JSON.stringify(f)) || f.places) { call('pegPlaceList', f, f.spacing || 10); } if (!heads.has(JSON.stringify(f))) continue; for (const k of Object.keys(f).concat(['holeD', 'slotW', 'lockT', 'hole', 'gap', 'holes', 'spacing', 'rows', 'zzz'])) call('wallmountShows', f, k); }
const tidy = [];
for (const places of [undefined, null, '', 'h', 'hp-', 'hhpp', 'xyz', 'p-h-p-', 'hhhhhhhhhh']) for (const rows of [0, 1, 2, 3]) for (const cols of [0, 1, 2, 3, 6]) for (const was of [undefined, 0, 1, 2, 4]) {
  let out; try { out = W.tidyPlaces(places, rows, cols, was); } catch (e) { out = { threw: String(e.message) }; }
  tidy.push({ args: jn([places, rows, cols, was]), out });
}
const fields = {}; for (const k of W.WALLMOUNT_KINDS) fields[k] = { fields: W.WALLMOUNT_FIELDS[k], defaults: jn(W.WALLMOUNT_DEFAULTS[k]) };
const consts = jn({ WALLMOUNT_KINDS: W.WALLMOUNT_KINDS, SLOT_MAX: W.SLOT_MAX, CLEAT_SIDES: W.CLEAT_SIDES, ZIP_STYLES: W.ZIP_STYLES, BEVEL_MIN: W.BEVEL_MIN, BEVEL_MAX: W.BEVEL_MAX, PEG_STYLES: W.PEG_STYLES, PEG_MIN_D: W.PEG_MIN_D,
  WIRE_MIN_WALL: W.WIRE_MIN_WALL, PEG_MAX_COLUMNS: W.PEG_MAX_COLUMNS, JOIN_FOR: W.JOIN_FOR, JOIN_STYLES: W.JOIN_STYLES, JOIN_MIN_WALL: W.JOIN_MIN_WALL, JOIN_MAX_ROWS: W.JOIN_MAX_ROWS, JOIN_PEG_SHARE: W.JOIN_PEG_SHARE,
  JOIN_SLOT_DEFAULTS: W.JOIN_SLOT_DEFAULTS, JOIN_LEAD_IN: W.JOIN_LEAD_IN, SLOT_BOARD_DEFAULTS: W.SLOT_BOARD_DEFAULTS, TONGUE_DEFAULTS: W.TONGUE_DEFAULTS, TURN_DIRS: W.TURN_DIRS, LOCK_DEFAULTS: W.LOCK_DEFAULTS, PEG_MAX_ROWS: W.PEG_MAX_ROWS,
  PLACE_KINDS: W.PLACE_KINDS, WALLMOUNT_NUMBERS: W.WALLMOUNT_NUMBERS, PEG_PLACE_EN: W.PEG_PLACE_EN });
console.log(JSON.stringify({ consts, fields, tidy, feats: featList, calls }));

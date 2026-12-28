// Oracle for the 0.16/0.17 additions of cam-tools.js (PartCraft 0.17.0), run unchanged under node: the hole tools (tap, reamer, bore),
// the thread mill, holeSpeeds (through speeds), the tap's profile, sameTool, and the saved library with its separate hole key (writeLibrary).
//   node tests/cam_tools_a2_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_tools_a2_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, imp, finish } = await start(import.meta, process.argv);
const T = await imp('cam-tools.js');
const kinds = Object.keys(T.KINDS);
run('KINDS', {}, () => kinds.map((k) => { const { label, ...r } = T.KINDS[k]; return [k, r, label]; }));
const extras = [{}, { pitch: 2, leftHand: true }, { pitch: 0, rows: 3 }, { d: 20, fz: 0.2, feed: 321.55, rpm: 800 }, { material: 'carbide', vc: 30 }, { rows: 2.5 }, { pitch: 60 }, { pitch: 0.01 }, { rows: 0 }, { rows: null, pitch: null }, { leftHand: false, pitch: 1 }];
for (const kind of kinds) for (const [i, x] of extras.entries()) {
  const props = { id: 'x' + i, number: 3, ...x };
  run('newTool', { kind, props }, () => T.newTool(kind, props));
  run('validate', { kind, props }, () => T.validateTool(T.newTool(kind, props)));
  run('readTool', { kind, props }, () => T.readTool(T.newTool(kind, props)));
  for (const [mn, material] of [['aluminum', 'aluminum'], ['own', { name: 'Mine', base: 'steel', vc: 55, fzk: 0.004, fzMin: 0.01, fzMax: 0.05, drillVc: 0.5, frk: 0.01 }]]) for (const machine of [{}, { maxRpm: 500, minRpm: 0 }, { maxRpm: 24000, minRpm: 9000 }].slice(0, mn === 'own' ? 1 : 3)) {
    run('speeds', { kind, props, mn, machine }, () => T.speeds(T.newTool(kind, props), material, machine));
  }
  run('profile', { kind, props }, () => { const p = T.profile(T.newTool(kind, props)); return { R: p.R, tip: p.tip ?? null, h: [0, 1, 2, 3.5, 5, 10].map((r) => p.h(r)) }; });
  run('describe', { kind, props }, () => T.describeTool(T.newTool(kind, props)));
}
// sameTool
const mk = (kind, x) => T.newTool(kind, { id: 'a', number: 1, ...x });
const pairs = [['tap', {}, {}], ['tap', {}, { pitch: 1 }], ['tap', {}, { leftHand: true }], ['tap', { leftHand: true }, { leftHand: true }], ['threadmill', {}, {}], ['threadmill', { rows: 2 }, { rows: 1 }], ['threadmill', { pitch: 1 }, { pitch: 1.5 }], ['reamer', {}, { d: 10.5 }], ['bore', { holder: { name: 'h' } }, {}], ['flat', {}, {}]];
for (const [kind, a, b] of pairs) run('sameTool', { kind, a, b }, () => T.sameTool(mk(kind, a), mk(kind, b)));
// the saved library with a storage
const mem = (init = {}) => { const m = { ...init }; return { m, getItem: (k) => (k in m ? m[k] : null), setItem: (k, v) => { m[k] = v; } }; };
const norm = (list) => list.map(({ id, ...r }, i) => ({ ...r, id: 'ID' }));
const mixed = ['flat', 'tap', 'reamer', 'bore', 'threadmill', 'drill'].map((k, i) => T.newTool(k, { id: 'm' + i, number: i + 1, d: 5 + i }));
run('library', {}, () => {
  const s = mem();
  const r1 = T.saveToLibrary(mixed, s);
  const keys = Object.keys(s.m).sort();
  const lib = T.savedLibrary(s);
  const again = T.saveToLibrary(mixed, s);
  const rm = T.removeFromLibrary(2, s);
  const lib2 = T.savedLibrary(s);
  const rm2 = T.removeFromLibrary(99, s);
  const holeOnly = mem();
  T.saveToLibrary(mixed.filter((x) => x.kind === 'tap'), holeOnly);
  const mainEmpty = JSON.parse(holeOnly.m['partcraft.toollib']).tools.length;
  const plain = mem(); T.saveToLibrary(mixed.filter((x) => x.kind === 'flat'), plain);
  const plainKeys = Object.keys(plain.m);
  return { ok1: r1.ok, added: norm(r1.added), keys, lib: norm(lib), libIds: lib.map((x) => x.id), skipped: again.skipped.length, rm, lib2: norm(lib2), rm2, mainEmpty, plainKeys, holesFile: s.m['partcraft.toollib.holes'], mainFile: s.m['partcraft.toollib'] };
});
run('libraryRefused', {}, () => {
  const s = { getItem: () => null, setItem: () => { throw new Error('full'); } };
  return [T.saveToLibrary(mixed, s).ok, T.saveToLibrary(mixed, null).ok, T.removeFromLibrary(0, s), T.savedLibrary(null).length];
});
run('libraryHoleOnlyRead', {}, () => {
  const s = mem({ 'partcraft.toollib.holes': T.exportLibrary(mixed.filter((x) => x.kind === 'tap' || x.kind === 'bore')), 'partcraft.toollib': 'not json' });
  return norm(T.savedLibrary(s)).concat(T.savedLibrary(s).map((x) => x.id));
});
finish();

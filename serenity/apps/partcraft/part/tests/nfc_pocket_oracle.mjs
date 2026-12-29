// Node oracle for nfc-pocket.js (0.17.0): sizes, refusals, pause, metal words. i18n is not started, so t(key) answers the key itself:
// the word lists are then English only, and the warning texts are their keys (the Rust test compares the keys it asked for).
//   node tests/nfc_pocket_oracle.mjs <partcraft-0.17.0>/app > tests/data/nfc_pocket_oracle.json
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const N = await import(new URL('nfc-pocket.js', appDir).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const pos = (v) => Number.isFinite(v) && v > 0, nn = (v) => Number.isFinite(v) && v >= 0;
const feats = [], calls = [];
const D = { kind: 'nfcpocket', ...N.NFC_DEFAULTS };
const base = [D, { ...D, tagSize: 'custom', tagD: 40 }, { ...D, tagShape: 'square' }, { ...D, tagShape: 'x' }, { ...D, tagSize: 'x' }, { ...D, coverLayers: 1.5 }, { ...D, coverLayers: 0 }, { ...D, coverLayers: 101 }, { ...D, coverLayers: 100 }];
for (const f of base) feats.push(f);
for (const k of ['tagD', 'tagT', 'clearance', 'headroom', 'coverLayers', 'layer', 'metalGap', 'wall']) for (const x of [0, -1, 0.1, 0.5, 3, 25, 1e6, NaN]) feats.push({ ...D, [k]: x });
for (const f of feats) {
  for (const [fn, g] of [['nfcProblem', () => N.nfcProblem(f, pos, nn)], ['nfcGeometry', () => N.nfcGeometry(f)]]) { let out; try { out = jn(g()); } catch (e) { out = { threw: String(e.message) }; } calls.push({ fn, f: jn(f), out }); }
}
const pauses = [];
for (const z of [0, 0.2, 0.6, 0.61, 0.5999, 1.2, 5, 7.3333, -1, 1e-4, NaN]) for (const layer of [0.2, 0.1, 0.15, 0.3, 1]) pauses.push({ z, layer, out: jn(N.nfcPause(z, layer)) });
const names = ['Steel plate', 'steels', 'ALUMINIUM bracket', 'Magnet pocket', 'magnets', 'Brass-insert', 'copper_wire', 'plastic', '', null, undefined, 0, 'stainless steel', 'Metallica', 'irons', 'zinc.coated', 'tin', 'hierro', 'Nickel2', 'métal', 'ti', 'Ti64', 'bronze', 'titanium', 'a metal b', 'sss', 's', 'metal\u0301', 42];
const named = names.map((name) => ({ name: jn(name), out: N.metalNamed(name) }));
const mats = [{ id: 'steel' }, { id: 'ss304' }, { id: 'al6061' }, { id: 'ti64' }, { id: 'pla' }, { id: 'pla', name: 'Brass filled' }, { id: 'x', name: 'Copper' }, { id: 'x' }, null, undefined, {}, { id: 'abs', name: 'ABS plastic' }, { name: 'steel' }, 'steel'];
const material = mats.map((m) => ({ m: jn(m), out: N.metalMaterial(m) }));
const words = [], w = (i) => words.push({ i: jn(i), out: jn(N.nfcMetalWords(i)) });
for (const i of [{ near: [], material: null, min: 10 }, { near: [{ id: 'a', name: 'Magnet', gap: 3.14159 }], material: null, min: 10 }, { near: [{ id: 'a', name: 'M1', gap: 0 }, { id: 'b', name: 'M2', gap: 4 }, { id: 'c', name: 'M3', gap: 5 }], material: 'Steel', min: 8.5 }, { near: [], material: 'Steel', min: 10 }, { near: [], material: '', min: 10 }]) w(i);
const pw = [{ z: 1.2, layer: 6, whole: true }, { z: 1.25, layer: 6, whole: false }, { z: 0.6, layer: 3, whole: true }].map((p) => ({ p, out: jn(N.nfcPauseWords(p)) }));
const uses = [{ features: [] }, { features: [D, { type: 'hardware', kind: 'nfcpocket' }] }, { features: [{ type: 'hardware', kind: 'nfcpocket' }] }, { features: [{ type: 'box' }] }].map((p) => ({ p, out: N.usesNfcPocket(p) }));
const consts = jn({ NFC_SIZES: N.NFC_SIZES, NFC_SIZE_KEYS: N.NFC_SIZE_KEYS, NFC_SHAPES: N.NFC_SHAPES, NFC_KINDS: N.NFC_KINDS, NFC_FIELDS: N.NFC_FIELDS, NFC_DEFAULTS: N.NFC_DEFAULTS, NFC_MAX_LAYERS: N.NFC_MAX_LAYERS });
console.log(JSON.stringify({ consts, calls, pauses, named, material, words, pw, uses }));

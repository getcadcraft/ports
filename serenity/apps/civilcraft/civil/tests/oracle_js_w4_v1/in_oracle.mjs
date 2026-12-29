// node --import ./loader.mjs in_oracle.mjs   (APP = the 0.17.0 app folder; default ./app)
// ifc-native.js is read as text and its pure functions are run on their own: the module imports the IFC reader and the writer, which
// are not needed for them. The copy is made in a temporary folder.
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
let src = readFileSync(join(APP, 'ifc-native.js'), 'utf8');
src = src.replace(/^import .*$/gm, '').replace('export async function writePair', 'async function writePair').replace('export async function readNative', 'async function readNative').replace('export function productHashes', 'function productHashes');
const tmp = mkdtempSync(join(tmpdir(), 'in-'));
writeFileSync(join(tmp, 'ifc-native.mjs'), src);
const N = await import(pathToFileURL(join(tmp, 'ifc-native.mjs')).href);
const out = { hash: [], parts: [], num: [], diff: [], decide: [], reconcile: [] };
const strs = ['', 'a', 'abc', 'The quick brown fox', 'Ünïcödé ✓ 😀', '{"a":1}\n'.repeat(50), 'x'.repeat(1000), '\u0000\uffff', 'civilcraft'];
for (const s of strs) out.hash.push([s, N.hash64(s)]);
for (const p of [[], [''], ['a', 'bc'], ['The quick ', 'brown fox'], ['😀', ''], ['x'.repeat(500), 'x'.repeat(500)]]) out.parts.push([p, N.hash64Parts(p), N.hash64(p.join(''))]);
// entityNumbers: a STEP line's parameters with references
const sub = (map) => (id) => map[id] ?? [0, 0];
const enc = (s) => Array.from(new TextEncoder().encode(s));
const lines = [
  "(#12,#13,(1.5,2.,-3.25),'a #7 ''quoted'' 9',.T.,$,*,\"1F\",IFCLENGTHMEASURE(4.5),1E3,-2.5e-2,+7,.5,-.5,1.,12345678901234567890,0.1234567890123456789,1.2.3)",
  '(0,0,0)', '()', "('')", "(#1)", '(1e400)', '(--1)', '(1.e5, 2.5E+2, 3e-3)', '(123456789012345,1234567890123456,0.000000000000001)', '(-0,-0.0,0.30000000000000004)', '(.AB.,.C.D.,#5,#a)', "(IFCLABEL('x'),IFCREAL(2.5),#3)", '(5,-)', '(1e)', '(#999999999999)',
];
const map = { 12: [10, 2], 13: [-1.5, 1], 1: [3, 3], 5: [0.25, 1], 3: [7, 1] };
for (const l of lines) {
  let r;
  try { const [sum, n] = N.entityNumbers(Uint8Array.from(enc(l)), 0, l.length, sub(map)); r = { sum, n }; } catch (e) { r = { err: e.message }; }
  out.num.push({ line: l, r });
}
out.num.push({ line: 'window', s: 2, e: 6, r: (() => { const l = '(1,22,333,4444)'; const [sum, n] = N.entityNumbers(Uint8Array.from(enc(l)), 2, 8, sub(map)); return { sum, n }; })() });
// diffElements
const cur = { items: { G1: 'h1', G2: 'h2', G3: 'h3', G5: 'h5' }, names: { G1: 'One', G2: 'Two', G3: 'Three', G5: 'Five' }, classes: { G1: 'Wall', G2: 'Slab', G3: 'Pipe', G5: 'Road' }, all: 'allhash' };
const nat = { elements: { G1: ['al|1', 'h1'], G2: ['pad|2', 'xx'], G4: ['parcel|4', 'h4'], G3: ['pipe|3', 'h3'] }, entityHash: 'allhash' };
out.diff.push({ native: nat, current: cur, r: N.diffElements(nat, cur) }, { native: null, current: cur, r: N.diffElements(null, cur) }, { native: {}, current: cur, r: N.diffElements({}, cur) }, { native: nat, current: { items: {}, names: {}, classes: {} }, r: N.diffElements(nat, { items: {}, names: {}, classes: {} }) });
// decide
const projText = (o) => JSON.stringify(o);
const jtext = projText({ name: 'p', pair: { ifc: 'p.ifc', entityHash: 'allhash', savedAt: '2026-12-01T10:00:00Z' }, saved: '2026-12-01T09:00:00Z' });
const mkNative = (o = {}) => ({ version: 1, jsonName: 'p.civilcraft', jsonHash: N.hash64(jtext), entityHash: 'allhash', savedAt: '2026-12-01T10:00:00Z', jsonText: projText({ name: 'embedded' }), elements: nat.elements, ...o });
const ifc = (native, current = cur) => ({ name: 'p.ifc', native, current });
const json = (text) => ({ name: 'p.civilcraft', text });
const D = (ifcv, jsonv) => ({ ifc: ifcv, json: jsonv, r: N.decide({ ifc: ifcv, json: jsonv }) });
out.decide.push(
  D(ifc(mkNative()), json(jtext)), D(ifc(mkNative({ entityHash: 'other' })), json(jtext)), D(ifc(mkNative(), { ...cur, all: 'changed' }), json(jtext)), D(ifc(null), json(jtext)),
  D(ifc(mkNative({ jsonHash: 'nope' })), json(jtext)), D(ifc(mkNative({ jsonHash: 'nope', savedAt: '2026-12-02T10:00:00Z' })), json(jtext)), D(ifc(mkNative({ jsonHash: 'nope', savedAt: '2026-11-02T10:00:00Z' })), json(jtext)),
  D(ifc(mkNative({ jsonHash: 'nope', savedAt: '2026-11-02T10:00:00Z', jsonText: null })), json(jtext)), D(ifc(mkNative(), cur), json('not json')), D(ifc(mkNative()), json('null')),
  D(ifc(mkNative()), null), D(ifc(mkNative(), { ...cur, all: 'changed' }), null), D(ifc(mkNative({ jsonText: null })), null), D(ifc(null), null), D(ifc(mkNative({ jsonText: '' })), null),
  D(null, json(jtext)), D(null, json(projText({ name: 'nopair' }))), D(null, json('{bad')), D(null, null), D(undefined, undefined),
  D(ifc(mkNative({ jsonHash: 'nope', savedAt: '' })), json(projText({ saved: '2026-12-01T09:00:00Z', pair: { entityHash: 'allhash' } }))), D(ifc(mkNative({ jsonHash: 'nope' })), json(projText({ pair: { entityHash: 'allhash' } }))),
  D(ifc({ entityHash: undefined, jsonText: 'x' }, { ...cur, all: undefined }), null),
);
// reconcile
const base = () => ({ alignments: [{ id: 'a1', name: 'Road A', pis: [1], pvis: [2], start: 0 }, { id: 'a2', name: 'Road B', pis: [3] }, { id: 'a3', name: 'Alone' }], pads: [{ id: 'p1', name: 'Pad 1' }, { id: 'p2' }], parcels: [{ id: 'q1', name: 'Lot' }], masses: [{ id: 'm1', name: 'Mass' }, { id: 'm2', name: 'Bldg' }],
  network: { structures: [{ id: 's1', name: 'MH1' }, { id: 's2', name: 'MH2' }], pipes: [{ id: 'k1', from: 's1', to: 's2' }, { id: 'k2', from: 's2', to: 's3' }, { id: 'k3', from: 's4', to: 's5' }] } });
const dif = (changed, missing) => ({ changed: changed.map((tag) => ({ tag })), missing: missing.map((tag) => ({ tag })), added: [] });
const reads = [{ gidTag: 'al|a1', pis: [9, 9], pvis: [8], start: 5 }, { gidTag: 'al|a2', pis: [7], pvis: [], start: 1 }];
const R = (name, o, d, ra) => out.reconcile.push({ name, obj: o, diff: d, reads: ra ?? [], r: N.reconcile(JSON.parse(JSON.stringify(o)), d, ra ?? []) });
R('al replaced', base(), dif(['al|a1'], []), reads); R('al missing dropped', base(), dif([], ['al|a3']));
R('al missing but read', base(), dif([], ['al|a1']), reads); R('al changed and missing', base(), dif(['al|a3'], ['al|a3'])); R('road changed', base(), dif(['road|a2'], []), reads); R('road missing', base(), dif([], ['road|a2']), reads);
R('pad dropped', base(), dif([], ['el|pad|p1'])); R('pad2 dropped', base(), dif([], ['pad|p2'])); R('pad changed', base(), dif(['pad|p1'], [])); R('parcel dropped', base(), dif([], ['parcel|q1'])); R('mass dropped', base(), dif([], ['mass|m1', 'building|m2']));
R('storey dropped', base(), dif([], ['storey|m2'])); R('pipe dropped', base(), dif([], ['pipe|k1'])); R('struct dropped', base(), dif([], ['struct|s2'])); R('struct changed', base(), dif(['struct|s2'], ['struct|s2']));
R('no network', { pads: [] }, dif([], ['pipe|k1'])); R('unknown tag', base(), dif(['wall|x', null, 'al'], ['al'])); R('missing ids', base(), dif([], ['pad|zz', 'al|zz', 'struct|zz']));
R('mixed', base(), dif(['al|a1', 'pad|p1'], ['al|a3', 'pad|p2', 'pipe|k2', 'parcel|q1']), reads);
console.log(JSON.stringify(out));

// Oracle for clip_cad.rs (clip-cad.js, CadCraft 0.17.0):
//   node tests/oracle_js/clip_cad_oracle.mjs <0.17.0 app dir> > tests/data/clip_cad_oracle.json
// A drawing of closed shapes, lines and a group is masked, asked about and released by a list of calls; Math.random is a fixed sequence so the
// mask ids repeat. "#k" in a call is the id of the k-th mask made. The drawing as the calls found it, each answer and the clip records of every
// object after each call are written out.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
let seed = 12345;
Math.random = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const { Doc } = await imp('doc.js');
const C = await imp('clip-cad.js');
const G = await imp('groups.js');
const circle = (cx, cy, r, layer = '0') => ({ type: 'circle', layer, cx, cy, r });
const line = (y, layer = '0') => ({ type: 'line', layer, x1: 0, y1: y, x2: 5, y2: y });
const box = (x, y, w, h) => ({ type: 'poly', layer: '0', closed: true, pts: [{ x, y, b: 0 }, { x: x + w, y, b: 0 }, { x: x + w, y: y + h, b: 0 }, { x, y: y + h, b: 0 }] });
const mk = () => {
  const doc = new Doc();
  doc.load({ layers: [{ name: '0', color: 7 }, { name: 'LOCK', color: 1, locked: true }], entities: [
    circle(0, 0, 10), box(-20, -20, 40, 40), line(1), line(2), line(3), circle(50, 0, 5), line(4), line(5), box(100, 0, 10, 10), box(120, 0, 10, 10), line(6), { type: 'text', layer: '0', x: 0, y: 0, h: 1, s: 'a' }, line(7, 'LOCK'), { type: 'point', layer: '0', x: 1, y: 1 }] });
  doc.change('G', () => G.makeGroup(doc, 'G1', [9, 10, 11]));
  doc.undoStack.length = 0;
  return doc;
};
const base = mk();
const calls = [
  ['shapeSet', 1], ['shapeSet', 2], ['shapeSet', 3], ['shapeSet', 9], ['shapeSet', 11], ['shapeSet', 99], ['shapeSet', 14],
  ['makeMask', 1, [3, 4], false], ['makeMask', 2, [3], false], ['makeMask', 1, [3], false], ['makeMask', 9, [12], true], ['makeMask', 3, [5], false],
  ['makeMask', 1, [1], false], ['makeMask', 1, [99], false], ['makeMask', 6, [7, 13], false],
  ['maskMates', [7]], ['maskMates', [3]], ['maskMates', [12]], ['maskMates', [14]], ['maskMates', [1]], ['maskMates', []],
  ['maskOf', '#0'], ['maskOf', '#1'], ['maskOf', 3], ['maskOf', 1], ['maskOf', 2], ['maskOf', 12], ['maskOf', 99], ['maskOf', 'nope'],
  ['listMasks'],
  ['outermost', [3]], ['outermost', [1, 2, 3]], ['outermost', [7]], ['outermost', []], ['outermost', [99]], ['outermost', [12]],
  ['setMembers', '#0', [3, 5, 99]], ['setMembers', '#0', [1]], ['setMembers', 'nope', [1]], ['setMembers', '#0', []],
  ['setShowShape', '#0', true], ['setShowShape', 'nope', true], ['setShowShape', '#0', false],
  ['release', '#1'], ['release', 12], ['release', 'nope'], ['release', 99], ['listMasks'], ['release', '#0'], ['release', '#3'], ['listMasks'],
];
const doc = mk();
seed = 12345;   // the drawing's own set-up may draw on Math.random: the masks start from the same place
const masks = [];
const res = (v) => (typeof v === 'string' && v.startsWith('#') ? masks[Number(v.slice(1))] ?? v : v);
const clips = () => doc.all().map((e) => [e.id, e.xd?.CADCRAFT_CLIP ?? null]);
const out = { base: JSON.parse(JSON.stringify(doc.all())), calls: [] };
for (const c of calls) {
  const [op, ...a] = c;
  let r;
  if (op === 'shapeSet') r = C.shapeSet(doc, a[0]);
  else if (op === 'makeMask') { r = C.makeMask(doc, a[0], a[1], { showShape: a[2] }); if (r.id) masks.push(r.id); }
  else if (op === 'maskMates') r = C.maskMates(doc, a[0]);
  else if (op === 'maskOf') r = C.maskOf(doc, res(a[0]));
  else if (op === 'listMasks') r = C.listMasks(doc);
  else if (op === 'outermost') r = C.outermostMasks(doc, a[0]);
  else if (op === 'setMembers') r = C.setMembers(doc, res(a[0]), a[1]);
  else if (op === 'setShowShape') r = C.setShowShape(doc, res(a[0]), a[1]);
  else if (op === 'release') r = C.releaseMask(doc, res(a[0]));
  out.calls.push({ call: c, result: r === undefined ? null : r, clips: clips(), steps: doc.undoStack.length });
}
console.log(JSON.stringify(out));

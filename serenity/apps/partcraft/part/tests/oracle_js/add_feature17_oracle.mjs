// Node oracle for part.js (0.17.0) addFeature: the follow-the-Print-clearance marks of a thread and a hole, and a round or bevel's room.
//   node tests/oracle_js/add_feature17_oracle.mjs <partcraft-0.17.0>/app > tests/data/add_feature17_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const P = await import(pathToFileURL(path.join(appDir, 'part.js')).href);
const J = (x) => JSON.parse(JSON.stringify(x, (k, v) => (v === undefined ? null : v)));
const cases = [];
const add = (name, type, props, part = {}) => {
  const p = { ...P.newPart('T'), ...part };
  const f = P.addFeature(p, type, props);
  cases.push({ name, part: J({ ...P.newPart('T'), ...part }), type, props: J(props), feature: J(f), seq: p.seq });
};
for (const pc of [undefined, 0.3]) {
  const part = pc === undefined ? {} : { printClearance: pc };
  const tag = pc === undefined ? 'no print clearance' : 'print clearance';
  add(`thread, ${tag}`, 'thread', {}, part);
  add(`thread with a clearance of its own, ${tag}`, 'thread', { clearance: 0.1 }, part);
  add(`hole, ${tag}`, 'hole', {}, part);
  add(`tapped hole, ${tag}`, 'hole', { kind: 'tapped' }, part);
  add(`hole that does not follow, ${tag}`, 'hole', { followHole: false }, part);
  add(`chamfer, ${tag}`, 'chamfer', {}, part);
  add(`fillet, ${tag}`, 'fillet', {}, part);
}
// the starting values of every step type
for (const type of Object.keys(P.FEATURE_LABELS)) {
  try { add(`starting values of ${type}`, type, {}); } catch (e) { cases.push({ name: `starting values of ${type}`, type, skip: String(e.message) }); }
}
console.log(JSON.stringify({ cases }));

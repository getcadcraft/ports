// Oracle for the names the Rust interpreter must have bound: every builtin of the 0.17.0 interpreter after createLisp() (runtime.js)
// with no drawing side (host = null), and the ones installReactors adds.
//   node builtin_names_oracle.mjs <0.17.0 app dir> > data/builtin_names_oracle.json
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const R = await import(pathToFileURL(path.join(APP, 'lisp/runtime.js')).href);
const T = await import(pathToFileURL(path.join(APP, 'lisp/types.js')).href);
const L = R.createLisp({ host: null, out: () => {} });
const names = [];
for (const [s, v] of L.globals) if (v instanceof T.Builtin) names.push(v.name);
const special = [];
for (const [s, v] of L.globals) if (v instanceof T.Builtin && v.special) special.push(v.name);
console.log(JSON.stringify({ names: names.sort(), special: special.sort() }));

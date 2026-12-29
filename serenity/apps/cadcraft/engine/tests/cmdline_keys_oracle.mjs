// Oracle for cmdline_keys.rs (cadui-cmdline.js spaceSends; CadCraft 0.17.0):
//   node cmdline_keys_oracle.mjs <0.17.0 app dir> > data/cmdline_keys_oracle.json
// cadui-cmdline.js imports the page's modules; spaceSends is exported and does not touch the DOM.
import path from 'node:path';
const { spaceSends } = await import(path.join(process.argv[2], 'cadui-cmdline.js'));
const out = [];
for (const expects of [null, 'string', 'point', 'number', undefined]) for (const spaceEnds of [false, true]) for (const lisp of [false, true]) out.push({ expects: expects ?? null, spaceEnds, lisp, r: spaceSends({ expects, spaceEnds, lisp }) });
out.push({ none: true, r: spaceSends() });
console.log(JSON.stringify(out));

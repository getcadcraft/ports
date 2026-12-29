// Imports a DetailCraft 0.17.0 module with some of its private names exported: a copy in a scratch folder (the app is not touched).
// DC_APP = the app folder of the 0.17.0 release (default ./app); DC_TMP = where the copies go (default ./tmp-expose).
import fs from 'node:fs';
import path from 'node:path';
const APP = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
export async function expose(rel, names, tag = 'x') {
  const src = fs.readFileSync(path.join(APP, rel), 'utf8');
  const dir = path.dirname(path.join(APP, rel));
  const fixed = src.replace(/(from\s+|import\s*\(\s*)(['"])(\.{1,2}\/[^'"]+)\2/g, (m, a, q, p) => a + q + path.resolve(dir, p) + q);
  const out = path.join(path.resolve(process.env.DC_TMP || './tmp-expose'), tag + '__' + rel.replace(/[\/]/g, '__'));
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.writeFileSync(out, fixed + `\nexport { ${names.join(', ')} };\n`);
  return import(out + '?v=' + Math.random());
}

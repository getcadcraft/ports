// Shared by the FP21 slice b3 oracles (BimCraft 0.17.0): boots the release's own modules under node, makes copies of modules with extra
// exports (for functions the release does not export), and runs scenarios (a list of steps in ONE change) the way the Rust tests do.
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, quiet } from './wall_e_common.mjs';
export { boot, clean, quiet };
/** A copy of an app module with `names` exported too (imports rewritten to the release's own files), written to `dir`. */
export async function modWith(B, dir, file, names, stubOps = false) {
  if (stubOps && !fs.existsSync(path.join(dir, '_ops_stub.mjs'))) {
    // model-ops.js with `op` replaced by "run the body in the writer you give it" (no follow-ups): everything else is the real module
    fs.writeFileSync(path.join(dir, '_ops_stub.mjs'), `export * from ${JSON.stringify(pathToFileURL(path.join(B.APP, 'model-ops.js')).href)};\nexport const op = (fn) => (w) => fn(w);\n`);
  }
  let src0 = fs.readFileSync(path.join(B.APP, file), 'utf8');
  if (stubOps) src0 = src0.replace("from './model-ops.js'", `from ${JSON.stringify(pathToFileURL(path.resolve(dir, '_ops_stub.mjs')).href)}`);
  const src = src0.replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(B.APP, f)).href}'`).replace(/(from|import) '\.\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(B.APP, '..', f)).href}'`)
    + `\nexport { ${names.join(', ')} };\n`;
  const out = path.join(dir, '_x_' + file.replace(/[\\/]/g, '_'));
  fs.writeFileSync(out, src);
  return import(pathToFileURL(path.resolve(out)).href);
}
/** Runs `steps` through `run(w, step, ctx)` inside one writer change on a copy of `text`; a step's result goes into `steps[i]`. */
export async function scenario(B, name, text, steps, run, meta = {}) {
  return B.runOp(name, text, (w, ed) => {
    const out = [];
    for (const s of steps) out.push(clean(run(w, s)) ?? null);
    return { steps: out };
  }, { steps, ...meta });
}
export const thrown = (e) => String(e.key ?? e.message);

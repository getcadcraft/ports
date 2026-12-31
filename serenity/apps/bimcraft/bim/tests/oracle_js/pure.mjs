// Shared by the FP22 node oracles of pure BimCraft 0.17.0 modules: imports a module of the release's app folder.
//   the release folder comes from the argument given to the oracle (or $BIMCRAFT_RELEASE), default ../bimcraft-0.17.0
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
export const release = (arg) => path.resolve(arg || process.env.BIMCRAFT_RELEASE || '../bimcraft-0.17.0');
export const imp = (rel, file) => import(pathToFileURL(path.join(release(rel), 'app', file)).href);
export const write = (outDir, name, data) => {
  fs.mkdirSync(outDir, { recursive: true });
  const p = path.join(outDir, name);
  fs.writeFileSync(p, JSON.stringify(data, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v === undefined ? null : v)));
  console.log(name, fs.statSync(p).size, 'bytes');
};

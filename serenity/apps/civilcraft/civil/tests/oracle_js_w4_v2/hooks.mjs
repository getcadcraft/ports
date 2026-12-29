import { pathToFileURL, fileURLToPath } from 'node:url';
import path from 'node:path';
const here = path.dirname(fileURLToPath(import.meta.url));
const map = { delaunator: 'nm/delaunator/index.js', 'robust-predicates': 'nm/robust-predicates/index.js' };
export async function resolve(spec, ctx, next) {
  if (map[spec]) return { url: pathToFileURL(path.join(here, map[spec])).href, shortCircuit: true };
  return next(spec, ctx);
}

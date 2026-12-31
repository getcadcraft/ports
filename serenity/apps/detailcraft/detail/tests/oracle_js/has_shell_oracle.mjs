// Oracle for frame/plate-solve.js (0.17.0) hasShell(model): JSON [{ model, out }] over models with plates / diaphragms of several kinds.
// usage: node has_shell_oracle.mjs <folder holding the 0.17.0 app/ folder> > has_shell_oracle.json   (or env JSAPP)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.argv[2] || process.env.JSAPP || 'detailcraft-0.17.0';
const { hasShell } = await import(pathToFileURL(path.resolve(app, 'app/frame/plate-solve.js')).href);
const models = [{}, { plates: [] }, { plates: [1] }, { diaphragms: [{}] }, { plates: [], diaphragms: [] }, { plates: [], diaphragms: [0, 1] }, { plates: 'ab' },
  { plates: '' }, { diaphragms: 'x' }, { plates: 5 }, { plates: { length: 3 } }, { plates: null, diaphragms: null }, { plates: true }, { plates: [[]] }, { nodes: [] }];
process.stdout.write(JSON.stringify(models.map((m) => ({ model: m, out: hasShell(m) }))) + '\n');

// Dumps the JS readPart of whole part files (the 21 *.partcraft.json files of the 0.17.0 package) for tests/read_part_files.rs.
//   node tests/oracle_js/read_part_files_dump.mjs <partcraft-0.17.0>/app <list.json: an array of file paths> <out.json>
// The output is about 30 MB for the package's files: it is not committed; read_part_files.rs reads it from PART_FILES_JSON.
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';
const app = path.resolve(process.argv[2]);
const files = JSON.parse(fs.readFileSync(process.argv[3], 'utf8'));
const P = await import(pathToFileURL(path.join(app, 'part.js')).href);
const out = [];
for (const f of files) {
  const raw = fs.readFileSync(f, 'utf8');
  let r;
  try { r = { ok: JSON.parse(JSON.stringify(P.readPart(raw))) }; } catch (e) { r = { err: String(e.message) }; }
  out.push({ file: path.basename(f), raw: JSON.parse(raw), ...r });
}
fs.writeFileSync(process.argv[4], JSON.stringify(out));
console.log(out.filter((x) => x.err).length, 'errors of', out.length);

// MC_APP=<modelcraft-0.17.0>/app MC_TMP=<scratch folder> node o_skp_text.mjs <out.txt> <data/legacy_text_017_oracle.txt: its inputs are the lines up to the `=`>
// skp/legacy.js (0.17.0) move, insidePoint and textAnchor (not exported: the file is copied with its imports made absolute and the names exported), on the inputs of the
// data file, a record a line, plain text:
//   M <matrix 16> <point 3> <moved 3>
//   P <name> <loops> <count points...>... = <the point> | none
//   R <name> <pos> <end> <pos after> <size> <bytes...> = none | ok <kind> <ok 0/1> <ref|none> <p 3> <lead 3>
// The matrices, the eight polygons (with holes, standing, tilted, degenerate) and the twelve text records of 122 to 127 bytes are the data file's own lines.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.env.MC_APP || './app');
const dir = fs.mkdtempSync(path.join(path.resolve(process.env.MC_TMP || os.tmpdir()), 'skp-'));
const src = fs.readFileSync(path.join(APP, 'skp/legacy.js'), 'utf8').replace(/(from\s+|import\s*\(\s*)(['"])(\.{1,2}\/[^'"]+)\2/g, (m, a, q, p) => a + q + pathToFileURL(path.resolve(APP, 'skp', p)).href + q);
fs.writeFileSync(path.join(dir, 'legacy.mjs'), src + '\nexport { move, insidePoint, textAnchor };\n');
const L = await import(pathToFileURL(path.join(dir, 'legacy.mjs')).href);
const { Reader } = await import(pathToFileURL(path.join(APP, 'skp/util.js')).href);
const num = (s) => Number(s);
const out = [];
for (const line of fs.readFileSync(process.argv[3], 'utf8').split('\n')) {
  const w = line.trim().split(/\s+/);
  if (w[0] === 'M') {
    const n = w.slice(1, 20).map(num);
    out.push(['M', ...w.slice(1, 20), ...L.move(n.slice(0, 16), n.slice(16, 19))].join(' '));
  } else if (w[0] === 'P') {
    const eq = w.indexOf('='), n = w.slice(3, eq).map(num), loops = [];
    let at = 0;
    for (let i = 0; i < Number(w[2]); i++) { const k = n[at++]; loops.push(Array.from({ length: k }, (_, j) => [n[at + 3 * j], n[at + 3 * j + 1], n[at + 3 * j + 2]])); at += 3 * k; }
    const g = L.insidePoint(loops);
    out.push([...w.slice(0, eq + 1), ...(g ? g : ['none'])].join(' '));
  } else if (w[0] === 'R') {
    const [pos, end, after, size] = w.slice(2, 6).map(num), bytes = Uint8Array.from(w.slice(6, 6 + size).map(num));
    const r = new Reader(bytes, pos);
    const g = L.textAnchor(r, end);
    if (r.pos !== after) throw new Error(w[1] + ': the reader moved');
    out.push([...w.slice(0, 6 + size), '=', ...(g ? ['ok', g.kind, g.ok ? 1 : 0, g.ref === null ? 'none' : g.ref, ...g.p, ...g.lead] : ['none'])].join(' '));
  } else if (line.trim()) out.push(line);
}
fs.rmSync(dir, { recursive: true, force: true });
fs.writeFileSync(process.argv[2], out.join('\n') + '\n');

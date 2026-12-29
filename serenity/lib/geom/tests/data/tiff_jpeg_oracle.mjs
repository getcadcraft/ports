// Oracle for JPEG inside a TIFF (compression 7) of raster/tiff.js (0.17.0): reads the files of tiff_jpeg_fixtures.py with readTiff.
// usage: python3 -I tiff_jpeg_fixtures.py cases.txt; JSAPP=<folder holding the 0.17.0 app/> node tiff_jpeg_oracle.mjs cases.txt > tiff_jpeg_oracle.txt
// each case: `case <name>`, `h <hex>`, `o <w> <h> <channels> <data...>` or `o err <key> <detail>`.
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';
const app = process.env.JSAPP || 'modelcraft-0.17.0';
const T = await import(pathToFileURL(path.resolve(app, 'app/raster/tiff.js')).href);
const out = [];
for (const line of fs.readFileSync(process.argv[2], 'utf8').split('\n')) {
  if (!line) continue;
  const [name, hex] = line.split(' ');
  const b = Uint8Array.from(hex.match(/../g) || [], (x) => parseInt(x, 16));
  let o;
  try { const r = T.readTiff(b, 0); o = `${r.w} ${r.h} ${r.channels} ${Array.from(r.data).join(' ')}`; } catch (e) { o = `err ${e.key || 'js'} ${e.detail || ''}`.trim(); }
  out.push(`case ${name}\nh ${hex}\no ${o}`);
}
console.log(out.join('\n'));

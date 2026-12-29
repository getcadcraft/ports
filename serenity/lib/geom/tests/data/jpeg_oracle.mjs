// Oracle for raster/jpeg.js (0.17.0): decodes the files of jpeg_fixtures.py with the JS as released.
// usage: python3 -I jpeg_fixtures.py cases.txt; JSAPP=<folder holding the 0.17.0 app/> node jpeg_oracle.mjs cases.txt > jpeg_oracle.txt
// each case: `case <name>`, `h <hex>`, `s <jpegSize: w h components progressive | null>`, `o <w> <h> <channels> <data...>` or `o err <key> <detail>`;
// a second decode with rgb:true is `r ...` (same shape).
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';
const app = process.env.JSAPP || 'modelcraft-0.17.0';
const J = await import(pathToFileURL(path.resolve(app, 'app/raster/jpeg.js')).href);
const res = (b, rgb) => { try { const r = J.readJpeg(b, { rgb }); return `${r.w} ${r.h} ${r.channels} ${Array.from(r.data).join(' ')}`; } catch (e) { return `err ${e.key || 'js'} ${e.detail || ''}`.trim(); } };
const out = [];
for (const line of fs.readFileSync(process.argv[2], 'utf8').split('\n')) {
  if (!line) continue;
  const [name, hex] = line.split(' ');
  const b = Uint8Array.from(hex.match(/../g) || [], (x) => parseInt(x, 16));
  const sz = J.jpegSize(b);
  out.push(`case ${name}\nh ${hex}\ns ${sz ? `${sz.w} ${sz.h} ${sz.components} ${sz.progressive ? 1 : 0}` : 'null'}\no ${res(b, false)}\nr ${res(b, true)}`);
}
console.log(out.join('\n'));

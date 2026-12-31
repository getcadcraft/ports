// Node oracle for the CFF path of text-font.js parseFont / layoutText (0.17.0), on the fonts of text_font_cff_oracle.json.
//   node tests/oracle_js/text_font_cff_wire.mjs <partcraft-0.17.0>/app > tests/data/text_font_cff_wire_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';
const appDir = path.resolve(process.argv[2] || '.');
const { parseFont, layoutText } = await import(pathToFileURL(path.join(appDir, 'text-font.js')).href);
const data = JSON.parse(fs.readFileSync(new URL('../data/text_font_cff_oracle.json', import.meta.url)));
const hex = (h) => Uint8Array.from(h.match(/../g).map((x) => parseInt(x, 16)));
const out = [];
const sum = (r) => { let n = 0, sx = 0, sy = 0; for (const l of r.loops) for (const [x, y] of l) { n++; sx += x; sy += y; } return { loops: r.loops.length, n, sx, sy, adv: r.advance, has: r.has }; };
for (const c of data.cases) {
  let f;
  try { f = parseFont(hex(c.font)); } catch (e) { out.push({ name: c.name, threw: e.code || e.message }); continue; }
  const cps = [];
  for (let cp = 0x20; cp < 0x7f; cp++) cps.push(cp);
  const lay = (text, o = {}) => { try { const r = layoutText(f, { text, size: 10, align: 'left', ...o }); let n = 0, s = 0; for (const l of r) for (const v of l) { n++; s += v; } return { loops: r.length, n, s }; } catch (e) { return { threw: e.message }; } };
  out.push({ name: c.name, upem: f.unitsPerEm, cap: f.capHeight, digit: f.digitWidth, kern: f.kernPairs, cff: f.cff, cps, outs: cps.map((cp) => { try { return sum(f.outline(cp)); } catch (e) { return { threw: 1 }; } }), lay: [lay('AB'), lay('Hello 123', { align: 'center' }), lay('A\nB', { tracking: 5 })] });
}
console.log(JSON.stringify(out));

// node docx_place_oracle.mjs <0.17.0 app dir> > data/docx_place_oracle.json
// defaultWidth is copied from the reference source line (docx-place.js imports the whole editor, which needs a DOM-free but
// large import graph); the line is read from the file and evaluated, not retyped.
import fs from 'node:fs';
const src = fs.readFileSync(process.argv[2] + '/docx-place.js', 'utf8');
const ptmm = src.match(/^const PT_MM = (.*);$/m)[1];
const fn = src.match(/^export const defaultWidth = (.*);$/m)[1];
const defaultWidth = new Function(`const PT_MM = ${ptmm}; return ${fn};`)();
const cases = [];
for (const w of [160, 210, 165.1, 0, 1e-3, 123456.789, 99.995, 12.345, 1e21]) for (const bp of [11, 10, 12, 9.5, 8]) for (const h of [2.5, 3.5, 1, 10, 0.125, 1000]) cases.push({ w, bp, h, r: defaultWidth({ textWidthMm: w, bodyPt: bp }, h) });
const ties = [12345, 0.5, 1.5, 9999.5, 99995, 1000.5, 2.5e-5, 12.34499999, 8.0005].map((x) => ({ x, r: +x.toPrecision(4) }));
console.log(JSON.stringify({ cases, ties }));

// Generates section_rows_uk.rs from the 0.17.0 sections.js tables.  node gen_uk.mjs <detailcraft app dir> > out.rs
import fs from 'node:fs';
const app = process.argv[2] || '.';
const src = fs.readFileSync(app + '/shapes/sections.js', 'utf8');
const names = ['UB','UC','PFC','EA','UEA','SHS','RHS','CFSHS','CFRHS','CHS','CFCHS'];
const w = {UB:8,UC:8,PFC:8,EA:8,UEA:8,SHS:6,RHS:6,CFSHS:6,CFRHS:6,CHS:5,CFCHS:5};
let out = '//! The UK rows of the canonical section table (Blue Book, shapes/sections.js 0.17.0), copied as written: [name, numbers…] per family,\n//! in the table\'s own order (largest first for the rolled shapes). Generated from the JS source; not edited by hand.\n\n#![allow(clippy::approx_constant)]\n\n';
const f = (x) => { const s = String(x); return /[.e]/.test(s) ? s : s + '.0'; };
for (const n of names) {
  const m = src.match(new RegExp('const UK_' + n + ' = \\[([\\s\\S]*?)\\n\\];'));
  const rows = eval('[' + m[1] + ']');
  out += `pub static UK_${n}: &[(&str, [f64; ${w[n]-1}])] = &[\n`;
  for (const r of rows) { if (r.length !== w[n]) throw new Error(n + r); out += `    ("${r[0]}", [${r.slice(1).map(f).join(', ')}]),\n`; }
  out += '];\n\n';
}
process.stdout.write(out.trimEnd() + '\n');

// Generates cad-geom/src/ucat.rs: Unicode general-category range tables as Node 24 knows them.
import fs from 'node:fs';
const fsrc = fs.readFileSync(process.env.HOME + '/serenity/apps-src/cadcraft-0.17.0/app/font.js', 'utf8');
const ABOVE = new RegExp(/const ABOVE = \/(.*)\/;/.exec(fsrc)[1]);
const sets = {
  L: (ch) => /\p{L}/u.test(ch),
  MN_ME: (ch) => /\p{Mn}|\p{Me}/u.test(ch),
  M: (ch) => /\p{M}/u.test(ch),
  ND: (ch) => /\p{Nd}/u.test(ch),
  PSZ: (ch) => /\p{P}|\p{S}|\p{Z}/u.test(ch),
  ACCENT_CAP: (ch) => ch !== ch.toLowerCase() && ABOVE.test(ch.normalize('NFD')),
};
const names = { L: 'LETTER', MN_ME: 'MN_ME', M: 'MARK', ND: 'ND', PSZ: 'PSZ', ACCENT_CAP: 'ACCENT_CAP' };
const doc = { L: 'a letter (\\p{L})', MN_ME: 'a nonspacing or enclosing mark (\\p{Mn}|\\p{Me})', M: 'a mark (\\p{M})', ND: 'a decimal digit (\\p{Nd})', PSZ: 'punctuation, a symbol or a separator (\\p{P}|\\p{S}|\\p{Z})', ACCENT_CAP: 'a letter that is not its own lower case and whose canonical decomposition holds a combining mark that sits above the letter (font.js inkRise)' };
let out = '//! Unicode general-category range tables (generated with Node 24\'s Unicode data by a script kept out of the tree): the regular\n//! expressions `\\p{L}`, `\\p{Mn}`, `\\p{M}`, `\\p{Nd}`, `\\p{P}|\\p{S}|\\p{Z}` of font.js and report/bidi.js, and the "capital with a mark above"\n//! test of font.js `inkRise`. Sorted, inclusive ranges of code points.\n\n';
for (const [k, f] of Object.entries(sets)) {
  const rs = []; let a = -1, b = -1;
  for (let c = 0; c <= 0x10ffff; c++) {
    if (c >= 0xd800 && c <= 0xdfff) { continue; }
    if (f(String.fromCodePoint(c))) { if (a < 0) a = c; b = c; } else if (a >= 0) { rs.push([a, b]); a = -1; }
  }
  if (a >= 0) rs.push([a, b]);
  out += `/// ${doc[k][0].toUpperCase()}${doc[k].slice(1)}: ${rs.length} ranges.\n#[rustfmt::skip]\nconst ${names[k]}_R: &[(u32, u32)] = &[${rs.map(([x, y]) => `(0x${x.toString(16)}, 0x${y.toString(16)})`).join(', ')}];\n`;
  out += `pub fn is_${names[k].toLowerCase()}(c: u32) -> bool {\n    in_ranges(${names[k]}_R, c)\n}\n\n`;
}
out += 'fn in_ranges(r: &[(u32, u32)], c: u32) -> bool {\n    r.binary_search_by(|&(a, b)| if c < a { core::cmp::Ordering::Greater } else if c > b { core::cmp::Ordering::Less } else { core::cmp::Ordering::Equal }).is_ok()\n}\n';
console.log(out);

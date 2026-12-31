// Like stub-i18n.mjs, but a key the Rust catalogs lack comes back as the key alone (what the Rust `t` gives for it), not as the echo with its fills: layouts
// that measure texts then agree. DC_LANG_DIRS = the en.json files of the Rust catalogs, joined by ':'.
import fs from 'node:fs';
const en = {};   // the Rust catalogs laid over one another in the order given (the text the Rust `t` gives, not the 0.17.0 text where that differs)
for (const f of (process.env.DC_LANG_DIRS || '').split(':').filter(Boolean)) Object.assign(en, JSON.parse(fs.readFileSync(f, 'utf8')));
const known = new Set(Object.keys(en));
const text = (k, v) => {
  let f = en[k];
  if (f && typeof f === 'object') { const n = v && 'n' in v ? Number(v.n) : NaN; f = n === 0 && '=0' in f ? f['=0'] : n === 1 && 'one' in f ? f.one : f.other; }   // English plural forms, by the fill n
  return typeof f === 'string' ? f.replace(/\{(\w+)\}/g, (m, x) => (v && x in v ? String(v[x]) : m)) : null;
};
export const t = (k, v) => (known.has(k) ? text(k, v) ?? k : k);
export const has = () => true;
export const locale = () => 'en';
export default { t };
export const fill = (s, v) => String(s).replace(/\{(\w+)\}/g, (m, n) => (v && n in v ? String(v[n]) : m)); export const plural = () => 'other'; export const missing = () => [];

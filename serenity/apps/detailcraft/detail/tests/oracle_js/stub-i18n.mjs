// The i18n stub of the oracles: the echo `key#[["name","value"]]`; or, when DC_EN names the 0.17.0 en.json and DC_LANG_DIRS the catalogs of the Rust side
// (en.json paths joined by ':'), or, with DC_KEYONLY set, the key alone (what the in-source tests of rc_detail.rs do), the English text of a key the Rust side has too (so words compare as words) and the echo for the others.
import fs from 'node:fs';
const en = process.env.DC_EN ? JSON.parse(fs.readFileSync(process.env.DC_EN, 'utf8')) : null;
const english = new Set((process.env.DC_ENGLISH_KEYS || '').split(',').filter(Boolean));   // keys always given in the words of DC_EN, whatever else is echoed
const known = new Set((process.env.DC_LANG_DIRS || '').split(':').filter(Boolean).flatMap((f) => Object.keys(JSON.parse(fs.readFileSync(f, 'utf8')))));
const echo = (k, v) => (v === undefined || process.env.DC_KEYONLY ? k : k + '#' + JSON.stringify(Object.entries(v).map(([a, b]) => [a, String(b)])));
export const t = (k, v) => (process.env.DC_KEYONLY ? k : en && (known.has(k) || english.has(k)) && typeof en[k] === 'string' ? en[k].replace(/\{(\w+)\}/g, (m, n) => (v && n in v ? String(v[n]) : m)) : echo(k, v));
export const has = () => true;
export const locale = () => 'en';
export default { t };
export const fill = (s, v) => String(s).replace(/\{(\w+)\}/g, (m, n) => (v && n in v ? String(v[n]) : m)); export const plural = () => 'other'; export const missing = () => [];

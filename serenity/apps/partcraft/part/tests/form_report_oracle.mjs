// Node oracle for form-brep.js describeReport (PartCraft 0.17.0), with the page's catalog (0.5 en.json over 0.14.0).
//   node tests/form_report_oracle.mjs /path/to/partcraft-0.17.0/app tests/data/form_report_oracle.json
import { readFileSync, writeFileSync } from 'node:fs';
const [appArg, outArg] = process.argv.slice(2);
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
const { describeReport } = await import(new URL('form-brep.js', appDir).href);
const inputs = [];
for (const approx of [0, 1, 3]) for (const irregular of [0, 1, 2, 5]) for (const deg of [0, 0.004, 1.005, 12.3456, 179.999, -2.5, 1e21]) inputs.push({ patches: 24, level: 2, exact: 20, approx, irregular, deg });
inputs.push({ patches: 1, level: 0, exact: 1, approx: 0, irregular: 0, deg: 0 }, { patches: 1e6, level: 7, exact: 0, approx: 0, irregular: 3, deg: 5 });
const cases = inputs.map((r) => { let out; try { out = { ok: describeReport(r) }; } catch (e) { out = { error: e.message }; } return { input: r, out }; });
writeFileSync(outArg, JSON.stringify({ cases }));
console.log('ok', cases.length);

// node vstyle_cmd_oracle.mjs > vstyle_cmd_oracle.json
// Runs app/vstyle-cmd.js (CadCraft 0.17.0): readyLabel, keyLabel, shownKey (with vstyles.js's currentOf), on a small catalog.
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const I = await import(A + '/i18n.js');
const strings = { 'model3d.style.edges': 'Edges', 'model3d.style.shaded': 'Shaded', 'model3d.style.wire': 'Wireframe {x}' };
I.init({ locale: 'en', strings });
const C = await import(A + '/vstyle-cmd.js');
const { currentOf } = await import(A + '/vstyles.js');
const out = { strings };
out.labels = ['edges', 'shaded', 'wire', 'unknown', '', 'u:Mine', 'u:', 'u:x:y', 'u:Ü€'].map((k) => ({ k, ready: C.readyLabel(k), key: C.keyLabel(k) }));
const docs = [undefined, {}, { meta: {} }, { meta: { visualStyles: { current: 'shaded' } } }, { meta: { visualStyles: { current: 'bogus' } } }, { meta: { visualStyles: { current: 'u:Mine', styles: [{ name: 'Mine', from: 'edges' }] } } }, { meta: { visualStyles: { current: 'u:Gone', styles: [] } } }, { meta: { visualStyles: 5 } }];
const hosts = [undefined, null, {}, { ws3d: null }, { ws3d: {} }, { ws3d: { styleKey: 'wire' } }, { ws3d: { styleKey: '' } }];
out.shown = [];
for (const doc of docs) for (const host of hosts) out.shown.push({ current: currentOf(doc), hostKey: host?.ws3d?.styleKey ?? null, r: C.shownKey(doc, host) });
process.stdout.write(JSON.stringify(out));

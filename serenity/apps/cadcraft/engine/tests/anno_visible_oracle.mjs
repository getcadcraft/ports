// Oracle for anno_visible.rs (doc.js visible: `!(e.ann && annoHidden(this, e))`, ORS.26; CadCraft 0.17.0):
//   node anno_visible_oracle.mjs <0.17.0 app dir> > data/anno_visible_oracle.json
import path from 'node:path';
import fs from 'node:fs';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const I18n = await imp('i18n.js'); I18n.init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const { Doc } = await imp('doc.js');
const A = await imp('anno-scale-cad.js');
const doc = new Doc();
const t = (extra) => ({ type: 'text', layer: '0', x: 0, y: 0, text: 'a', h: 2, ...extra });
doc.change('s', () => {
  doc.add(t({}));                                     // 1 plain
  doc.add(t({ ann: true, as: 50 }));                  // 2 annotative at the drawing's scale
  doc.add(t({ ann: true, as: 100 }));                 // 3 at another scale
  doc.add(t({ ann: true, as: 100, asl: [25, 100] })); // 4 another scale, list lacks 50
  doc.add(t({ ann: true, as: 100, asl: [50, 100] })); // 5 list holds 50
  doc.add({ type: 'line', layer: '0', x1: 0, y1: 0, x2: 1, y2: 1, ann: true, as: 100 });   // 6 a line is not an annotative type
});
const out = { steps: [] };
const rec = (label) => out.steps.push({ label, vis: [...doc.model.values()].map((e) => [e.id, doc.visible(e), doc.editable(e)]) });
rec('start');
doc.change('m', () => { doc.setMeta({ annoScale: 50 }); });
rec('scale 50');
A.noteAnnoMulti();
rec('multi on, show all');
doc.change('m', () => { doc.setMeta({ annoAll: false }); });
rec('show all off');
doc.change('m', () => { doc.setMeta({ annoScale: 100 }); });
rec('scale 100');
doc.change('m', () => { doc.setMeta({ annoAll: undefined }); });
rec('show all again');
process.stdout.write(JSON.stringify(out));

// MP_APP=<markupcraft-0.17.0>/app PDFLIB=<a pdf-lib 1.17.1 pdf-lib.esm.js> node o_extras_of.mjs <out.json>
// pdf-read.js extrasOf (0.17.0): the keys read back for each annotation, and for a FreeText one its DS, RC and APText (apLook: the text colour and size the normal
// appearance draws; appearance states chosen by /AS; forms drawn with Do; a stream that does not inflate; no appearance). The PDF is built with pdf-lib, saved without
// object streams, and read back with a fresh document, as the page does; the output carries the PDF (base64) and the extras of every annotation.
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve(process.env.MP_APP || './app') + '/';
const lib = await import(path.resolve(process.env.PDFLIB));
const { PDFDocument, PDFName, PDFString, PDFNumber, PDFArray } = lib;
const { extrasOf } = await import(A + 'pdf-read.js');
const doc = await PDFDocument.create();
const ctx = doc.context;
const page = doc.addPage([400, 400]);
const N = (s) => PDFName.of(s);
const stream = (text, dict = {}) => ctx.register(ctx.stream(text, { Type: 'XObject', Subtype: 'Form', BBox: [0, 0, 100, 40], ...dict }));
const annots = [];
const add = (props) => { const ref = ctx.register(ctx.obj({ Type: 'Annot', Rect: [10, 10, 110, 50], ...props })); annots.push(ref); return ref; };
const names = [];
const mk = (name, props) => { names.push(name); return add(props); };
mk('freetext, plain appearance', { Subtype: 'FreeText', Contents: PDFString.of('Hello'), DA: PDFString.of('/Helv 12 Tf 0 g'), DS: PDFString.of('font: 12pt Helvetica; color: #FF0000'), RC: PDFString.of('<body><p>Hello</p></body>'), NM: PDFString.of('a1'), AP: ctx.obj({ N: stream('BT /F1 14 Tf 1 0 0 rg 4 20 Td (Hello) Tj ET') }) });
mk('freetext, no appearance', { Subtype: 'FreeText', Contents: PDFString.of('x'), DA: PDFString.of('/Helv 9 Tf 0 0 1 rg') });
mk('freetext, states', { Subtype: 'FreeText', AS: N('On'), AP: ctx.obj({ N: ctx.obj({ On: stream('BT /F1 20 Tf 0 1 0 rg (On) Tj ET'), Off: stream('BT /F1 6 Tf 0 0 0 rg (Off) Tj ET') }) }) });
mk('freetext, states without AS', { Subtype: 'FreeText', AP: ctx.obj({ N: ctx.obj({ On: stream('BT /F1 20 Tf (On) Tj ET') }) }) });
const inner = stream('BT /F2 33 Tf 0.5 0.25 0 rg (in) Tj ET');
mk('freetext, form with Do', { Subtype: 'FreeText', AP: ctx.obj({ N: stream('q 1 0 0 1 0 0 cm /Fm0 Do Q', { Resources: ctx.obj({ XObject: ctx.obj({ Fm0: inner }) }) }) }) });
mk('freetext, Do of a missing form', { Subtype: 'FreeText', AP: ctx.obj({ N: stream('/Nope Do BT /F1 8 Tf 0 g (x) Tj ET', { Resources: ctx.obj({ XObject: ctx.obj({}) }) }) }) });
mk('freetext, bad flate', { Subtype: 'FreeText', AP: ctx.obj({ N: ctx.register(ctx.stream(new Uint8Array([1, 2, 3, 4, 5]), { Type: 'XObject', Subtype: 'Form', BBox: [0, 0, 1, 1], Filter: 'FlateDecode' })) }) });
mk('freetext, AP not a dict', { Subtype: 'FreeText', AP: PDFNumber.of(5) });
mk('freetext, N a number', { Subtype: 'FreeText', AP: ctx.obj({ N: PDFNumber.of(3) }) });
mk('freetext, DS only', { Subtype: 'FreeText', DS: PDFString.of('font: 8pt Arial'), IC: [1, 0, 0], CA: 0.5 });
mk('square, DS and RC ignored', { Subtype: 'Square', DS: PDFString.of('font: 12pt Helvetica'), RC: PDFString.of('<p/>'), IC: [0, 1, 0], CA: 0.25, BE: ctx.obj({ S: N('C'), I: 1 }), Subj: PDFString.of('S') });
mk('line', { Subtype: 'Line', L: [0, 0, 50, 50], LE: [N('OpenArrow'), N('None')], CL: [1, 2, 3, 4], IT: N('LineArrow') });
mk('ink', { Subtype: 'Ink', InkList: [[1, 2, 3, 4], [5, 6]], Name: N('Note') });
page.node.set(N('Annots'), ctx.obj(annots));
const bytes = await doc.save({ useObjectStreams: false });
const doc2 = await PDFDocument.load(bytes);
const out = { pdf: Buffer.from(bytes).toString('base64'), cases: [] };
const as2 = doc2.getPage(0).node.Annots();
for (let i = 0; i < as2.size(); i++) {
  const r = as2.get(i);
  const id = r.objectNumber + 'R' + (r.generationNumber || '');
  out.cases.push({ name: names[i], id, extras: JSON.parse(JSON.stringify(extrasOf(lib, doc2.context, id), (k, v) => (v === undefined ? null : v))) });
}
fs.writeFileSync(process.argv[2], JSON.stringify(out));
console.log(out.cases.map((c) => c.name + ' ' + JSON.stringify(c.extras).slice(0, 200)).join('\n'));

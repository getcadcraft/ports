// APP=<0.17.0 app folder> node --import ./loader.mjs in_oracle.mjs > ../../../io-civil/tests/data/ifc_native_io_oracle.json
// (loader.mjs / hooks.mjs and the nm/ folder: see ../oracle_js_w5_v1/README.md). ifc-native.js productHashes / readNative / prettyJson (not exported: its
// text is run as it stands in the file) / gzip, on small hand-written IFC files, one of them with a CadCraft_Native set made by the JS itself.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import fs from 'node:fs';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const { productHashes, readNative, gzip, gunzip, hash64 } = await imp('ifc-native.js');
const { IfcFile } = await imp('ifc/model.js');
const src = fs.readFileSync(resolve(APP, 'ifc-native.js'), 'utf8');
// prettyJson is not exported: its text is run as it stands in the file
const prettyFn = new Function('prettyObj', 'const prettyJson = ' + /const prettyJson = ([^\n]*)\n/.exec(src)[1] + '\nreturn prettyJson(prettyObj);');

const head = (schema) => ['ISO-10303-21;', 'HEADER;', "FILE_DESCRIPTION(('ViewDefinition [ReferenceView]'),'2;1');", "FILE_NAME('t.ifc','2026-01-01T00:00:00',(''),(''),'x','y','');", `FILE_SCHEMA(('${schema}'));`, 'ENDSEC;', 'DATA;'];
const tail = ['ENDSEC;', 'END-ISO-10303-21;', ''];
const body = [
  "#1=IFCPROJECT('3pDcbLJL1ArRqXVD3fjo5X',$,'Proj',$,$,$,$,$,$);",
  "#2=IFCSITE('0aaaaaaaaaaaaaaaaaaaa1',$,'Site',$,$,#5,$,$,.ELEMENT.,$,$,$,$,$);",
  '#3=IFCCARTESIANPOINT((0.,0.,0.));',
  '#4=IFCAXIS2PLACEMENT3D(#3,$,$);',
  '#5=IFCLOCALPLACEMENT($,#4);',
  '#6=IFCCARTESIANPOINT((1.5,2.25,-3.));',
  '#7=IFCAXIS2PLACEMENT3D(#6,$,$);',
  '#8=IFCLOCALPLACEMENT(#5,#7);',
  '#9=IFCCARTESIANPOINTLIST3D(((0.,0.,0.),(1.2345678901,0.,0.),(0.,1.E-3,2.5E+2),(-0.1,-.5,3)));',
  '#10=IFCTRIANGULATEDFACESET(#9,.T.,((1,2,3),(1,3,4)),$);',
  "#11=IFCSHAPEREPRESENTATION($,'Body','Tessellation',(#10));",
  '#12=IFCPRODUCTDEFINITIONSHAPE($,$,(#11));',
  "#13=IFCWALL('0bbbbbbbbbbbbbbbbbbbb2',$,'Wall A \\X2\\00E9\\X0\\ it''s','Wall type',$,#8,#12,'tag1',.STANDARD.);",
  "#14=IFCWALL('0cccccccccccccccccccc3',$,$,$,$,#8,$,$,.NOTDEFINED.);",
  "#15=IFCPROPERTYSINGLEVALUE('Zeta',$,IFCLABEL('zz'),$);",
  "#16=IFCPROPERTYSINGLEVALUE('alpha',$,IFCREAL(1.23456789),$);",
  "#17=IFCPROPERTYSINGLEVALUE('Beta',$,IFCBOOLEAN(.T.),$);",
  "#18=IFCPROPERTYSET('0ddddddddddddddddddd4',$,'Pset_Test',$,(#15,#16,#17));",
  "#19=IFCRELDEFINESBYPROPERTIES('0eeeeeeeeeeeeeeeeeeee5',$,$,$,(#13,#14),#18);",
  "#20=IFCQUANTITYLENGTH('Length',$,$,12.5,$);",
  "#21=IFCQUANTITYAREA('Area',$,$,3.0000004,$);",
  "#22=IFCELEMENTQUANTITY('0fffffffffffffffffff6',$,'Qto_Wall',$,$,(#20,#21));",
  "#23=IFCRELDEFINESBYPROPERTIES('0ggggggggggggggggggg7',$,$,$,(#13),#22);",
];
const mk = (schema, lines) => [...head(schema), ...lines, ...tail].join('\n');
const plain = mk('IFC4X3_ADD2', body);
const enc = new TextEncoder();
const hashes = (text, opts) => { const h = productHashes(IfcFile.open(enc.encode(text)), opts); return h; };

// a file with the native set: elements = the hashes of the plain file
const h0 = hashes(plain);
const elements = {}; for (const [gid, h] of Object.entries(h0.items)) elements[gid] = ['el|tag-' + gid.slice(0, 3), h];
const jsonText = prettyFn({ name: 'Proj', pts: [1, 2.5, -3, 4], nested: { a: [], b: {}, c: [[1, 2], [3, 4]], d: ['x', 1], e: [1, [2, 3]] }, saved: '2026-01-01T00:00:00.000Z' });
const blob = await gzip(JSON.stringify({ json: jsonText, elements }));
let s = ''; for (let i = 0; i < blob.length; i += 0x8000) s += String.fromCharCode.apply(null, blob.subarray(i, i + 0x8000));
const emb = 'gzip+base64:' + btoa(s);
const nat = (extra, fmt = 'civilcraft-native') => [
  "#40=IFCPROPERTYSINGLEVALUE('Format',$,IFCLABEL('" + fmt + "'),$);", "#41=IFCPROPERTYSINGLEVALUE('Version',$,IFCINTEGER(1),$);", "#42=IFCPROPERTYSINGLEVALUE('JsonName',$,IFCLABEL('site.civilcraft'),$);",
  "#43=IFCPROPERTYSINGLEVALUE('JsonHash',$,IFCLABEL('" + hash64(jsonText) + "'),$);", "#44=IFCPROPERTYSINGLEVALUE('EntityHash',$,IFCLABEL('" + h0.all + "'),$);",
  "#45=IFCPROPERTYSINGLEVALUE('SavedAt',$,IFCLABEL('2026-01-01T00:00:00.000Z'),$);", ...extra,
  "#47=IFCPROPERTYSET('0hhhhhhhhhhhhhhhhhhh8',$,'CadCraft_Native',$,(#40,#41,#42,#43,#44,#45" + (extra.length ? ',#46' : '') + '));',
  "#48=IFCRELDEFINESBYPROPERTIES('0iiiiiiiiiiiiiiiiiii9',$,$,$,(#1),#47);"];
const withNative = mk('IFC4X3_ADD2', [...body, ...nat(["#46=IFCPROPERTYSINGLEVALUE('Embedded',$,IFCTEXT('" + emb + "'),$);"])]);
const noEmbed = mk('IFC4X3_ADD2', [...body, ...nat([])]);
const otherFormat = mk('IFC4X3_ADD2', [...body, ...nat([], 'other')]);
const badEmbed = mk('IFC4X3_ADD2', [...body, ...nat(["#46=IFCPROPERTYSINGLEVALUE('Embedded',$,IFCTEXT('gzip+base64:AAAA'),$);"])]);
// the plain file edited by "another program": the wall moved, a wall added, a wall removed
const edited = mk('IFC4X3_ADD2', [...body.filter((l) => !l.startsWith('#14=')).map((l) => l.replace('(1.5,2.25,-3.)', '(1.5,2.25,-2.)')), "#30=IFCWALL('0jjjjjjjjjjjjjjjjjjjj0',$,'New',$,$,#8,$,$,.NOTDEFINED.);", ...nat(["#46=IFCPROPERTYSINGLEVALUE('Embedded',$,IFCTEXT('" + emb + "'),$);"])]);
const ifc2x3 = mk('IFC2X3', body.slice(0, 12).concat(["#13=IFCWALL('0bbbbbbbbbbbbbbbbbbbb2',$,'Wall',$,$,$,$,$,$);"]));
const files = { plain, withNative, noEmbed, otherFormat, badEmbed, edited, ifc2x3 };

const out = { files: {}, cases: {}, gzip: {}, pretty: {} };
for (const [k, text] of Object.entries(files)) {
  out.files[k] = text;
  out.cases[k] = { hashes: hashes(text), big: hashes(text, { bigBytes: 1 }), native: (({ native, current }) => ({ native, current }))(await readNative(enc.encode(text))) };
}
out.gzip = { text: 'héllo wörld ✓ ' + 'abc'.repeat(50), roundtrip: await gunzip(await gzip('héllo wörld ✓ ' + 'abc'.repeat(50))), blobBase64: btoa(s), blobJson: JSON.stringify({ json: jsonText, elements }) };
out.pretty = {
  inputs: [{ name: 'Proj', pts: [1, 2.5, -3, 4], nested: { a: [], b: {}, c: [[1, 2], [3, 4]], d: ['x', 1], e: [1, [2, 3]], f: [-1.5e-7, 1e21, 0], g: [[], [1]] }, text: 'it\'s "q"\n', n: null }, [1, 2, 3], {}, [], [{ x: 1, y: 2 }, { x: 3, y: [4, 5] }]],
  outputs: [],
};
for (const o of out.pretty.inputs) out.pretty.outputs.push(prettyFn(o));
out.hashes = { a: hash64('abc'), b: hash64('') };
console.log(JSON.stringify(out));

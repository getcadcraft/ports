// The Node oracle for rvt-reader.js (BimCraft / TakeoffCraft 0.17.0, identical copies): builds synthetic OLE compound
// files (no Revit file is needed: the reader's own expectations are written out as bytes) and records what readRevit,
// checkCompoundFile, parseBasicFileInfo, parseAtom, parseTransmission and extractPng answer, including every cut-off
// length of one file (partial and not). Writes tests/data/rvt_reader_oracle.json. Run from anywhere:
//   node tests/rvt_reader_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import zlib from 'node:zlib'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3]);
const APP = path.join(REL, 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
(await imp('i18n.js')).init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const R = await imp('rvt-reader.js');
const out = process.argv[2];
fs.mkdirSync(out, { recursive: true });

const u16 = (s, bom = false) => { const b = Buffer.alloc(s.length * 2); for (let i = 0; i < s.length; i++) b.writeUInt16LE(s.charCodeAt(i), i * 2); return bom ? Buffer.concat([Buffer.from([0xff, 0xfe]), b]) : b; };
const hex = (b) => Buffer.from(b).toString('hex');

// ---- a compound file writer: [FAT][directory][mini FAT][mini stream][big streams], sector size 512 or 4096
function cfb(streams, { shift = 9, fatFirst = true, nested = null } = {}) {
  const ss = 1 << shift, mini = 64, END = 0xfffffffe, FREE = 0xffffffff, FATS = 0xfffffffd;
  const small = streams.filter((s) => s.data.length < 4096 && s.data.length > 0), big = streams.filter((s) => s.data.length >= 4096);
  // mini stream
  const miniFat = []; const miniParts = []; let nm = 0;
  for (const s of small) {
    s.mstart = nm; const n = Math.ceil(s.data.length / mini);
    for (let i = 0; i < n; i++) miniFat.push(i === n - 1 ? END : nm + i + 1);
    miniParts.push(Buffer.concat([s.data, Buffer.alloc(n * mini - s.data.length)])); nm += n;
  }
  const miniStream = Buffer.concat(miniParts);
  const per = ss / 4;
  const nMiniFatSec = Math.ceil(miniFat.length / per);
  const nMiniSec = Math.ceil(miniStream.length / ss);
  const entriesN = 1 + streams.length + (nested ? 2 : 0);
  const nDirSec = Math.ceil(entriesN / (ss / 128));
  const bigSecs = big.map((s) => Math.ceil(s.data.length / ss));
  const body = nDirSec + nMiniFatSec + nMiniSec + bigSecs.reduce((a, b) => a + b, 0);
  let nFat = 1; while (nFat * per < body + nFat) nFat++;
  // sector numbers
  let next = 0; const take = (n) => { const r = next; next += n; return r; };
  const fatAt = fatFirst ? take(nFat) : null;
  const dirAt = take(nDirSec), mfAt = nMiniFatSec ? take(nMiniFatSec) : END, msAt = nMiniSec ? take(nMiniSec) : END;
  big.forEach((s, i) => { s.start = take(bigSecs[i]); });
  const fat2 = fatFirst ? fatAt : take(nFat);
  const total = next;
  const fat = new Array(nFat * per).fill(FREE);
  const run = (start, n) => { for (let i = 0; i < n; i++) fat[start + i] = i === n - 1 ? END : start + i + 1; };
  for (let i = 0; i < nFat; i++) fat[fat2 + i] = FATS;
  run(dirAt, nDirSec); if (nMiniFatSec) run(mfAt, nMiniFatSec); if (nMiniSec) run(msAt, nMiniSec);
  big.forEach((s, i) => run(s.start, bigSecs[i]));
  // directory
  const dir = Buffer.alloc(nDirSec * ss);
  const entry = (i, name, type, left, right, child, start, size) => {
    const o = i * 128; const nb = u16(name); nb.copy(dir, o); dir.writeUInt16LE(nb.length + 2, o + 0x40); dir[o + 0x42] = type; dir[o + 0x43] = 1;
    dir.writeUInt32LE(left, o + 0x44); dir.writeUInt32LE(right, o + 0x48); dir.writeUInt32LE(child, o + 0x4c); dir.writeUInt32LE(start, o + 0x74); dir.writeUInt32LE(size, o + 0x78);
  };
  const NO = 0xffffffff;
  entry(0, 'Root Entry', 5, NO, NO, streams.length ? 1 : NO, nMiniSec ? msAt : END, miniStream.length);
  streams.forEach((s, i) => {
    const start = s.data.length === 0 ? END : s.data.length < 4096 ? s.mstart : s.start;
    entry(1 + i, s.name, 2, NO, i + 2 < 1 + streams.length + (nested ? 1 : 0) ? i + 2 : NO, NO, start, s.data.length);
  });
  if (nested) { // a storage holding one stream: its entry is the last link of the chain
    const sid = 1 + streams.length, tid = sid + 1;
    entry(sid, nested.storage, 1, NO, NO, tid, 0, 0);
    const s = nested.stream; const sm = s.data.length < 4096;
    entry(tid, s.name, 2, NO, NO, NO, 0, s.data.length); // its data is not placed (size 0 start): only the path matters
    dir.writeUInt32LE(0, tid * 128 + 0x78);
  }
  const header = Buffer.alloc(ss);
  Buffer.from([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]).copy(header);
  header.writeUInt16LE(shift === 9 ? 3 : 4, 0x1a); header.writeUInt16LE(0xfffe, 0x1c); header.writeUInt16LE(shift, 0x1e); header.writeUInt16LE(6, 0x20);
  header.writeUInt32LE(nDirSec && shift === 12 ? nDirSec : 0, 0x28); header.writeUInt32LE(nFat, 0x2c); header.writeUInt32LE(dirAt, 0x30);
  header.writeUInt32LE(4096, 0x38); header.writeUInt32LE(mfAt, 0x3c); header.writeUInt32LE(nMiniFatSec, 0x40); header.writeUInt32LE(END, 0x44); header.writeUInt32LE(0, 0x48);
  for (let i = 0; i < 109; i++) header.writeUInt32LE(i < nFat ? fat2 + i : FREE, 0x4c + i * 4);
  const secs = new Array(total).fill(null);
  const put = (at, buf) => { for (let i = 0; i * ss < buf.length; i++) secs[at + i] = Buffer.concat([buf.subarray(i * ss, (i + 1) * ss), Buffer.alloc(Math.max(0, ss - (buf.length - i * ss)))]).subarray(0, ss); };
  const fb = Buffer.alloc(nFat * ss); fat.forEach((v, i) => fb.writeUInt32LE(v, i * 4));
  put(fat2, fb); put(dirAt, dir);
  if (nMiniFatSec) { const mb = Buffer.alloc(nMiniFatSec * ss, 0xff); miniFat.forEach((v, i) => mb.writeUInt32LE(v, i * 4)); put(mfAt, mb); }
  if (nMiniSec) put(msAt, Buffer.concat([miniStream, Buffer.alloc(nMiniSec * ss - miniStream.length)]));
  big.forEach((s, i) => put(s.start, Buffer.concat([s.data, Buffer.alloc(bigSecs[i] * ss - s.data.length)])));
  return Buffer.concat([header, ...secs]);
}

// ---- stream contents
const png = (w, h, filler) => {
  const chunk = (type, data) => { const b = Buffer.alloc(12 + data.length); b.writeUInt32BE(data.length, 0); b.write(type, 4, 'latin1'); data.copy(b, 8); return b; };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4);
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk('IHDR', ihdr), chunk('IDAT', Buffer.alloc(filler, 7)), chunk('IEND', Buffer.alloc(0))]);
};
const basicText = (o) => ['Worksharing: ' + (o.ws ?? 'Not enabled'), 'Username: ' + (o.user ?? ''), 'Central Model Path: ', 'Format: ' + (o.format ?? ''), 'Build: ' + (o.build ?? ''),
  'Revit Build: ' + (o.product ?? ''), 'Last Save Path: C:\\Users\\x\\House &amp; Barn.rvt', 'Locale when saved: ENU', 'Unique Document GUID: 1f2e3d4c-0000-1111-2222-333344445555',
  'Unique Document Increments: 12', 'All Local Changes Saved To Central: ', 'junk line without colon'].join('\r\n');
const basicBytes = (o, pad = 0, bom = true) => Buffer.concat([Buffer.alloc(pad, 1), u16(basicText(o), bom)]);
const projXml = `<?xml version="1.0"?><entry xmlns="http://www.w3.org/2005/Atom" xmlns:A="urn:schemas-autodesk-com:partatom"><title>House &amp; Barn</title><updated>2024-05-01T10:00:00Z</updated><A:product>Revit</A:product><A:product-version>2024</A:product-version>` +
  `<category><term>Project</term></category><A:group><A:title>Identity Data</A:title><Project_Name displayName="Project Name" typeOfParameter="Text">House &#38; Barn</Project_Name><Author>Sam</Author></A:group><A:group><Wall_Count typeOfParameter="Integer">&#x31;2</Wall_Count></A:group><A:group></A:group></entry>`;
const famXml = `<entry><title>Chair</title><updated>2023</updated><A:product-version>2023</A:product-version><category><term>Furniture</term></category><category><term>Seating</term></category>` +
  `<A:group><A:title>Dimensions</A:title><Width displayName="Seat Width" typeOfParameter="Length" units="mm">450</Width><Height_Total typeOfParameter="Length">900</Height_Total></A:group>` +
  `<A:family><A:part><title>Small</title><Width displayName="Seat Width" typeOfParameter="Length" units="mm">400</Width><Note>a &lt; b &quot;q&quot; &unknown;</Note></A:part><A:part><Width>500</Width></A:part></A:family></entry>`;
const zipOf = (xml, method = 8, extra = {}) => {
  const raw = Buffer.from(xml, 'utf8'); const data = method === 0 ? raw : zlib.deflateRawSync(raw);
  const name = Buffer.from('project.xml'); const lh = Buffer.alloc(30); lh.writeUInt32LE(0x04034b50, 0); lh.writeUInt16LE(20, 4); lh.writeUInt16LE(extra.flags ?? 0, 6); lh.writeUInt16LE(method, 8);
  lh.writeUInt32LE(extra.noSize ? 0 : data.length, 18); lh.writeUInt32LE(raw.length, 22); lh.writeUInt16LE(name.length, 26);
  const cd = Buffer.alloc(46); cd.writeUInt32LE(0x02014b50, 0); cd.writeUInt32LE(data.length, 20); cd.writeUInt32LE(raw.length, 24); cd.writeUInt16LE(name.length, 28);
  return Buffer.concat([lh, name, data, cd, name]);
};
const transXml = '<?xml version="1.0"?><TransmissionData><ExternalFileReference><ExternalFileReferenceType>RevitLink</ExternalFileReferenceType><Path>links\\Site &amp; Roads.rvt</Path><LastSavedPath>X:\\proj\\Site.rvt</LastSavedPath><LastSavedAbsolutePath>X:\\abs\\Site.rvt</LastSavedAbsolutePath><ElementId>4021</ElementId></ExternalFileReference><ExternalFileReference><Path>keynotes.txt</Path></ExternalFileReference></TransmissionData>';
const S = (name, data) => ({ name, data: Buffer.from(data) });
const preview = Buffer.concat([Buffer.from('REVITPREVIEW\0\0\0\0'), png(80, 60, 5200)]);

const files = {};
const add = (name, buf) => { files[name] = hex(buf); return buf; };
const proj = add('project', cfb([S('BasicFileInfo', basicBytes({ format: '2024', build: '20230308_1635(x64)', product: 'Autodesk Revit 2024 (Build: 20230308_1635(x64))', user: 'sam' })),
  S('ProjectInformation', zipOf(projXml)), S('TransmissionData', Buffer.concat([Buffer.alloc(1, 9), u16(transXml, true)])), S('RevitPreview4.0', preview)]));
add('project-last', cfb([S('BasicFileInfo', basicBytes({ format: '2024', build: '', product: 'Autodesk Revit 2024 (Build: 20230308_1635(x64))' })), S('ProjectInformation', zipOf(projXml, 0)),
  S('TransmissionData', u16(transXml)), S('RevitPreview4.0', preview)], { fatFirst: false }));
add('family', cfb([S('BasicFileInfo', basicBytes({ product: 'Autodesk Revit 2017 (Build: 20160225_1515(x64))' }, 1, false)), S('PartAtom', famXml), S('RevitPreview4.0', png(10, 20, 30)), S('Big', Buffer.alloc(9000, 5))]));
add('v4', cfb([S('BasicFileInfo', basicBytes({ format: '2019' })), S('PartAtom', famXml)], { shift: 12 }));
add('nested', cfb([S('BasicFileInfo', basicBytes({ format: '2022' }))], { nested: { storage: 'Formats', stream: S('Latest', Buffer.alloc(3)) } }));
add('no-basic', cfb([S('Other', Buffer.alloc(100, 3))]));
add('zip-bad', cfb([S('BasicFileInfo', basicBytes({ format: '2024' })), S('ProjectInformation', Buffer.from('not a zip at all, just text'))]));
add('zip-method', cfb([S('BasicFileInfo', basicBytes({ format: '2024' })), S('ProjectInformation', (() => { const z = zipOf(projXml); z.writeUInt16LE(99, 8); return z; })())]));
add('zip-broken', cfb([S('BasicFileInfo', basicBytes({ format: '2024' })), S('ProjectInformation', (() => { const z = zipOf(projXml); z[40] ^= 0xff; z[41] ^= 0xff; return z; })())]));
add('zip-flag', cfb([S('BasicFileInfo', basicBytes({ format: '2024' })), S('ProjectInformation', zipOf(projXml, 8, { flags: 8, noSize: true }))]));
add('entity-bad', cfb([S('BasicFileInfo', basicBytes({ format: '2024' })), S('PartAtom', '<entry><title>x &#x110000; y</title></entry>')]));
add('entity-bad-proj', cfb([S('BasicFileInfo', basicBytes({ format: '2024' })), S('ProjectInformation', zipOf('<entry><title>x &#1114112; y</title></entry>'))]));
add('trans-bad', cfb([S('BasicFileInfo', basicBytes({ format: '2024' })), S('TransmissionData', u16('<?xml?><ExternalFileReference><Path>&#x110000;</Path></ExternalFileReference>'))]));
add('preview-none', cfb([S('BasicFileInfo', basicBytes({ format: '2024' })), S('RevitPreview4.0', Buffer.alloc(40, 2))]));
add('preview-cut', cfb([S('BasicFileInfo', basicBytes({ format: '2024' })), S('RevitPreview4.0', png(5, 5, 20).subarray(0, 60))]));
const bad = Buffer.from(files.family, 'hex'); bad.writeUInt16LE(10, 0x1e); add('shift-bad', bad);
const brokenChain = Buffer.from(files.project, 'hex'); brokenChain.writeUInt32LE(0x50, 0x30); add('dir-bad', brokenChain);
add('not-ole', Buffer.from('PK\x03\x04 this is a zip not a compound file'));
add('tiny', Buffer.from([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1, 1, 2, 3]));

const brief = (v) => ({ len: v.length, head: hex(v.subarray(0, 24)), sum: v.reduce((a, b) => a + b, 0) });
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (v instanceof Uint8Array ? brief(v) : typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const fix = (r) => r;
const err = (e) => ({ error: { message: e.message, code: e.code ?? null, expectedAtLeast: e.expectedAtLeast ?? null, sizeText: e.sizeText ?? null, needText: e.needText ?? null, unreadable: !!e.unreadable } });
const run = async (fn) => { try { return clean(fix(await fn())); } catch (e) { return err(e); } };

const cases = [];
const bytesOf = (c) => { const b = Buffer.from(files[c.file], 'hex'); return c.cut === undefined ? b : b.subarray(0, c.cut); };
const addCase = async (c) => {
  const u8 = new Uint8Array(bytesOf(c));
  c.read = await run(() => R.readRevit(u8, c.name, { partial: !!c.partial }));
  c.check = clean(await R.checkCompoundFile(u8));
  cases.push(c);
};
for (const [f, n] of [['project', 'House.rvt'], ['project-last', 'House.rvt'], ['family', 'Chair.rfa'], ['family', 'Chair.RFT'], ['family', 'data.bin'], ['project', 'noext'], ['project', 'T.rte'], ['v4', 'v4.rfa'], ['nested', 'n.rvt'],
  ['no-basic', 'a.rvt'], ['zip-bad', 'z.rvt'], ['zip-method', 'z.rvt'], ['zip-broken', 'z.rvt'], ['zip-flag', 'z.rvt'], ['entity-bad', 'e.rfa'], ['entity-bad-proj', 'e.rvt'], ['trans-bad', 't.rvt'],
  ['preview-none', 'p.rvt'], ['preview-cut', 'p.rvt'], ['shift-bad', 's.rvt'], ['dir-bad', 'd.rvt'], ['not-ole', 'x.rvt'], ['tiny', 'x.rvt']]) {
  await addCase({ file: f, name: n });
  if (f === 'v4' || f === 'family' || f === 'project') await addCase({ file: f, name: n, partial: true });
}
// every cut-off length of the project file (sector steps and one mid-sector), partial and not; some for the family and v4 files
const cuts = (f, step, extra = []) => { const n = files[f].length / 2; const ks = new Set(extra); for (let k = 0; k <= n; k += step) ks.add(k); ks.add(n - 1); return [...ks].sort((a, b) => a - b); };
for (const k of cuts('project', 512, [100, 511, 513, 700, 5000])) for (const partial of [false, true]) await addCase({ file: 'project', name: 'House.rvt', cut: k, partial });
for (const k of cuts('project-last', 512, [1000])) await addCase({ file: 'project-last', name: 'House.rvt', cut: k, partial: true });
for (const k of cuts('family', 512)) await addCase({ file: 'family', name: 'Chair.rfa', cut: k, partial: true });
for (const k of cuts('v4', 4096, [4100, 6000])) await addCase({ file: 'v4', name: 'v4.rfa', cut: k, partial: true });

// ---- the parsers on their own
const units = [];
const un = async (kind, input, fn) => units.push({ kind, input, out: await run(fn) });
const B = (s, bom, pad = 0) => Buffer.concat([Buffer.alloc(pad, 1), u16(s, bom)]);
const infos = [
  ['plain', B('Worksharing: Not enabled\r\nFormat: 2025\r\nBuild: 20240101\r\nUsername: a b ', true)],
  ['unaligned', B('Worksharing: x\nFormat: Autodesk 2019 stuff\nLocale when saved: ENU\u0001\u0002junk\ufffd', false, 1)],
  ['no-marker', B('Format: 2025\r\n', true)],
  ['product-only', B('Worksharing: x\nRevit Build: Autodesk Revit 2017 (Build: 20160225_1515(x64))\n', true)],
  ['product-2', B('Worksharing: x\nRevit Build: Revit 2020 beta (Build: 9)\nBuild: given\n', true)],
  ['long-key', B('Worksharing: x\n' + 'k'.repeat(81) + ': v\nab: ok\na: short\n: none\nBuild:\t tab \r\n  Format :  2022  \n', true)],
  ['dup', B('Worksharing: x\nFormat: 2020\nFormat: 2021\nBuild: 1\nBuild: 2\n', true)],
  ['empty', Buffer.alloc(0)], ['odd', Buffer.from([0x57, 0, 0x6f])],
];
for (const [n, b] of infos) await un('basic', { name: n, hex: hex(b) }, () => R.parseBasicFileInfo(new Uint8Array(b)));
for (const [n, x] of [['project', projXml], ['family', famXml], ['empty', ''], ['bad-entity', '<title>&#x110000;</title>'], ['no-title-part', '<A:part a="b"><Width>1</Width></A:part><A:part></A:part>']])
  await un('atom', { name: n, xml: x }, () => R.parseAtom(x));
for (const [n, b] of [['trans', Buffer.concat([Buffer.alloc(1, 9), u16(transXml, true)])], ['trans-aligned', u16(transXml)], ['none', Buffer.from('nothing')], ['empty', Buffer.alloc(0)]])
  await un('trans', { name: n, hex: hex(b) }, () => R.parseTransmission(new Uint8Array(b)));
for (const [n, b] of [['preview', preview], ['no-png', Buffer.alloc(50)], ['cut', png(3, 4, 10).subarray(0, 40)], ['short', Buffer.from([0x89, 0x50, 0x4e, 0x47])], ['ihdr-cut', Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0, 0, 0, 0]), Buffer.from([0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1])])]])
  await un('png', { name: n, hex: hex(b) }, () => R.extractPng(new Uint8Array(b)));
for (const [n, b] of [['ole', Buffer.from(proj.subarray(0, 8))], ['not', Buffer.from('abcdefgh')], ['short', Buffer.from([0xd0, 0xcf])]]) units.push({ kind: 'isole', input: { name: n, hex: hex(b) }, out: R.isOleFile(new Uint8Array(b)) });

fs.writeFileSync(path.join(out, 'rvt_reader_oracle.json'), JSON.stringify({ files, cases, units }));
console.log('files', Object.keys(files).length, 'cases', cases.length, 'units', units.length, 'bytes', fs.statSync(path.join(out, 'rvt_reader_oracle.json')).size);

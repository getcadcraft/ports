// node o_threedxml.mjs > ../data/threedxml_oracle.json   (MC_APP = a 0.17.0 app folder; default ./app)
// convert/threedxml.js: read3dxml on archives built here (stored and deflated members, assemblies, strips and fans, colours, bad input).
import path from 'node:path';
import zlib from 'node:zlib';
import { pathToFileURL } from 'node:url';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const T = await import(pathToFileURL(path.resolve(A + 'convert/threedxml.js')).href);
const crc = (b) => { let c, t = []; for (let n = 0; n < 256; n++) { c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } let r = 0xffffffff; for (const x of b) r = t[(r ^ x) & 255] ^ (r >>> 8); return (r ^ 0xffffffff) >>> 0; };
function zip(files, { eocdAt } = {}) {
  const parts = [], cd = []; let off = 0;
  for (const f of files) {
    const nm = Buffer.from(f.name), raw = Buffer.from(f.data);
    const method = f.method ?? 8, body = method === 8 ? zlib.deflateRawSync(raw) : raw;
    const lh = Buffer.alloc(30); lh.writeUInt32LE(0x04034b50, 0); lh.writeUInt16LE(20, 4); lh.writeUInt16LE(method, 8); lh.writeUInt32LE(crc(raw), 14); lh.writeUInt32LE(body.length, 18); lh.writeUInt32LE(raw.length, 22); lh.writeUInt16LE(nm.length, 26);
    parts.push(lh, nm, body);
    const ch = Buffer.alloc(46); ch.writeUInt32LE(0x02014b50, 0); ch.writeUInt16LE(20, 4); ch.writeUInt16LE(20, 6); ch.writeUInt16LE(method, 10); ch.writeUInt32LE(crc(raw), 16); ch.writeUInt32LE(body.length, 20); ch.writeUInt32LE(raw.length, 24); ch.writeUInt16LE(nm.length, 28); ch.writeUInt32LE(off, 42);
    cd.push(ch, nm); off += 30 + nm.length + body.length;
  }
  const cdb = Buffer.concat(cd), e = Buffer.alloc(22); e.writeUInt32LE(0x06054b50, 0); e.writeUInt16LE(files.length, 8); e.writeUInt16LE(files.length, 10); e.writeUInt32LE(cdb.length, 12); e.writeUInt32LE(off, 16);
  return Buffer.concat([...parts, cdb, e]);
}
const man = (root) => `<?xml version="1.0"?><Manifest xmlns="x"><Root>${root}</Root></Manifest>`;
const rep = (pos, faces, attrs = 'type="PolygonalRepType"', extra = '') => `<?xml version="1.0"?><XMLRepresentation xmlns:xsi="x"><Root xsi:type="BagRepType"><Rep ${attrs}>${extra}<Faces>${faces}</Faces><VertexBuffer><Positions>${pos}</Positions></VertexBuffer></Rep></Root></XMLRepresentation>`;
const struct = (inner, root = '') => `<?xml version="1.0"?><Model_3dxml xmlns="http://www.3ds.com/xsd/3DXML"><ProductStructure ${root}>${inner}</ProductStructure></Model_3dxml>`;
const ref3 = (id, name) => `<Reference3D id="${id}" name="${name}"/>`;
const rrep = (id, file) => `<ReferenceRep id="${id}" associatedFile="${file}"/>`;
const irep = (id, by, of) => `<InstanceRep id="${id}"><IsAggregatedBy>${by}</IsAggregatedBy><IsInstanceOf>${of}</IsInstanceOf></InstanceRep>`;
const inst = (id, by, of, m, name = '') => `<Instance3D id="${id}" ${name ? `name="${name}"` : ''}><IsAggregatedBy>${by}</IsAggregatedBy><IsInstanceOf>${of}</IsInstanceOf>${m ? `<RelativeMatrix>${m}</RelativeMatrix>` : ''}</Instance3D>`;
const CUBE = '0 0 0 1 0 0 1 1 0 0 1 0 0 0 1 1 0 1 1 1 1 0 1 1';
const base = (o = {}) => [{ name: 'Manifest.xml', data: man('product.3dxml') }, { name: 'product.3dxml', data: struct(ref3(1, 'Asm') + ref3(2, 'Bolt') + rrep(3, 'urn:3DXML:bolt.3DRep') + irep(4, 2, 3) + inst(5, 1, 2, '1 0 0 0 1 0 0 0 1 10 0 0', 'B1') + inst(6, 1, 2, '0 1 0 -1 0 0 0 0 1 0 5 0'), 'root="1"') }, { name: 'bolt.3DRep', data: rep(CUBE, '<Face triangles="0 1 2 0 2 3 4 5 6 4 6 7"/><Face strips="0 1 3 2 6 7" fans="0 1 2 3,4 5 6"><SurfaceAttributes><Color red="1" green="0.5" blue="0.25"/></SurfaceAttributes></Face>', 'type="PolygonalRepType" solid="1"') }, ...(o.extra || [])];
const run = (files, opt) => { const b = Array.isArray(files) ? zip(files, opt) : files; return T.read3dxml(new Uint8Array(b)).then((r) => ({ r })).catch((e) => ({ err: e.code || String(e.message), vars: e.vars || {} })).then((x) => ({ b64: Buffer.from(b).toString('base64'), ...x })); };
const cases = [];
const add = async (name, files, opt) => cases.push({ name, ...(await run(files, opt)) });
await add('assembly', base());
await add('stored', base().map((f) => ({ ...f, method: 0 })));
await add('flat', [{ name: 'Manifest.xml', data: man('p.3dxml') }, { name: 'dir/p.3dxml', data: struct(ref3('a', 'Solo') + rrep('r', 'q.3DRep') + irep('i', 'a', 'r')) }, { name: 'dir/q.3DRep', data: rep(CUBE, '<Face triangles="0 1 2"/>') }]);
await add('lower-manifest', [{ name: 'manifest.xml', data: man('urn:3DXML:p.3dxml') }, { name: 'p.3dxml', data: struct(ref3('a', 'Solo') + rrep('r', 'q.3DRep#1') + irep('i', 'a', 'r'), 'root="a"') }, { name: 'q.3DRep', data: rep(CUBE, '<Face triangles="0 1 2" ><SurfaceAttributes><Color red="0.1"/></SurfaceAttributes></Face>', 'type="PolygonalRepType"', '<SurfaceAttributes><Color red="0.9" green="0.9" blue="0.9"/></SurfaceAttributes>') }]);
await add('rep colour', [{ name: 'Manifest.xml', data: man('p.3dxml') }, { name: 'p.3dxml', data: struct(ref3('a', 'Solo') + rrep('r', 'q.3DRep') + irep('i', 'a', 'r')) }, { name: 'q.3DRep', data: rep(CUBE, '<Face triangles="0 1 2"/>', 'type="PolygonalRepType"', '<SurfaceAttributes><Color red="0.9" green="0.8" blue="0.7"/></SurfaceAttributes>') }]);
await add('bad index', [{ name: 'Manifest.xml', data: man('p.3dxml') }, { name: 'p.3dxml', data: struct(ref3('a', 'Solo') + rrep('r', 'q.3DRep') + irep('i', 'a', 'r')) }, { name: 'q.3DRep', data: rep(CUBE, '<Face triangles="0 1 2 0 1 99 -1 0 1 0.5 1 2"/>') }]);
await add('bad matrix', base({}).map((f) => f.name === 'product.3dxml' ? { ...f, data: f.data.replace('1 0 0 0 1 0 0 0 1 10 0 0', '1 2 3').replace('0 1 0 -1 0 0 0 0 1 0 5 0', '1 0 0 0 1 0 0 0 1 0 0 NaN') } : f));
await add('no manifest', base().filter((f) => f.name !== 'Manifest.xml'));
await add('no root', [{ name: 'Manifest.xml', data: '<Manifest/>' }]);
await add('member missing', [{ name: 'Manifest.xml', data: man('gone.3dxml') }]);
await add('no structure', [{ name: 'Manifest.xml', data: man('p.3dxml') }, { name: 'p.3dxml', data: '<a><b/></a>' }]);
await add('no tessellation', [{ name: 'Manifest.xml', data: man('p.3dxml') }, { name: 'p.3dxml', data: struct(ref3('a', 'Solo')) }]);
await add('missing rep', [{ name: 'Manifest.xml', data: man('p.3dxml') }, { name: 'p.3dxml', data: struct(ref3('a', 'Solo') + rrep('r', 'nope.3DRep') + irep('i', 'a', 'r')) }]);
await add('non-polygonal', [{ name: 'Manifest.xml', data: man('p.3dxml') }, { name: 'p.3dxml', data: struct(ref3('a', 'Solo') + rrep('r', 'q.3DRep') + irep('i', 'a', 'r')) }, { name: 'q.3DRep', data: rep(CUBE, '<Face triangles="0 1 2"/>', 'type="ExactRep"') }]);
await add('cycle', [{ name: 'Manifest.xml', data: man('p.3dxml') }, { name: 'p.3dxml', data: struct(ref3('a', 'A') + ref3('b', 'B') + rrep('r', 'q.3DRep') + irep('i', 'a', 'r') + inst('x', 'a', 'b', '1 0 0 0 1 0 0 0 1 0 0 0') + inst('y', 'b', 'a', '1 0 0 0 1 0 0 0 1 1 0 0'), 'root="a"') }, { name: 'q.3DRep', data: rep(CUBE, '<Face triangles="0 1 2"/>') }]);
await add('entities', [{ name: 'Manifest.xml', data: man('p.3dxml') }, { name: 'p.3dxml', data: struct(ref3('a', 'A &amp; B &lt;1&gt; &quot;q&quot; &apos;s&apos; &#65; &bogus;') + rrep('r', 'q.3DRep') + irep('i', 'a', 'r')) }, { name: 'q.3DRep', data: '<?xml version="1.0"?><!-- c --><X><Rep type="PolygonalRepType"><Face triangles="0 1 2"/><![CDATA[ignored]]><VertexBuffer><Positions><![CDATA[0 0 0, 1 0 0, 0 1 0]]></Positions></VertexBuffer></Rep></X>' }]);
await add('single quotes and spaces', [{ name: 'Manifest.xml', data: man('p.3dxml') }, { name: 'p.3dxml', data: struct("<Reference3D  id = 'a'  name = 'Q'  />" + "<ReferenceRep id='r' associatedFile='q.3DRep'/>" + irep('i', 'a', 'r')) }, { name: 'q.3DRep', data: rep(CUBE, "<Face  triangles = '0 1 2' />") }]);
let deep = ''; for (let i = 0; i < 210; i++) deep += '<n>'; await add('too deep', [{ name: 'Manifest.xml', data: man('p.3dxml') }, { name: 'p.3dxml', data: deep }]);
let chain = ref3('n0', 'N0') + rrep('r', 'q.3DRep') + irep('i', 'n0', 'r'); for (let i = 1; i < 70; i++) chain += ref3('n' + i, 'N' + i) + inst('c' + i, 'n' + (i - 1), 'n' + i, '1 0 0 0 1 0 0 0 1 0 0 1') + irep('j' + i, 'n' + i, 'r');
await add('deep chain', [{ name: 'Manifest.xml', data: man('p.3dxml') }, { name: 'p.3dxml', data: struct(chain, 'root="n0"') }, { name: 'q.3DRep', data: rep(CUBE, '<Face triangles="0 1 2"/>') }]);
await add('not zip', Buffer.from('hello world, not a zip file at all'));
await add('tiny', Buffer.from('PK'));
await add('method 12', base().map((f) => ({ ...f })).map((f, i) => f), {});
{ const b = zip(base()); const at = b.indexOf(Buffer.from([0x50, 0x4b, 0x01, 0x02])); const w = Buffer.from(b); w.writeUInt16LE(12, at + 10); await add('zip method', w); }
{ const b = Buffer.from(zip(base())); const at = b.indexOf(Buffer.from([0x50, 0x4b, 0x01, 0x02])); b.writeUInt32LE(0, at); await add('zip damaged', b); }
{ const b = Buffer.from(zip(base())); const at = b.lastIndexOf(Buffer.from([0x50, 0x4b, 0x03, 0x04])); b.writeUInt32LE(0, at); await add('zip damaged local', b); }
await add('duplicate names', [...base(), { name: 'BOLT.3DRep', data: rep(CUBE, '<Face triangles="0 2 1"/>') }]);
{ const big = zip(base()); await add('trailing comment', Buffer.concat([big.subarray(0, big.length - 2), Buffer.from([4, 0]), Buffer.from('abcd')])); }
const many = []; for (let i = 0; i < 40; i++) many.push(`<Face triangles="${'0 1 2 '.repeat(50)}"/>`);
await add('many faces', [...base().slice(0, 2), { name: 'bolt.3DRep', data: rep(CUBE, many.join('')) }]);
console.log(JSON.stringify(cases));

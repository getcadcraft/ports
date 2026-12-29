// Oracle for lbrn_read.rs (lbrn-read.js; CadCraft 0.17.0):
//   node lbrn_read_oracle.mjs <0.17.0 app dir> > data/lbrn_read_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const { readLbrn, parseVertList, parsePrimList } = await import(path.join(APP, 'lbrn-read.js'));

const cut = (i, extra = '', attrs = 'type="Cut"') => `<CutSetting ${attrs}><index Value="${i}"/><name Value="L${i}"/><maxPower Value="60"/><speed Value="20"/><numPasses Value="2"/>${extra}</CutSetting>`;
const shape = (type, cut, xf, attrs, body = '') => `<Shape Type="${type}" CutIndex="${cut}" ${attrs}><XForm>${xf}</XForm>${body}</Shape>`;
const proj = (body, ver = '1') => `<?xml version="1.0" encoding="UTF-8"?>\n<LightBurnProject AppVersion="1.4" FormatVersion="${ver}">${body}</LightBurnProject>\n`;
// a PNG header only: 8 byte signature, IHDR length+type, width, height
const png = (w, h) => { const b = Buffer.alloc(33); Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]).copy(b); b.writeUInt32BE(13, 8); b.write('IHDR', 12); b.writeUInt32BE(w, 16); b.writeUInt32BE(h, 20); return b.toString('base64'); };
const bmp = (w, h) => { const b = Buffer.alloc(40); b.write('BM'); b.writeUInt32LE(40, 14); b.writeInt32LE(w, 18); b.writeInt32LE(h, 22); return b.toString('base64'); };
const gif = (w, h) => { const b = Buffer.alloc(16); b.write('GIF89a'); b.writeUInt16LE(w, 6); b.writeUInt16LE(h, 8); return b.toString('base64'); };

const cases = [];
const add = (name, text, missing = []) => cases.push({ name, text, missing });

add('layers', proj(
  cut(0) + cut(1, '<minPower Value="10"/><kerf Value="0.3"/><zOffset Value="1.5"/><Weird Value="1"/>') +
  `<CutSetting type="Scan"><index Value="2"/><name Value="Fill"/><maxPower Value="40"/><speed Value="100"/><interval Value="0.1"/><angle Value="45"/><bidir Value="1"/><crossHatch Value="1"/><doOutput Value="0"/></CutSetting>` +
  `<CutSetting type="Cut"><index Value="3"/><name Value="Fill"/><maxPower Value="150"/><speed Value="5"/><SubLayer type="Scan"><maxPower Value="20"/><speed Value="9"/></SubLayer><SubLayer type="Image"/><SubLayer type="Cut"><maxPower Value="1"/></SubLayer><SubLayer type="Scan"/><SubLayer type="Scan"/></CutSetting>` +
  `<CutSetting_Img><index Value="4"/><name Value="Pic"/><maxPower Value="30"/><speed Value="50"/><minPower Value="5"/><interval Value="0.2"/></CutSetting_Img>` +
  `<CutSetting type="Bogus"><index Value="5"/><name Value="a/b:c"/></CutSetting>` +
  `<CutSetting type="Cut"><index Value="30"/></CutSetting><CutSetting type="Cut"><index Value="3"/></CutSetting><CutSetting type="Cut"><index Value="1000"/></CutSetting>` +
  `<CutSetting type="Offset Fill"><index Value="6"/><priority Value="3"/><interval Value="0.05"/><maxPower Value="10"/><speed Value="1"/><kerf Value="-2.5"/></CutSetting>` +
  shape('Rect', 0, '1 0 0 1 10 10', 'W="10" H="5" Cr="0"') + shape('Rect', 9, '1 0 0 1 0 0', 'W="1" H="1"')));
add('rects', proj(cut(0) +
  shape('Rect', 0, '1 0 0 1 10 10', 'W="10" H="5" Cr="0"') +
  shape('Rect', 0, '0 1 -1 0 5 5', 'W="10" H="6" Cr="1"') +
  shape('Rect', 0, '1 0 0 -1 5 5', 'W="10" H="6" Cr="1"') +
  shape('Rect', 0, '2 0 0 1 5 5', 'W="10" H="6" Cr="1"') +
  shape('Rect', 0, '2 0.5 0 1 5 5', 'W="10" H="6" Cr="3"') +
  shape('Rect', 0, '1 0 0 1 0 0', 'W="10" H="6" Cr="-1"') +
  shape('Rect', 0, '1 0 0 1 0 0', 'W="10" H="6" Cr="100"') +
  shape('Rect', 0, '1 0 0 1 0 0', 'W="0" H="6"') +
  shape('Rect', 0, '1 0 0 1 0 0', 'W="x" H="6"')));
add('ellipses', proj(cut(0) +
  shape('Ellipse', 0, '1 0 0 1 3 4', 'Rx="5" Ry="5"') +
  shape('Ellipse', 0, '1 0 0 1 3 4', 'Rx="5" Ry="2"') +
  shape('Ellipse', 0, '0.8 0.6 -0.6 0.8 3 4', 'Rx="5" Ry="2"') +
  shape('Ellipse', 0, '1 1 0 1 3 4', 'Rx="5" Ry="2"') +
  shape('Ellipse', 0, '1 0 0 1 3 4', 'Rx="0" Ry="2"') +
  shape('Ellipse', 0, '1 1 1 1 3 4', 'Rx="2" Ry="2"')));
const vl = 'V0 0c0x1c0y2V10 0c0x11c0y3c1x9c1y-2V10 10V0 10';
add('paths', proj(cut(0) +
  shape('Path', 0, '1 0 0 1 0 0', '', `<VertList>${vl}</VertList><PrimList>L0 1B1 2L2 3L3 0</PrimList>`) +
  shape('Path', 1, '1 0 0 1 5 5', '', '<VertList>V0 0V1 0V1 1V0 1</VertList><PrimList>LineClosed</PrimList>') +
  shape('Path', 0, '1 0 0 1 0 0', '', '<VertList>V0 0V1 0V1 1</VertList><PrimList>Line</PrimList>') +
  shape('Path', 0, '1 0 0 1 0 0', '', '<VertList>V0 0V1 0</VertList><PrimList>L0 1</PrimList>') +
  shape('Path', 0, '1 0 0 1 0 0', '', '<VertList>V0 0V1 0V2 2</VertList><PrimList>L0 1L1 0L2 2</PrimList>') +
  shape('Path', 0, '1 0 0 1 0 0', '', '<V vx="0" vy="0"/><V vx="3" vy="0" c0x="4" c0y="1" c1x="2" c1y="-1"/><V vx="3" vy="3"/><P T="L" p0="0" p1="1"/><P T="B" p0="1" p1="2"/>') +
  shape('Path', 0, '1 0 0 1 0 0', 'VertID="7"', '<VertList>V0 0V2 0V2 2</VertList><PrimList>L0 1L1 2</PrimList>') +
  shape('Path', 0, '2 0 0 2 0 0', 'VertID="7" PrimID="9"', '') +
  shape('Path', 0, '1 0 0 1 0 0', 'PrimID="9"', '<VertList>V0 0V1 1</VertList>') +
  shape('Path', 0, '1 0 0 1 0 0', '', '<VertList>V0 0V1 x</VertList><PrimList>L0 1</PrimList>') +
  shape('Path', 0, '1 0 0 1 0 0', '', '<VertList>V0 0V1 1</VertList><PrimList>L0 5</PrimList>') +
  shape('Path', 0, '1 0 0 1 0 0', '', '<VertList>V1e2 .5c0x1c0y</VertList><PrimList>L0 0</PrimList>') +
  shape('Path', 0, '1 0 0 1 0 0', '', '<VertList>V1 2 V3 4</VertList><PrimList>B0 1</PrimList>')));
add('text', proj(cut(0) +
  shape('Text', 0, '1 0 0 1 5 5', 'Str="Hello&#10;World" H="4" Font="Arial,-1,100,5,50,0,0,0,0,0" Ah="1" Av="2"') +
  shape('Text', 0, '2 0 0 1 5 5', 'Str="Wide" H="4" Font="Arial,-1,100,5,75,1,0,0,0,0" Ah="2" Av="1" LS="1"') +
  shape('Text', 0, '1 0 0.3 1 5 5', 'Str="Slant" H="4" LnS="2"') +
  shape('Text', 0, '1 0 0 1 5 5', 'Str="NoFont" H="4" Font="Missing Sans,-1"', '<BackupPath><XForm>1 0 0 1 1 1</XForm><VertList>V0 0V1 1</VertList><PrimList>L0 1</PrimList></BackupPath>') +
  shape('Text', 0, '1 0 0 1 5 5', 'Str="NoFont2" H="4" Font="Missing Sans,-1"') +
  shape('Text', 0, '1 0 0 -1 5 5', 'Str="Mirror" H="4"') +
  shape('Text', 0, '1 0 0 1 5 5', 'Str="  " H="4"') +
  shape('Text', 0, '1 0 0 1 5 5', 'Str="Zero" H="0"') +
  shape('Text', 0, '0 0 0 0 5 5', 'Str="Flat" H="3"')
), ['Missing Sans']);
add('bitmaps', proj(cut(0) +
  shape('Bitmap', 0, '1 0 0 1 20 20', `W="30" H="20" Data="${png(300, 200)}" Gamma="1.5" Contrast="2"`) +
  shape('Bitmap', 0, '1 0 0 1 20 20', `W="30" H="20" Data="${bmp(10, -20)}"`) +
  shape('Bitmap', 0, '0 1 -1 0 20 20', `W="30" H="20" Data="${gif(40, 50)}"`) +
  shape('Bitmap', 0, '1 0 0 1 20 20', 'W="30" H="20" Data="!!!"') +
  shape('Bitmap', 0, '1 0 0 1 20 20', `W="0" H="20" Data="${png(3, 3)}"`) +
  shape('Bitmap', 0, '1 0 0 1 20 20', 'W="30" H="20"', `<Data>${png(7, 9).replace(/(.{10})/g, '$1 \n')}</Data>`) +
  shape('Bitmap', 0, '1 0 0 1 20 20', `W="30" H="20" Data="${png(7, 9)}"`)));
add('groups', proj(cut(0) + cut(1) +
  shape('Group', 0, '1 0 0 1 10 0', '', '<Children>' + shape('Rect', 0, '1 0 0 1 1 1', 'W="2" H="2"') + shape('Group', 0, '1 0 0 1 5 0', '', '<Children>' + shape('Ellipse', 1, '1 0 0 1 0 0', 'Rx="1" Ry="1"') + '</Children>') + '</Children>') +
  shape('Group', 0, '1 0 0 1 0 0', '') + shape('Gizmo', 0, '1 0 0 1 0 0', '') + shape('', 0, '1 0 0 1 0 0', 'Type=""') +
  `<Notes Notes="remember"/><VariableText/>`));
add('xforms', proj(cut(0) + shape('Rect', 0, '1 0 0 1', 'W="2" H="2"') + shape('Rect', 0, '1 0 0 1 x 0', 'W="2" H="2"') + shape('Rect', 0, '1e10 0 0 1 0 0', 'W="2" H="2"') +
  `<Shape Type="Rect" CutIndex="0" W="2" H="2"/>` + `<Shape Type="Rect" CutIndex="0x1" W="2" H="2"/>` + `<Shape Type="Rect" CutIndex="-4" W="2" H="2"/>`));
add('empty', proj(''));
add('selfclosing', '<LightBurnProject FormatVersion="2"/>');
add('selfclosing_ws', '\uFEFF<LightBurnProject FormatVersion="2" />\n  ');
add('comments_after', proj(cut(0)).trimEnd() + '\n<!-- a --> <!-- b -->\n');
add('bad_comment_after', proj(cut(0)).trimEnd() + '\n<!-- a --> junk\n');
add('truncated', '<LightBurnProject FormatVersion="2"><CutSetting type="Cut">');
add('truncated2', '<LightBurnProject FormatVersion="2"><Shape Type="Rect"/>');
add('wrongroot', '<svg xmlns="http://www.w3.org/2000/svg"></svg>');
add('notxml', 'hello world');
add('mismatch', '<LightBurnProject><a></b></LightBurnProject>');
add('empty_text', '');
add('entities', proj(`<CutSetting type="Cut"><index Value="0"/><name Value="A&amp;B &#65;&#x42; &bogus;"/></CutSetting>`));
add('prefixed', '<lb:LightBurnProject xmlns:lb="x" lb:FormatVersion="3"><lb:CutSetting type="Cut"><lb:index Value="2"/></lb:CutSetting></lb:LightBurnProject>');
add('cdata', proj(`<CutSetting type="Cut"><index><![CDATA[7]]></index><name>  Spaced   name </name><maxPower>55</maxPower><speed>3</speed></CutSetting>`));
add('priorities', proj(cut(0) + cut(1) + cut(2) + '<CutSetting type="Cut"><index Value="2"/></CutSetting>').replace('<index Value="1"/>', '<index Value="1"/><priority Value="-1"/>'));
add('deep', '<LightBurnProject>' + '<a>'.repeat(300) + '</a>'.repeat(300) + '</LightBurnProject>');
add('deep_ok', proj(cut(0)) .replace('</LightBurnProject>', '<x>'.repeat(200) + '</x>'.repeat(200) + '</LightBurnProject>'));

const cleanErr = (e) => e.message;
const out = { cases: [], vert: [], prim: [] };
for (const c of cases) {
  let r;
  try {
    const x = readLbrn(c.text, { hasFont: (f) => (c.missing.includes(f) ? false : null) });
    r = { ok: {
      formatVersion: x.formatVersion, layers: x.layers, job: x.job, entities: x.entities, blocks: x.blocks,
      pictures: x.pictures.map((p) => ({ key: p.key, name: p.name, mime: p.mime, w: p.w, h: p.h, len: p.bytes.length })),
      shapes: x.shapes, used: x.used, counts: [x.counts.rect, x.counts.ellipse, x.counts.path, x.counts.text, x.counts.picture, x.counts.group], skipped: x.skipped } };
  } catch (e) { r = { err: cleanErr(e) }; }
  out.cases.push({ name: c.name, text: c.text, missing: c.missing, ...r });
}
for (const s of ['V0 0', 'V1 2c0x3c0y4c1x5c1y6V7 8', ' V1 2 V3 4 ', 'V1 2c0x3', 'V1', 'x', '', 'V.5 -.5e2', 'V1 2c1x1c1y1c0x2c0y2', 'V1 2 c2x3', 'V+1 -2e+1', 'V1e 2', 'V1. 2.c0x 5.']) out.vert.push({ s, r: parseVertList(s) });
for (const [s, n] of [['L0 1B1 2', 3], ['LineClosed', 4], ['Line', 1], ['PrimPolyline', 3], ['LineClosed', 2], ['L0', 3], ['L0 1x', 3], ['', 3], [' L12 34 ', 3], ['B 1 2', 3], ['L1 2L3', 5], ['LineClosed ', 3]]) out.prim.push({ s, n, r: parsePrimList(s, n) });
console.log(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v)));

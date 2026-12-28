// Oracle for docx_read.rs and xmlnode.rs (docx-read.js, cvt2d/xml.js; CadCraft 0.17.0):
//   node docx_read_oracle.mjs <0.17.0 app dir> > data/docx_read_oracle.json
// Each case is a set of archive parts (text, or { hex } for bytes); the test builds a stored zip from them on each side.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
const APP = process.argv[2];
const R = await import(path.join(APP, 'docx-read.js'));
const X = await import(path.join(APP, 'cvt2d/xml.js'));
const u16 = (n) => [n & 255, (n >> 8) & 255], u32 = (n) => [n & 255, (n >> 8) & 255, (n >> 16) & 255, (n >>> 24) & 255];
function zipOf(parts) {
  const out = [], cd = [];
  for (const [name, v] of Object.entries(parts)) {
    const data = typeof v === 'string' ? Buffer.from(v, 'utf8') : Buffer.from(v.hex, 'hex');
    const nb = Buffer.from(name), crc = zlib.crc32(data), off = out.length;
    out.push(...u32(0x04034b50), ...u16(20), ...u16(0x0800), ...u16(0), ...u16(0), ...u16(0x21), ...u32(crc), ...u32(data.length), ...u32(data.length), ...u16(nb.length), ...u16(0), ...nb, ...data);
    cd.push(...u32(0x02014b50), ...u16(20), ...u16(20), ...u16(0x0800), ...u16(0), ...u16(0), ...u16(0x21), ...u32(crc), ...u32(data.length), ...u32(data.length), ...u16(nb.length), ...u16(0), ...u16(0), ...u16(0), ...u16(0), ...u32(0), ...u32(off), ...nb);
  }
  const n = Object.keys(parts).length, start = out.length;
  return new Uint8Array([...out, ...cd, ...u32(0x06054b50), ...u16(0), ...u16(0), ...u16(n), ...u16(n), ...u32(cd.length), ...u32(start), ...u16(0)]);
}
const NS = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"';
const doc = (body) => `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<w:document ${NS}><w:body>${body}</w:body></w:document>`;
const P = (inner, ppr = '') => `<w:p>${ppr ? `<w:pPr>${ppr}</w:pPr>` : ''}${inner}</w:p>`;
const Rn = (t, rpr = '') => `<w:r>${rpr ? `<w:rPr>${rpr}</w:rPr>` : ''}<w:t xml:space="preserve">${t}</w:t></w:r>`;
const rels = (list) => `<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${list.map(([id, t, ext]) => `<Relationship Id="${id}" Type="x" Target="${t}"${ext ? ' TargetMode="External"' : ''}/>`).join('')}</Relationships>`;
const sect = (inner = '<w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>') => `<w:sectPr>${inner}</w:sectPr>`;
const PNG = '89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360000002000001e221bc330000000049454e44ae426082';
const JPG = 'ffd8ffe000104a46494600010100000100010000ffd9';
const styles = (inner, defs = '') => `<w:styles ${NS}>${defs}${inner}</w:styles>`;
const cases = {};
const add = (name, parts) => { cases[name] = parts; };
const base = (body, extra = {}) => ({ '[Content_Types].xml': '<Types/>', 'word/document.xml': doc(body), ...extra });

add('basic', base(
  P(Rn('Plain ') + Rn('bold', '<w:b/>') + Rn(' italic', '<w:i/>') + Rn(' under', '<w:u w:val="single"/>') + Rn(' nou', '<w:u w:val="none"/>') + Rn(' strike', '<w:strike/>') + Rn(' big', '<w:sz w:val="48"/>') + Rn(' red', '<w:color w:val="FF0000"/>') + Rn(' black', '<w:color w:val="000000"/>') + Rn(' bad', '<w:color w:val="auto"/>') + Rn(' arial', '<w:rFonts w:ascii="Arial"/>') + Rn(' sup', '<w:vertAlign w:val="superscript"/>') + Rn(' sub', '<w:vertAlign w:val="subscript"/>') + Rn(' base', '<w:vertAlign w:val="baseline"/>')) +
  P(Rn('caps', '<w:caps/>') + Rn(' hidden', '<w:vanish/>') + Rn(' shown', '<w:vanish w:val="0"/>') + Rn(' off', '<w:b w:val="off"/>') + Rn(' false', '<w:i w:val="false"/>'), '<w:jc w:val="center"/>') +
  P(Rn('right') , '<w:jc w:val="right"/><w:ind w:left="720" w:hanging="360"/><w:spacing w:before="240" w:after="120"/>') + P(Rn('end'), '<w:jc w:val="end"/><w:ind w:start="360" w:firstLine="720"/>') + P(Rn('both'), '<w:jc w:val="both"/>') + P(Rn('dist'), '<w:jc w:val="distribute"/>') + P(Rn('left'), '<w:jc w:val="start"/>') +
  P('<w:r><w:t>tab</w:t><w:tab/><w:t>after</w:t><w:br/><w:t>line2</w:t><w:cr/><w:noBreakHyphen/><w:sym w:font="Symbol" w:char="F0B7"/><w:sym w:char="0041"/><w:sym w:char="0005"/><w:sym w:char="zz"/><w:t>a&#10;b&#13;&#10;c</w:t></w:r>') +
  P(Rn('before') + '<w:r><w:br w:type="page"/></w:r>' + Rn('after')) + P('<w:r><w:br w:type="column"/></w:r>') +
  P(Rn('ent &amp; &lt;&gt; &quot; &apos; &#65; &#x42; &bogus; &amp;amp; &#X41;') + '<w:r><w:t><![CDATA[cd<ata>]]></w:t></w:r><w:r><w:t>   </w:t></w:r><w:r><w:t xml:space="preserve">  </w:t></w:r><w:r><w:t/></w:r><w:r><w:t></w:t></w:r>') + P('') + P('<w:r><w:rPr><w:sz w:val="40"/></w:rPr></w:r>', '<w:rPr><w:sz w:val="30"/></w:rPr>') + P(Rn('x'), '<w:rPr><w:sz w:val="0"/></w:rPr>') + sect()));
add('styles', base(
  P(Rn('Title para'), '<w:pStyle w:val="Heading1"/>') + P(Rn('H2'), '<w:pStyle w:val="Heading2"/>') + P(Rn('Outline'), '<w:outlineLvl w:val="2"/>') + P(Rn('Outline9'), '<w:outlineLvl w:val="9"/>') + P(Rn('Normal')) + P(Rn('Char style ') + Rn('emph', '<w:rStyle w:val="Emph"/>') + Rn('mix', '<w:rStyle w:val="Emph"/><w:b w:val="0"/>') + Rn('nostyle', '<w:rStyle w:val="Nope"/>')) + P(Rn('Custom'), '<w:pStyle w:val="Custom"/>') + P(Rn('Loop'), '<w:pStyle w:val="LoopA"/>') + P(Rn('Theme'), '') + P('<w:r><w:rPr><w:rFonts w:asciiTheme="majorHAnsi"/></w:rPr><w:t>major</w:t></w:r><w:r><w:rPr><w:rFonts w:hAnsiTheme="minorHAnsi"/></w:rPr><w:t>minor</w:t></w:r><w:r><w:rPr><w:rFonts w:cs="Tahoma"/></w:rPr><w:t>cs</w:t></w:r><w:r><w:rPr><w:rFonts w:ascii="" w:hAnsi="Verdana"/></w:rPr><w:t>hansi</w:t></w:r>') + sect(),
  {
    'word/styles.xml': styles(
      '<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:pPr><w:spacing w:after="100"/></w:pPr></w:style>' +
      '<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="480"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/><w:color w:val="2E74B5"/></w:rPr></w:style>' +
      '<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="Heading 2"/><w:basedOn w:val="Heading1"/><w:rPr><w:sz w:val="26"/><w:i/></w:rPr></w:style>' +
      '<w:style w:type="character" w:styleId="Emph"><w:name w:val="Emph"/><w:rPr><w:i/><w:b/></w:rPr></w:style>' +
      '<w:style w:type="paragraph" w:styleId="Custom"><w:name w:val="My Custom"/><w:basedOn w:val="Missing"/><w:pPr><w:jc w:val="center"/><w:ind w:left="1000"/></w:pPr><w:rPr><w:rFonts w:ascii="Georgia"/></w:rPr></w:style>' +
      '<w:style w:type="paragraph" w:styleId="LoopA"><w:name w:val="LoopA"/><w:basedOn w:val="LoopB"/><w:rPr><w:u/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="LoopB"><w:name w:val="LoopB"/><w:basedOn w:val="LoopA"/><w:rPr><w:caps/></w:rPr></w:style>',
      '<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160"/></w:pPr></w:pPrDefault></w:docDefaults>'),
    'word/theme/theme1.xml': '<a:theme xmlns:a="x"><a:themeElements><a:fontScheme name="o"><a:majorFont><a:latin typeface="Cambria"/></a:majorFont><a:minorFont><a:latin typeface="Consolas"/></a:minorFont></a:fontScheme></a:themeElements></a:theme>',
  }));
const lvl = (i, fmt, text, extra = '', p = '') => `<w:lvl w:ilvl="${i}"><w:start w:val="1"/><w:numFmt w:val="${fmt}"/><w:lvlText w:val="${text}"/>${extra}${p ? `<w:pPr>${p}</w:pPr>` : ''}</w:lvl>`;
const li = (t, id, lv) => P(Rn(t), `<w:numPr><w:ilvl w:val="${lv}"/><w:numId w:val="${id}"/></w:numPr>`);
add('numbering', base(
  li('bullet a', 1, 0) + li('bullet b', 1, 1) + li('one', 2, 0) + li('two', 2, 0) + li('two-a', 2, 1) + li('two-b', 2, 1) + li('three', 2, 0) + li('three-a', 2, 1) + li('roman', 3, 0) + li('roman', 3, 0) + li('roman', 3, 0) + li('roman', 3, 0) + li('letters', 4, 0) + li('letters', 4, 0) + li('l1', 5, 0) + li('l2', 5, 0) + li('over', 6, 0) + li('over', 6, 0) + li('zero', 7, 0) + li('zero', 7, 0) + li('legal', 8, 0) + li('legal', 8, 0) + li('legal-1', 8, 1) + li('none', 9, 0) + li('link', 10, 0) + li('link', 10, 0) + li('missing', 99, 0) + li('zeronum', 0, 0) + li('deep', 2, 8) + li('deep', 2, 12) + li('big', 11, 0) +
  P('', '<w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr>') + P('<w:r><w:br w:type="page"/></w:r>', '<w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr>') + P(Rn('styled'), '<w:pStyle w:val="ListP"/>') + sect(),
  {
    'word/styles.xml': styles('<w:style w:type="paragraph" w:styleId="ListP"><w:name w:val="List Paragraph"/><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="2"/></w:numPr></w:pPr></w:style>'),
    'word/numbering.xml': `<w:numbering ${NS}>` +
      `<w:abstractNum w:abstractNumId="0">${lvl(0, 'bullet', '\uf0b7', '', '<w:ind w:left="720" w:hanging="360"/>')}${lvl(1, 'bullet', 'o')}</w:abstractNum>` +
      `<w:abstractNum w:abstractNumId="1">${lvl(0, 'decimal', '%1.', '', '<w:ind w:left="720" w:hanging="360"/>')}${lvl(1, 'lowerLetter', '%2)')}${lvl(8, 'decimal', '%1.%2.%3.%4.%5.%6.%7.%8.%9')}</w:abstractNum>` +
      `<w:abstractNum w:abstractNumId="2">${lvl(0, 'upperRoman', '%1.')}</w:abstractNum><w:abstractNum w:abstractNumId="3">${lvl(0, 'upperLetter', '%1')}</w:abstractNum>` +
      `<w:abstractNum w:abstractNumId="4">${lvl(0, 'decimalZero', '%1')}</w:abstractNum><w:abstractNum w:abstractNumId="5">${lvl(0, 'decimal', '%1')}</w:abstractNum>` +
      `<w:abstractNum w:abstractNumId="6">${lvl(0, 'lowerRoman', '%1')}${lvl(1, 'decimal', '%1.%2', '<w:isLgl/>')}</w:abstractNum><w:abstractNum w:abstractNumId="7">${lvl(0, 'none', 'x%1y')}</w:abstractNum>` +
      `<w:abstractNum w:abstractNumId="8"><w:numStyleLink w:val="LS"/></w:abstractNum><w:abstractNum w:abstractNumId="9"><w:styleLink w:val="LS"/>${lvl(0, 'lowerLetter', '(%1)')}</w:abstractNum>` +
      `<w:abstractNum w:abstractNumId="10">${lvl(0, 'decimal', '%1.')}${lvl(1, 'decimal', '%2.', '<w:lvlRestart w:val="0"/>')}${lvl(2, 'decimal', '%3.', '<w:lvlRestart w:val="1"/>')}</w:abstractNum>` +
      '<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num><w:num w:numId="3"><w:abstractNumId w:val="2"/></w:num><w:num w:numId="4"><w:abstractNumId w:val="3"/></w:num><w:num w:numId="5"><w:abstractNumId w:val="4"/></w:num>' +
      '<w:num w:numId="6"><w:abstractNumId w:val="5"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="5"/></w:lvlOverride></w:num><w:num w:numId="7"><w:abstractNumId w:val="6"/></w:num><w:num w:numId="8"><w:abstractNumId w:val="7"/></w:num><w:num w:numId="9"><w:abstractNumId w:val="8"/></w:num>' +
      '<w:num w:numId="10"><w:abstractNumId w:val="9"/></w:num><w:num w:numId="11"><w:abstractNumId w:val="10"/></w:num><w:num w:numId="0"><w:abstractNumId w:val="0"/></w:num></w:numbering>',
  }));
const tc = (t, pr = '') => `<w:tc>${pr ? `<w:tcPr>${pr}</w:tcPr>` : ''}${P(Rn(t))}</w:tc>`;
const tr = (cells, pr = '') => `<w:tr>${pr ? `<w:trPr>${pr}</w:trPr>` : ''}${cells.join('')}</w:tr>`;
const tbl = (rows, grid = [2000, 3000, 1500]) => `<w:tbl><w:tblPr/><w:tblGrid>${grid.map((g) => `<w:gridCol w:w="${g}"/>`).join('')}</w:tblGrid>${rows.join('')}</w:tbl>`;
add('tables', base(
  tbl([tr([tc('h1'), tc('h2'), tc('h3')], '<w:tblHeader/>'), tr([tc('a', '<w:shd w:fill="FFFF00"/>'), tc('b', '<w:gridSpan w:val="2"/>')]), tr([tc('v1', '<w:vMerge w:val="restart"/>'), tc('x'), tc('y')]), tr([tc('', '<w:vMerge/>'), tc('x2'), tc('y2')]), tr([tc('', '<w:vMerge/>'), tc('x3', '<w:hMerge w:val="restart"/>'), tc('y3', '<w:hMerge/>')])]) +
  tbl([tr([tc('only')])], [1000]) + tbl([tr([tc('gb')], '<w:gridBefore w:val="1"/>'), tr([tc('s', '<w:gridSpan w:val="9"/>')])], []) + tbl([], [1000]) +
  tbl([tr([`<w:tc>${tbl([tr([tc('inner1'), tc('inner2')])], [500, 500])}${P(Rn('after nested'))}</w:tc>`, tc('outer')])], [1000, 1000]) + tbl([tr([tc('nohead')], '<w:tblHeader w:val="0"/>'), tr([tc('r2', '<w:shd w:fill="auto"/>')])], [0]) + tbl([tr([tc('a'), tc('b'), tc('c'), tc('d')])], [100, 0, 300]) + sect()));
const inline = (id, cx, cy, crop = '') => `<w:r><w:drawing><wp:inline><wp:extent cx="${cx}" cy="${cy}"/><a:graphic><a:graphicData><pic:pic><pic:blipFill><a:blip r:embed="${id}"/>${crop}</pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>`;
add('pictures', base(
  P(Rn('before ') + inline('rId1', 1800000, 900000) + Rn(' after')) + P(inline('rId2', 360000, 360000, '<a:srcRect l="1000"/>')) + P(inline('rId3', 10, 10)) + P(inline('rId4', 10, 10)) + P(inline('rId9', 10, 10)) +
  P('<w:r><w:pict><v:shape style="width:144pt;height:72pt;position:absolute"><v:imagedata r:id="rId1"/></v:shape></w:pict></w:r>') + P('<w:r><w:pict><v:rect style="margin:0;width: 2in;height:1cm"><v:imagedata r:id="rId2"/></v:rect></w:pict></w:r>') + P('<w:r><w:pict><v:shape style="width:abc;height:4mm"><v:imagedata r:id="rId1"/></v:shape></w:pict></w:r>') +
  P('<w:r><mc:AlternateContent><mc:Choice><w:drawing><wp:anchor><wp:extent cx="720000" cy="360000"/><a:graphic><a:graphicData><pic:pic><a:blip r:embed="rId1"/></pic:pic></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice><mc:Fallback><w:pict><v:imagedata r:id="rId2"/></w:pict></mc:Fallback></mc:AlternateContent></w:r>') +
  P('<w:r><w:drawing><wp:inline><wp:extent cx="36000" cy="36000"/><a:graphic><a:graphicData><c:chart xmlns:c="x" r:id="rId1"/><dgm:relIds xmlns:dgm="y"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>') +
  P('<w:r><w:drawing><wp:anchor><a:graphic><a:graphicData><wps:wsp xmlns:wps="z"><wps:txbx><w:txbxContent>' + P(Rn('in the box')) + P(Rn('second')) + '</w:txbxContent></wps:txbx></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>') +
  tbl([tr([`<w:tc>${P(inline('rId1', 720000, 720000) + Rn('cap'))}</w:tc>`, tc('t')])], [1000, 1000]) + P('<w:r><w:object/><w:commentReference w:id="1"/></w:r><m:oMathPara/><m:oMath/>') + sect(),
  { 'word/_rels/document.xml.rels': rels([['rId1', 'media/a.png'], ['rId2', 'media/b.jpg'], ['rId3', 'http://x/y.png', true], ['rId4', 'media/missing.png']]), 'word/media/a.png': { hex: PNG }, 'word/media/b.jpg': { hex: JPG } }));
add('parts', base(
  P(Rn('Body') + '<w:r><w:footnoteReference w:id="2"/></w:r>' + Rn(' more') + '<w:r><w:endnoteReference w:id="3"/></w:r><w:r><w:footnoteReference w:id="7"/></w:r><w:r><w:footnoteReference w:id="1"/></w:r>') +
  P(Rn('sdt') , '') + `<w:sdt><w:sdtContent>${P(Rn('in sdt'))}</w:sdtContent></w:sdt>` + P(`<w:hyperlink r:id="rId1">${Rn('link')}</w:hyperlink><w:ins>${Rn('ins')}</w:ins><w:del>${Rn('deleted')}</w:del><w:smartTag>${Rn('smart')}</w:smartTag><w:fldSimple>${Rn('fld')}</w:fldSimple><w:moveFrom>${Rn('moved')}</w:moveFrom><w:moveTo>${Rn('moveto')}</w:moveTo>`) +
  P(Rn('sect1'), `<w:sectPr><w:headerReference w:type="default" r:id="rId2"/><w:footerReference w:type="default" r:id="rId3"/><w:headerReference w:type="first" r:id="rId2"/><w:headerReference w:type="even" r:id="rId4"/><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>`) +
  P(Rn('cont'), '<w:sectPr><w:type w:val="continuous"/></w:sectPr>') + P(Rn('nextpage'), '<w:sectPr><w:type w:val="nextPage"/></w:sectPr>') + P(Rn('pb'), '<w:pageBreakBefore/>') + P(Rn('pb2'), '<w:pageBreakBefore w:val="0"/>') +
  sect('<w:footerReference w:type="default" r:id="rId5"/><w:pgSz w:w="16838" w:h="11906"/><w:pgMar w:left="1000" w:right="2000"/>'),
  {
    'word/_rels/document.xml.rels': rels([['rId1', 'http://x', true], ['rId2', 'header1.xml'], ['rId3', 'footer1.xml'], ['rId4', 'header2.xml'], ['rId5', '/word/footer2.xml']]),
    'word/header1.xml': `<w:hdr ${NS}>${P(Rn('Header text'))}</w:hdr>`, 'word/header2.xml': `<w:hdr ${NS}>${P('')}</w:hdr>`, 'word/footer1.xml': `<w:ftr ${NS}>${P(Rn('Page'))}${tbl([tr([tc('f1'), tc('f2')])], [100, 100])}</w:ftr>`, 'word/footer2.xml': `<w:ftr ${NS}>${P(Rn('F2'))}</w:ftr>`,
    'word/footnotes.xml': `<w:footnotes ${NS}><w:footnote w:type="separator" w:id="0">${P(Rn('sep'))}</w:footnote><w:footnote w:id="1">${P(Rn('first note'))}</w:footnote><w:footnote w:id="2">${P(Rn('') + '<w:r><w:footnoteRef/></w:r>' + Rn('Second note'))}${P(Rn('more'))}</w:footnote></w:footnotes>`,
    'word/endnotes.xml': `<w:endnotes ${NS}><w:endnote w:id="3">${P(Rn('An endnote'))}</w:endnote></w:endnotes>`,
  }));
add('sizes', base(P(Rn('aaaaaaaaaa', '<w:sz w:val="40"/><w:rFonts w:ascii="Georgia"/>') + Rn('bb', '<w:sz w:val="20"/><w:rFonts w:ascii="Arial"/>') + Rn('cccccccccccc', '<w:sz w:val="24"/><w:rFonts w:ascii="Arial"/>')) + tbl([tr([tc('table text longer than the rest of it all together')])], [1000]) + sect('<w:pgSz w:w="300" w:h="400"/>')));
add('nopage', base(P(Rn('x')) + sect('<w:pgMar w:left="1" w:right="1"/>')));
add('blank-doc', base(''));
add('xml-edge', { '[Content_Types].xml': '<Types/>', 'word/document.xml': '\ufeff<?xml version="1.0"?><!DOCTYPE d [<!ENTITY x "y">]><!-- c --><w:document xmlns:w="u" a:b="1" w:val=\'q\' w:val="r"><w:body><w:p w:x="a>b"><w:r><w:t>q&amp;&#x1F600;&#128512;</w:t></w:r></w:p><w:p/><w:unclosed><w:p><w:r><w:t>kept</w:t></w:r></w:p></w:body></w:document>\n' });
add('bad-ref', { '[Content_Types].xml': '<Types/>', 'word/document.xml': doc(P(Rn('&#x110000;'))) });
add('no-end', { '[Content_Types].xml': '<Types/>', 'word/document.xml': doc(P(Rn('x'))) + 'junk' });
add('no-body', { '[Content_Types].xml': '<Types/>', 'word/document.xml': `<w:document ${NS}><w:p/></w:document>` });
add('not-docx', { '[Content_Types].xml': '<Types/>', 'word/other.xml': '<x/>' });
const out = { cases: {}, raw: {} };
for (const [name, parts] of Object.entries(cases)) {
  const bytes = zipOf(parts);
  let r;
  try {
    r = await R.readDocx(bytes);
    r = JSON.parse(JSON.stringify(r, (k, v) => (v instanceof Uint8Array ? { hex: Buffer.from(v).toString('hex') } : v)));
  } catch (e) { r = { error: e.message }; }
  out.cases[name] = { parts, r };
}
// refusals by raw bytes
const raw = { junk: [1, 2, 3, 4, 5], empty: [], cfb: [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1, 0, 0], text: [...Buffer.from('hello world')], pk: [0x50, 0x4b, 3, 4, 0, 0, 0, 0] };
out.raw = {};
for (const [k, v] of Object.entries(raw)) { try { await R.readDocx(new Uint8Array(v)); out.raw[k] = { bytes: v, r: 'ok' }; } catch (e) { out.raw[k] = { bytes: v, r: e.message }; } }
out.looksZip = [[0x50, 0x4b, 3, 4], [0x50, 0x4b], [1, 2, 3, 4], []].map((b) => [b, R.looksZip(new Uint8Array(b))]);
out.formatNumber = [];
for (const fmt of ['upperLetter', 'lowerLetter', 'upperRoman', 'lowerRoman', 'decimalZero', 'decimal', 'bullet', 'x']) for (const n of [0, 0.5, 1, 2, 3, 4, 9, 10, 26, 27, 52, 53, 78, 208, 209, 1000, 1994, 3999, 4000, 100000, 100001, -1, 1.5, 25.5, 2.7]) out.formatNumber.push([fmt, n, R.formatNumber(n, fmt)]);
const xs = ['<a><b x="1" y=\'2\' x="3">t&amp;u</b><c/><d:e xmlns:d="n" f:g="h"/></a>', '<a/><b/>', '', 'plain text', '<a><b></a>', '<a x=1 y="2" z =  "3" w= \'4\'>', '<!-- only -->', '<a><![CDATA[x]]]]><![CDATA[y]]></a>', '<a>  </a>', '<a> x </a>', '<?xml?><a><!DOCTYPE a [<b>]><c/></a>', '<a b="&lt;&#65;&#x42;&zz;&#99999999;"/>', '<a b="&#65"/>', '<a\n b="1"\n/>', '< a>x</a>', '<a><b/><b/><c><b/></c></a>', '<a>x<b/>y</a>'];
out.xml = xs.map((x) => { try { const n = X.parseXml(x); const all = X.all(n, 'b').length; return { x, r: n, all }; } catch (e) { return { x, err: e.message }; } });
out.num = [['12'], ['1.5e2'], [' 7 '], ['x'], [undefined], [''], ['-0'], ['Infinity'], ['0x10']].map(([v]) => [v ?? null, X.num(v, 99), X.num(v)]);
console.log(JSON.stringify(out));

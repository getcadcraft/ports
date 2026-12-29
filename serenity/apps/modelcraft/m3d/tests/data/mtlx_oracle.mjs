// node mtlx_oracle.mjs > mtlx_oracle.json   (env JSAPP = the ModelCraft 0.17.0 app folder; default ./app)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = path.resolve(process.env.JSAPP || './app');
const M = await import(pathToFileURL(path.join(app, 'shading/mtlx.js')).href);
const docs = {
  std: `<?xml version="1.0"?><!-- c --><materialx version="1.38" fileprefix="tex/"><nodegraph name="NG" fileprefix="sub/">
   <tiledimage name="t1" type="color3"><input name="file" type="filename" value="a.png" colorspace="srgb_texture"/><input name="uvtiling" type="vector2" value="2, 4"/></tiledimage>
   <tiledimage name="t2" type="float"><input name="file" type="filename" value="r.png"/><input name="uvtiling" type="vector2" value="2, 4"/></tiledimage>
   <tiledimage name="t3" type="vector3"><input name="file" type="filename" value="n.png" colorspace="lin_rec709"/><input name="uvtiling" type="vector2" value="2, 4"/></tiledimage>
   <normalmap name="nm" type="vector3"><input name="in" type="vector3" nodename="t3"/><input name="scale" type="float" value="0.5"/></normalmap>
   <output name="o1" type="color3" nodename="t1"/><output name="o2" type="float" nodename="t2"/><output name="o3" type="vector3" nodename="nm"/></nodegraph>
   <standard_surface name="S" type="surfaceshader"><input name="base" type="float" value="0.8"/><input name="base_color" type="color3" nodegraph="NG" output="o1"/>
   <input name="specular_roughness" type="float" nodegraph="NG" output="o2"/><input name="normal" type="vector3" nodegraph="NG" output="o3"/>
   <input name="metalness" type="float" value="1"/><input name="emission" type="float" value="1.5"/><input name="emission_color" type="color3" value="1, 0.5, 0.25"/>
   <input name="thin_film_thickness" type="float" value="500"/><input name="opacity" type="color3" value="0.3, 0.6, 0.9"/><input name="thin_walled" type="boolean" value="true"/><input name="sheen_color" type="float" value="0.4"/><input name="coat_IOR" type="float" value="abc"/></standard_surface>
   <surfacematerial name="Mat &amp; One" type="material"><input name="surfaceshader" type="surfaceshader" nodename="S"/></surfacematerial></materialx>`,
  pbr: `<materialx version="1.39"><image name="im" type="color3"><input name="file" type="filename" value="pic.png"/><input name="texcoord" type="vector2" nodename="tc"/></image><texcoord name="tc" type="vector2"/>
   <image name="im2" type="color3"><input name="file" type="filename" value="missing.png"/><input name="default" type="color3" value="0.1,0.2,0.3"/></image>
   <multiply name="mul" type="color3"><input name="in1" type="color3" nodename="im"/><input name="in2" type="color3" value="0.5"/></multiply>
   <mix name="mx" type="float"><input name="bg" type="float" value="0"/><input name="fg" type="float" value="1"/><input name="mix" type="float" nodename="ex"/></mix>
   <extract name="ex" type="float"><input name="in" type="color3" nodename="im"/><input name="index" type="integer" value="1"/></extract>
   <tiledimage name="ti" type="color3"><input name="file" type="filename" value="x.png"/><input name="uvtiling" type="vector2" value="2.5, 3"/><input name="uvoffset" type="vector2" value="0.1,0"/></tiledimage>
   <open_pbr_surface name="OP" type="surfaceshader"><input name="base_color" type="color3" nodename="mul"/><input name="specular_roughness" type="float" nodename="mx"/><input name="emission_color" type="color3" nodename="ti"/>
   <input name="coat_weight" type="float" nodename="im2"/><input name="geometry_normal" type="vector3" nodename="hn"/><input name="geometry_thin_walled" type="boolean" value="1"/><input name="base_metalness" type="float" nodename="unk"/></open_pbr_surface>
   <heighttonormal name="hn" type="vector3"><input name="in" type="float" nodename="im"/></heighttonormal><weirdnode name="unk" type="float"/>
   <surfacematerial name="m1"><input name="surfaceshader" nodename="OP"/></surfacematerial></materialx>`,
  gltf: `<materialx><gltf_pbr name="G" type="surfaceshader"><input name="base_color" type="color4" value="1,0.5,0.2,1"/><input name="emissive" type="color3" value="1,1,0"/><input name="metallic" type="float" value="0.7"/><input name="alpha" type="float" value="0.5"/><input name="emissive_strength" type="float" value="2"/></gltf_pbr>
   <UsdPreviewSurface name="U" type="surfaceshader"><input name="diffuseColor" type="color3" value="0.2,0.4,0.6"/><input name="emissiveColor" type="color3" value="0,0,0.5"/><input name="clearcoat" type="float" value="1"/><input name="useSpecularWorkflow" type="integer" value="1"/></UsdPreviewSurface>
   <standard_surface name="Z" type="surfaceshader"><input name="thin_film_thickness" type="float" value="0"/></standard_surface><unknown_shader name="Q" type="surfaceshader"/></materialx>`,
  disp: `<materialx><nodegraph name="NG"><tiledimage name="h" type="float"><input name="file" type="filename" value="h.png"/></tiledimage><output name="ho" type="float" nodename="h"/>
   <noise2d name="nz" type="float"/><fractal3d name="fr" type="color3"><input name="octaves" type="integer" value="20"/></fractal3d><worleynoise2d name="wn" type="float"><input name="jitter" type="float" value="2"/></worleynoise2d><cellnoise2d name="cn" type="float"/>
   <output name="n1" type="float" nodename="nz"/><output name="n2" type="color3" nodename="fr"/><output name="n3" type="float" nodename="wn"/><output name="n4" type="float" nodename="cn"/></nodegraph>
   <displacement name="D" type="displacementshader"><input name="displacement" type="float" nodegraph="NG" output="ho"/><input name="scale" type="float" value="0.25"/></displacement>
   <open_pbr_surface name="P" type="surfaceshader"><input name="base_weight" type="float" nodegraph="NG" output="n1"/><input name="base_color" type="color3" nodegraph="NG" output="n2"/><input name="specular_weight" type="float" nodegraph="NG" output="n3"/><input name="coat_weight" type="float" nodegraph="NG" output="n4"/></open_pbr_surface>
   <surfacematerial name="A" type="material"><input name="surfaceshader" nodename="P"/><input name="displacementshader" nodename="D"/></surfacematerial>
   <surfacematerial name="B" type="material"><input name="surfaceshader" nodename="nope"/></surfacematerial>
   <surfacematerial name="C" type="material"><input name="surfaceshader" nodename="D"/></surfacematerial></materialx>`,
  math: `<materialx><nodegraph name="NG"><constant name="c" type="float"><input name="value" type="float" value="0.3"/></constant>
   <clamp name="cl" type="float"><input name="in" type="float" nodename="c"/><input name="low" type="float" value="0.1"/></clamp>
   <smoothstep name="ss" type="float"><input name="in" type="float" value="0.5"/><input name="low" type="float" value="0.1"/></smoothstep>
   <add name="ad" type="float"><input name="in1" type="float" nodename="c"/><input name="in2" type="float" value="2"/></add>
   <absval name="ab" type="float"><input name="in" type="float" nodename="ad"/></absval>
   <invert name="iv" type="float"><input name="in" type="float" nodename="ab"/></invert>
   <invert name="ic" type="color3"><input name="in" type="color3" value="0.2,0.3,0.4"/></invert>
   <min name="mn" type="color3"><input name="in1" type="color3" value="0.2"/><input name="in2" type="color3" value="0.4,0.5,0.6"/></min>
   <hsvadjust name="hs" type="color3"><input name="in" type="color3" nodename="mn"/><input name="amount" type="vector3" value="0.1,1.2,0.9"/></hsvadjust>
   <hsvadjust name="hs2" type="color3"><input name="amount" type="vector2" value="0.1,1.2"/></hsvadjust>
   <checkerboard name="ck" type="color3"><input name="uvtiling" type="vector2" value="6.4,2"/><input name="color1" type="color3" value="1"/></checkerboard>
   <checkerboard name="ck2" type="float"/><toString name="ts" type="float"/><constructor name="ctor" type="color3"/><dot name="d" type="float"><input name="in" type="float" value="0.9"/></dot><convert name="cv" type="color3"><input name="in" type="float" interfacename="iface"/></convert>
   <output name="a" type="float" nodename="cl"/><output name="b" type="float" nodename="ss"/><output name="c2" type="float" nodename="iv"/><output name="d2" type="color3" nodename="ic"/><output name="e" type="color3" nodename="hs"/><output name="f" type="color3" nodename="hs2"/><output name="g" type="color3" nodename="ck"/><output name="h" type="float" nodename="ck2"/><output name="i" type="float" nodename="ts"/><output name="j" type="color3" nodename="ctor"/><output name="k" type="float" nodename="d"/><output name="l" type="color3" nodename="cv"/></nodegraph>
   <open_pbr_surface name="P" type="surfaceshader"><input name="base_weight" type="float" nodegraph="NG" output="a"/><input name="specular_weight" type="float" nodegraph="NG" output="b"/><input name="coat_weight" type="float" nodegraph="NG" output="c2"/><input name="base_color" type="color3" nodegraph="NG" output="d2"/><input name="specular_color" type="color3" nodegraph="NG" output="e"/><input name="coat_color" type="color3" nodegraph="NG" output="f"/><input name="fuzz_color" type="color3" nodegraph="NG" output="g"/><input name="fuzz_weight" type="float" nodegraph="NG" output="h"/><input name="fuzz_roughness" type="float" nodegraph="NG" output="i"/><input name="subsurface_color" type="color3" nodegraph="NG" output="j"/><input name="subsurface_weight" type="float" nodegraph="NG" output="k"/><input name="transmission_color" type="color3" nodegraph="NG" output="l"/></open_pbr_surface></materialx>`,
  attrs: `<?xml version='1.0'?><!DOCTYPE x><ns:materialx xmlns:ns="u" a:b='1'><![CDATA[ <x> ]]><ns:open_pbr_surface ns:name = "q&#65;&#x42;&#0;&#1114112;&#xD7FF;&lt;" base_color="1"  type="surfaceshader"/></ns:materialx>`,
};
const resolve = (file, info) => (/missing/.test(file) ? null : 'pic:' + file + '|' + info.type + '|' + info.colorspace);
const out = { read: {}, xml: {}, ident: {} };
for (const [k, t] of Object.entries(docs)) {
  try { out.read[k] = M.readMaterialX(t, { resolve }); } catch (e) { out.read[k] = { error: e.message, code: e.code || null }; }
}
const xmls = ['<a>', '<materialx>', '<materialx></a>', '<!-- x', '<?x', '<![CDATA[', '<!x', '<materialx', '< a>', '<materialx/>', '<materialx></materialx><materialx a="1"/>', '</materialx>', 'nothing', '<a><materialx x="1"/></a>',
  '<materialx><a b="1" b="2" c=\'3"4\' 5d="x" e= "f"/></materialx>', '<materialx>' + '<a>'.repeat(300) + '</materialx>', '<materialx><p:a:b q:r:s="1">t</p:a:b></materialx>', '<materialx><a / ></materialx>', '<materialx><a></ a></materialx>'];
for (const t of xmls) { try { out.xml[t] = M.parseXmlLite(t); } catch (e) { out.xml[t] = { error: e.message, code: e.code }; } }
try { M.parseXmlLite('<materialx><a/><b/><c/></materialx>', { maxElements: 3 }); out.xml.max3 = 'ok'; } catch (e) { out.xml.max3 = { error: e.message }; }
for (const s of ['', 'abc', 'a b', '1x', '9', '_', 'é', 'a--b', undefined, null, 0, '++']) out.ident[String(s)] = M.ident(s);
// the writer: a bake from formulas (the Rust test builds the same bytes)
const N = 512;
const lay = (a, b) => { const u = new Uint8Array(N * N * 4); for (let i = 0; i < u.length; i++) u[i] = (i * a + (i >> 9) * b + 3) & 255; return u; };
const hh = (side) => { const h = new Float32Array(side * side); for (let i = 0; i < h.length; i++) h[i] = Math.fround(Math.sin(i * 0.37) * 2 + (i % 7) * 0.25); return h; };
const mk = (o) => ({ size: [1, 1], mapping: 0, flags: { rough: true, metal: true, opacity: true, normal: true }, pbr: {}, linked: [], displacementScale: 0, ...o });
const bakes = [
  ['Wood 1', mk({ size: [0.5, 2], stretch: [2, 1, 1], layers: { base: lay(7, 3), data: lay(11, 5), emit: lay(13, 1) }, linked: ['base_color'], height: hh(64), displacementScale: 0.5, normalStrength: 0.7,
    pbr: { base_weight: 1, base_color: [0.5, 0.25, 0.1], specular_roughness: 0.4, specular_ior: 1.5, emission_luminance: 3, emission_color: [0.2, -0.1, 0.3], thin_film_thickness: 0.5, geometry_opacity: 1, geometry_thin_walled: true } })],
  ['Wood 1', mk({ mapping: 1, layers: {}, flags: { rough: false }, pbr: { base_metalness: 0.5, coat_weight: 0.25, fuzz_color: [1, 1, 1] } })],
  ['3 x', mk({ size: [3, 3], layers: { base: lay(5, 5) }, flags: { rough: true }, linked: ['base_color'], pbr: { subsurface_radius: [1, 2, 3], emission_luminance: 2, thin_film_thickness: 0.2 }, height: hh(16), displacementScale: 1 })],
];
const sum = (u) => { let a = 0, b = 0; for (const x of u) { a = (a + x) % 65521; b = (b + a) % 65521; } return (b * 65536 + a) >>> 0; };
out.write = {};
for (const flavor of ['open_pbr', 'standard_surface']) {
  const list = bakes.map(([name, bake]) => ({ name, bake: JSON.parse(JSON.stringify({ ...bake, layers: null, height: null })) }));
  bakes.forEach(([n, b], i) => { list[i].bake.layers = b.layers; list[i].bake.height = b.height ? Array.from(b.height) : undefined; });
  const r = M.writeMaterialX(list, { flavor });
  out.write[flavor] = { xml: r.xml, notes: r.notes, files: r.files.map((f) => [f.name, f.data.length, sum(f.data)]), dispRange: list.map((l) => l.bake.dispRange || null) };
}
console.log(JSON.stringify(out));

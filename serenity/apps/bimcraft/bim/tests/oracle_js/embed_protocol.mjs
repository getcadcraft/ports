// The Node oracle for embed-protocol.js (BimCraft 0.17.0). Writes <out-dir>/embed_protocol_oracle.json.
//   node tests/oracle_js/embed_protocol.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { imp, write } from './pure.mjs';
const E = await imp(process.argv[3], 'embed-protocol.js');
const revive = (v) => {
  if (Array.isArray(v)) return v.map(revive);
  if (v && typeof v === 'object') {
    if ('__ids' in v) return Array.from({ length: v.__ids }, (_, i) => 'iiii' + (i % 10));
    if ('$arraybuffer' in v) return new ArrayBuffer(v.$arraybuffer);
    if ('$view' in v) return new Uint8Array(v.$view);
    return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, revive(x)]));
  }
  return v;
};
const out = { origins: [], checkOrigin: [], cleanOrigins: [], make: [], page: [], frame: [], urls: [], contract: E.contract(), consts: { VERSION: E.VERSION, MAX_BYTES: E.MAX_BYTES, tableKeys: Object.keys(E.PAGE_TO_FRAME), frame: E.FRAME_TO_PAGE, errors: E.ERROR_CODES, modes: E.MODES, save: E.SAVE_FORMATS } };
const urls = ['https://example.com', 'http://example.com:80', 'http://example.com:8080/path?q#f', 'HTTPS://EXAMPLE.COM:443/', 'https://example.com:444', 'https://user:pw@host.example/x', 'http://[::1]:3000/', 'http://[2001:db8:0:0:0:0:0:1]/', 'http://[2001:0db8:0:0:1:0:0:1]', 'http://[::ffff:1.2.3.4]/', 'http://[1:2:3:4:5:6:7:8]', 'http://[1::]', 'http://[]', 'http://[:::]', 'http://127.0.0.1:5173', 'http://0x7f.1/', 'http://0177.0.0.1', 'http://2130706433', 'http://1.2.3', 'http://256.1.1.1', 'http://1.2.3.4.5', 'http://example.com.', 'http://a_b.example', 'http://exa mple.com', 'http://exa%41mple.com', 'http://%2e%2e/', 'http:example.com', 'http:/example.com', 'http:///example.com', 'http:\\\\example.com\\x', 'https://example.com:abc', 'https://example.com:99999', 'https://example.com:0443', 'https://example.com:', 'https://', 'http://:80', 'http://user@', 'http://@host', 'ftp://example.com', 'file:///etc/passwd', 'javascript:alert(1)', 'data:text/html,hi', 'about:blank', '//example.com', '/relative', 'example.com', '', ' https://example.com ', '\thttps://exa\nmple.com\r', 'https://example.com\\path', 'https://exa<mple.com', 'https://a.b.c.d.e.f', 'https://1.1.1.1.', 'https://0x', 'https://0xg', 'https://09.1.1.1', 'https://4294967295', 'https://4294967296', 'https://ünï.com', 'https://EXAMPLE.com:8443/a/b?c=d', 'blob:https://example.com/uuid', 'ws://example.com', 'https://[2001:db8::1]:8443', 'https://[fe80::1%25eth0]', 'https://xn--nxasmq6b.com', 'http://1e3', 'http://1.2.3.4e'];
for (const u of urls) out.origins.push({ url: u, out: E.originOf(u), allowed: E.urlAllowed(u) });
const origins = [['https://a.com', ['https://a.com'], ''], ['https://a.com', ['https://b.com'], 'https://a.com'], ['https://a.com', [], ''], ['null', ['null'], ''], ['*', ['*'], '*'], ['', [''], ''], [5, ['5'], ''], ['https://a.com', 'https://a.com', ''], ['https://a.com', ['*', 5, null, 'https://a.com'], ''], ['https://A.com', ['https://a.com'], ''], ['https://a.com/', ['https://a.com'], ''], [null, [null], ''], ['https://a.com', undefined, 'https://a.com']];
for (const [o, a, own] of origins) out.checkOrigin.push({ origin: o ?? null, allowed: a ?? null, own, out: E.checkOrigin(o, a, own) });
for (const l of [null, 'x', [], ['https://a.com', 'https://a.com', '*', 'https://a.com/', 'http://b.org:81', 5, 'https://b.org:443', 'ftp://x', 'https://[::1]'], { length: 1 }]) out.cleanOrigins.push({ list: l, out: E.cleanOrigins(l) });
for (const [t, f, id, v] of [['ack', { of: 'x' }, 'a1', undefined], ['ack', { cadcraft: 'no', v: 9, type: 'zz', id: 'z', k: 1 }, undefined, 1], ['ready', {}, null, 2], ['ready', { a: [1] }, 0, 2], ['x', undefined, '', 5]]) out.make.push({ type: t, fields: f ?? null, id: id ?? null, v: v ?? null, out: E.make(t, f ?? undefined, id, v) });
const env = (type, extra = {}, v = 2) => ({ cadcraft: 'embed', v, id: 1, type, ...extra });
const ids = (n) => ({ __ids: n });
const msgs = [
  null, 5, 'x', [], {}, { cadcraft: 'embed' }, { cadcraft: 'embed', type: 5 }, { cadcraft: 'x', type: 'open' }, env('hello', {}, 3), env('hello', {}, '1'), env('hello', {}, 1), env('hello', {}, 2), env('hello', {}, 2.0), { cadcraft: 'embed', type: 'hello' }, env('bogus'), env('__proto__'), env('toString'),
  env('open', { url: 'https://a.com/m.ifc' }), env('open', {}), env('open', { url: '' }), env('open', { url: 5 }), env('open', { url: 'u', bytes: { $arraybuffer: 4 } }), env('open', { bytes: { $arraybuffer: 4 } }), env('open', { bytes: { $view: 4 } }), env('open', { bytes: 'abc' }), env('open', { bytes: null, url: 'u' }), env('open', { bytes: { $arraybuffer: E.MAX_BYTES } }), env('open', { bytes: { $arraybuffer: E.MAX_BYTES + 1 } }),
  env('open', { url: 'u', name: 'n'.repeat(255) }), env('open', { url: 'u', name: 'n'.repeat(256) }), env('open', { url: 'u', name: 5 }), env('open', { url: 'u', name: null }), env('open', { url: 'u', saveFormat: 'ifcxml' }), env('open', { url: 'u', saveFormat: 'pdf' }), env('open', { url: 'u', saveFormat: null }),
  env('view', { view: 'v1' }), env('view', {}), env('view', { view: '' }), env('view', { view: 'v'.repeat(256) }), env('view', { view: 5 }),
  env('setCamera', { eye: [0, 0, 1], target: [1, 1, 1] }), env('setCamera', { eye: [0, 0, 1], target: [1, 1, 1], up: [0, 0, 1], fov: 45 }), env('setCamera', { eye: [0, 0, 1] }), env('setCamera', { eye: [0, 0, 1], target: [1, 1] }), env('setCamera', { eye: [0, 0, 1e9], target: [1, 1, 1] }), env('setCamera', { eye: [0, 0, 1e9 + 1], target: [1, 1, 1] }), env('setCamera', { eye: [0, 0, 'a'], target: [1, 1, 1] }), env('setCamera', { eye: [0, 0, NaN], target: [1, 1, 1] }), env('setCamera', { eye: [0, 0, 1], target: [1, 1, 1], up: 5 }), env('setCamera', { eye: [0, 0, 1], target: [1, 1, 1], up: null }), env('setCamera', { eye: [0, 0, 1], target: [1, 1, 1], fov: 1 }), env('setCamera', { eye: [0, 0, 1], target: [1, 1, 1], fov: 169.9 }), env('setCamera', { eye: [0, 0, 1], target: [1, 1, 1], fov: 170 }), env('setCamera', { eye: [0, 0, 1], target: [1, 1, 1], fov: '45' }),
  ...['select', 'hide', 'isolate'].flatMap((t) => [env(t, { ids: ['a'] }), env(t, { ids: [] }), env(t, {}), env(t, { ids: 'a' }), env(t, { ids: [''] }), env(t, { ids: [5] }), env(t, { ids: ['x'.repeat(64)] }), env(t, { ids: ['x'.repeat(65)] }), env(t, { ids: ids(5000) }), env(t, { ids: ids(5001) })]),
  env('mode', { to: 'edit' }), env('mode', { to: 'view' }), env('mode', { to: 'x' }), env('mode', {}), env('get', {}), env('get', { format: 'ifc' }), env('get', { format: 'bad' }), env('get', { format: null }),
  env('saved', { n: 1 }), env('saved', { n: 1, ok: false }), env('saved', { n: 0 }), env('saved', { n: 1.5 }), env('saved', { n: '1' }), env('saved', {}), env('saved', { n: 2, ok: 'yes' }), env('saved', { n: 2, ok: null }), env('saved', { n: 1e300 }),
  env('fit'), env('levels'), env('views'), env('camera'), env('showAll'),
];
for (const m of msgs) for (const [mode, download] of [['view', false], ['view', true], ['edit', false]]) {
  const spec = m;
  out.page.push({ m: spec ?? null, mode, download, out: E.checkPageMessage(revive(spec), { mode, download }) });
}
out.page.push({ m: env('hello'), mode: 'zzz', download: false, out: E.checkPageMessage(env('hello'), { mode: 'zzz' }) }, { m: env('hello'), mode: 'view', download: false, out: E.checkPageMessage(env('hello')), noopts: true });
const fm = [null, {}, env('ready'), env('ready', {}, 1), env('ready', {}, 7), env('bogus'), env('save', { bytes: { $arraybuffer: 3 } }), env('save', { bytes: { $view: 3 } }), env('save'), env('got', { bytes: { $arraybuffer: 0 } }), env('got', { bytes: 'x' }), ...E.FRAME_TO_PAGE.map((t) => env(t, { bytes: { $arraybuffer: 1 } })), env('open'), { cadcraft: 'embed', v: 2, type: 'ack' }];
for (const m of fm) out.frame.push({ m: m ?? null, out: E.checkFrameMessage(revive(m)) });
for (const t of ['hello', 'open', 'saved', 'ready', 'toString', '__proto__', 'hasOwnProperty', '']) out.urls.push({ t, isPageType: E.isPageType(t) });
write(process.argv[2], 'embed_protocol_oracle.json', out);

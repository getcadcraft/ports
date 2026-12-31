// The Node oracle for narration.js (BimCraft 0.17.0). Writes <out-dir>/narration_oracle.json.
//   node tests/oracle_js/narration.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { imp, write } from './pure.mjs';
const N = await imp(process.argv[3], 'narration.js');
const tr = (f) => { try { return { ok: f() }; } catch (e) { return { err: String(e.message).slice(0, 60) }; } };
const out = { read: [], clean: [], parse: [], script: [], cue: [], srt: [], enc: [], voice: [] };
const texts = ['', 'one', 'two words', 'a b c d e f g h i j', '  lots   of\tspace\n here ', 'x'.repeat(900), 'ünï côdé tést ünï côdé', '\u00a0nbsp\u00a0words\u2003here\u3000x', 'one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen'];
for (const t of texts) out.read.push({ t, out: N.readSeconds(t) });
const narr = [
  null, 5, 'x', {}, { cues: 'no' }, { cues: [] }, { cues: [{ t: 1, text: 'hi' }] }, { lang: 'es-MX', cues: [{ t: 2.26, text: ' Hello\u0001 there\n friend ' }, { t: 0.04, text: 'first' }, [5, 'arr'], { t: -1, text: 'neg' }, { t: 100000, text: 'big' }, { t: 3, text: '' }, { t: 'x', text: 'nan' }, { t: null, text: 'nulltime' }, { t: '7', text: 'str time' }, { t: [8], text: 'arr time' }, null, 7, 'str', { text: 'no t' }, { t: 4 }, [6], [9, 12345], { t: 86400, text: 'edge' }, { t: 1.25, text: 'a\u2028b\u2029c' }] },
  { lang: 'toolonglang', cues: [{ t: 1, text: 'a' }] }, { lang: 'en', cues: [{ t: 1, text: 'a' }] }, { lang: 'en-US', cues: [{ t: 1, text: 'a' }] }, { lang: 'en-US-x-1', cues: [{ t: 1, text: 'a' }] }, { lang: 'en-US-x-1-y', cues: [{ t: 1, text: 'a' }] }, { lang: 'e', cues: [{ t: 1, text: 'a' }] }, { lang: 'zh-Hant-TW', cues: [{ t: 1, text: 'a' }] }, { lang: 'en-', cues: [{ t: 1, text: 'a' }] }, { lang: 'en\n', cues: [{ t: 1, text: 'a' }] }, { lang: 0, cues: [{ t: 1, text: 'a' }] }, { lang: 123, cues: [{ t: 1, text: 'a' }] }, { lang: ['de'], cues: [{ t: 1, text: 'a' }] },
  { cues: Array.from({ length: 250 }, (_, i) => ({ t: 250 - i, text: 'cue ' + i })) }, { cues: [{ t: 0.05, text: 'a' }, { t: 0.15, text: 'b' }, { t: 0.25, text: 'c' }, { t: 0.35, text: 'd' }, { t: 2.5, text: 'e' }, { t: 2.45, text: 'f' }] },
  [], { cues: [{ t: 1, text: ' \u00a0 ' }] }, { cues: [{ t: 1, text: 'é'.repeat(500) }] },
];
for (const n of narr) { out.clean.push({ in: n, out: N.cleanNarration(n) }); out.enc.push({ in: n, out: N.encode(n) }); }
for (const n of narr) { const e = N.encode(n); out.enc.push({ dec: e, out: N.decode(e) }); }
for (const s of ['', 'x', 'null', '[]', '{"cues":[]}', '{"lang":"en","cues":[[1,"a"],[0.5,"b"]]}', '{"cues":[{"t":2,"text":"z"}]}', '{bad', undefined, null, 5]) out.enc.push({ dec2: s === undefined ? '$undef' : s, out: N.decode(s) });
const scripts = [
  ['', 0], ['hello world', 0], ['0 first\n5 second\n10 third', 0], ['0:12 mm:ss\n1:05.5 later\n01:02.5 x', 30], ['plain one\nplain two is a longer line of words here\nplain three', 0], ['plain one\nplain two is a longer line of words here\nplain three', 5],
  ['plain one\nplain two is a longer line of words here\nplain three', 6.5], ['5 a\n3 b\n4 c', 0], ['12.5 half\n  \n\n7 seven', 0], ['1:2:3 bad', 0], ['12:34:56 x', 0], ['12 \u2028 spaced', 0], ['12 a\u2028b', 0], ['12\ta tab', 0], ['9', 0], ['9 ', 0], ['1.5.2 x', 0], ['007 leading zeros', 0], ['100 big minutes\n2:30 mixed', 0], ['x\r\ny\r\n\r\nz', 0], ['a\rb', 0], ['٣ arabic digit', 0],
  [Array.from({ length: 230 }, (_, i) => i + ' line ' + i).join('\n'), 0], [Array.from({ length: 230 }, (_, i) => 'plain line ' + i).join('\n'), 0], ['0 a\nplain b\nplain c very long text with many words in it to run past the end of a short walk', 3], ['plain only text that goes on and on and on and on and on and on', 4], ['1:02 a\n0:50 b', 0], ['\u00a05 nbsp lead', 0], ['5\u00a0nbsp mid', 0], ['5 \x01 ctrl', 0], ['  \n  ', 10], ['hello', -3], ['hello', NaN],
];
for (const [t, d] of scripts) out.parse.push({ in: t, duration: d, out: N.parseScript(t, d) });
out.parse.push({ in: null, duration: 0, out: N.parseScript(null) }, { in: 5, duration: 0, out: N.parseScript(5) });
const cueSets = [[], [{ t: 0, text: 'a' }], [{ t: 1.5, text: 'hello there world' }, { t: 4, text: 'second one' }, { t: 100, text: 'late cue' }], [{ t: 0.1, text: 'x' }, { t: 0.1, text: 'y' }, { t: 61.25, text: 'z' }, { t: 3599.96, text: 'hour' }, { t: 3600, text: 'hour2' }, { t: 7325.678, text: 'many' }], [{ t: 0.96, text: 'rounding' }, { t: 59.96, text: 'min' }, { t: 12.3, text: 'fract' }, { t: 1e-7, text: 'tiny' }]];
for (const c of cueSets) {
  out.script.push({ cues: c, out: N.scriptOf(c) });
  for (const d of [0, 10, 5, 200, 4000]) { out.srt.push({ cues: c, d, srt: N.toSrt(c, d), vtt: N.toVtt(c, d), fit: N.fit(c, d), ends: c.map((_, i) => N.endOf(c, i, d)) }); }
  for (const t of [-1, 0, 0.1, 1.5, 3, 3.9, 4, 5, 7.6, 99, 100, 110, 3600, 1e6]) for (const d of [0, 50]) out.cue.push({ cues: c, t, d, out: N.cueAt(c, t, d) });
}
out.srt.push({ cues: [{ t: 1, text: 'a & b < c' }], d: 0, srt: N.toSrt([{ t: 1, text: 'a & b < c' }]), vtt: N.toVtt([{ t: 1, text: 'a & b < c' }]), fit: N.fit([{ t: 1, text: 'a & b < c' }], 0), ends: [N.endOf([{ t: 1, text: 'a & b < c' }], 0, 0)] });
const voices = [{ lang: 'en-US', localService: false }, { lang: 'en_GB', localService: true }, { lang: 'es-MX', localService: false }, { lang: 'es-ES', localService: true }, { lang: 'ES-mx' }, { lang: 'fr' }, {}, { lang: null }, { lang: 5 }, 'str', 7];
for (const v of [voices, voices.slice(0, 3), [], null, 'x', [{ lang: 'de-DE', localService: 1 }, { lang: 'de-AT', localService: true }], [...voices, null]]) for (const l of ['en-US', 'EN', 'en_GB', 'es', 'es-MX', 'es-AR', 'fr-CA', 'de', '', null, undefined, 0, 'xx', 'en-us-x', 5]) out.voice.push({ voices: v, lang: l === undefined ? '$undef' : l, out: tr(() => { const r = N.voiceFor(v, l); return r === null ? null : { idx: v.indexOf(r) }; }) });
out.consts = { MAX_CUES: N.MAX_CUES, MAX_TEXT: N.MAX_TEXT };
write(process.argv[2] || '.', 'narration_oracle.json', out);

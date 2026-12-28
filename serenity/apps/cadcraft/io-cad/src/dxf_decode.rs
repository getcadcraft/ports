//! dxf-decode.js (CadCraft 0.17.0, 0.7 D7.16): a DXF file's bytes → text, and its text escapes. An ASCII DXF has no encoding of its
//! own: R2007 (AC1021) and later files are UTF-8, older ones are in the code page the header names ($DWGCODEPAGE). A file that is valid
//! UTF-8 and names a Western code page (or none) is read as UTF-8. Older multibyte text can also come as \M+ escapes in a string.
//!
//! [`decode_dxf_bytes`] (the file as text and the encoding used), [`unescape_text`] (\U+XXXX and \M+ escapes → characters),
//! [`codepage_key`], [`dxf_header_info`]. The DOS code pages a browser's TextDecoder lacks are tables here, as in the JS; johab has no
//! decoder (as in a browser), so text in it reads as windows-1252.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)] // the JS `>>> 0`, `& 0xff` and `| 0` narrowings, on values already bounded
#![allow(clippy::arithmetic_side_effects)]

use cc_cad::js;
use encoding_rs::Encoding;

/// `$DWGCODEPAGE` name → TextDecoder label.
fn label_of(k: &str) -> Option<&'static str> {
    Some(match k {
        "ANSI_1250" => "windows-1250",
        "ANSI_1251" => "windows-1251",
        "ANSI_1252" => "windows-1252",
        "ANSI_1253" => "windows-1253",
        "ANSI_1254" => "windows-1254",
        "ANSI_1255" => "windows-1255",
        "ANSI_1256" => "windows-1256",
        "ANSI_1257" => "windows-1257",
        "ANSI_1258" => "windows-1258",
        "ANSI_874" => "windows-874",
        "ANSI_932" | "DOS932" => "shift_jis",
        "ANSI_936" | "GB2312" => "gbk",
        "ANSI_949" | "KSC5601" => "euc-kr",
        "ANSI_950" | "BIG5" => "big5",
        "DOS866" => "ibm866",
        "ISO8859-2" => "iso-8859-2",
        "ISO8859-3" => "iso-8859-3",
        "ISO8859-4" => "iso-8859-4",
        "ISO8859-5" => "iso-8859-5",
        "ISO8859-6" => "iso-8859-6",
        "ISO8859-7" => "iso-8859-7",
        "ISO8859-8" => "iso-8859-8",
        "ISO8859-9" => "iso-8859-9",
        "MAC-ROMAN" | "MACINTOSH" => "macintosh",
        "ISO8859-1" | "ASCII" => "windows-1252",
        "DOS437" => "ibm437",
        "DOS850" => "ibm850",
        "DOS852" => "ibm852",
        "DOS855" => "ibm855",
        "DOS857" => "ibm857",
        "DOS860" => "ibm860",
        "DOS861" => "ibm861",
        "DOS863" => "ibm863",
        "DOS864" => "ibm864",
        "DOS865" => "ibm865",
        "DOS869" => "ibm869",
        "ANSI_1361" | "JOHAB" => "johab",
        "ISO8859-15" => "iso-8859-15",
        _ => return None,
    })
}

/// Upper halves (bytes 0x80-0xFF) of the DOS code pages a TextDecoder does not have; the lower half is ASCII.
const SBCS: &[(&str, &str)] = &[
    (
        "ibm437",
        "\u{c7}\u{fc}\u{e9}\u{e2}\u{e4}\u{e0}\u{e5}\u{e7}\u{ea}\u{eb}\u{e8}\u{ef}\u{ee}\u{ec}\u{c4}\u{c5}\u{c9}\u{e6}\u{c6}\u{f4}\u{f6}\u{f2}\u{fb}\u{f9}\u{ff}\u{d6}\u{dc}\u{a2}\u{a3}\u{a5}\u{20a7}\u{192}\u{e1}\u{ed}\u{f3}\u{fa}\u{f1}\u{d1}\u{aa}\u{ba}\u{bf}\u{2310}\u{ac}\u{bd}\u{bc}\u{a1}\u{ab}\u{bb}\u{2591}\u{2592}\u{2593}\u{2502}\u{2524}\u{2561}\u{2562}\u{2556}\u{2555}\u{2563}\u{2551}\u{2557}\u{255d}\u{255c}\u{255b}\u{2510}\u{2514}\u{2534}\u{252c}\u{251c}\u{2500}\u{253c}\u{255e}\u{255f}\u{255a}\u{2554}\u{2569}\u{2566}\u{2560}\u{2550}\u{256c}\u{2567}\u{2568}\u{2564}\u{2565}\u{2559}\u{2558}\u{2552}\u{2553}\u{256b}\u{256a}\u{2518}\u{250c}\u{2588}\u{2584}\u{258c}\u{2590}\u{2580}\u{3b1}\u{df}\u{393}\u{3c0}\u{3a3}\u{3c3}\u{b5}\u{3c4}\u{3a6}\u{398}\u{3a9}\u{3b4}\u{221e}\u{3c6}\u{3b5}\u{2229}\u{2261}\u{b1}\u{2265}\u{2264}\u{2320}\u{2321}\u{f7}\u{2248}\u{b0}\u{2219}\u{b7}\u{221a}\u{207f}\u{b2}\u{25a0}\u{a0}",
    ),
    (
        "ibm850",
        "\u{c7}\u{fc}\u{e9}\u{e2}\u{e4}\u{e0}\u{e5}\u{e7}\u{ea}\u{eb}\u{e8}\u{ef}\u{ee}\u{ec}\u{c4}\u{c5}\u{c9}\u{e6}\u{c6}\u{f4}\u{f6}\u{f2}\u{fb}\u{f9}\u{ff}\u{d6}\u{dc}\u{f8}\u{a3}\u{d8}\u{d7}\u{192}\u{e1}\u{ed}\u{f3}\u{fa}\u{f1}\u{d1}\u{aa}\u{ba}\u{bf}\u{ae}\u{ac}\u{bd}\u{bc}\u{a1}\u{ab}\u{bb}\u{2591}\u{2592}\u{2593}\u{2502}\u{2524}\u{c1}\u{c2}\u{c0}\u{a9}\u{2563}\u{2551}\u{2557}\u{255d}\u{a2}\u{a5}\u{2510}\u{2514}\u{2534}\u{252c}\u{251c}\u{2500}\u{253c}\u{e3}\u{c3}\u{255a}\u{2554}\u{2569}\u{2566}\u{2560}\u{2550}\u{256c}\u{a4}\u{f0}\u{d0}\u{ca}\u{cb}\u{c8}\u{131}\u{cd}\u{ce}\u{cf}\u{2518}\u{250c}\u{2588}\u{2584}\u{a6}\u{cc}\u{2580}\u{d3}\u{df}\u{d4}\u{d2}\u{f5}\u{d5}\u{b5}\u{fe}\u{de}\u{da}\u{db}\u{d9}\u{fd}\u{dd}\u{af}\u{b4}\u{ad}\u{b1}\u{2017}\u{be}\u{b6}\u{a7}\u{f7}\u{b8}\u{b0}\u{a8}\u{b7}\u{b9}\u{b3}\u{b2}\u{25a0}\u{a0}",
    ),
    (
        "ibm852",
        "\u{c7}\u{fc}\u{e9}\u{e2}\u{e4}\u{16f}\u{107}\u{e7}\u{142}\u{eb}\u{150}\u{151}\u{ee}\u{179}\u{c4}\u{106}\u{c9}\u{139}\u{13a}\u{f4}\u{f6}\u{13d}\u{13e}\u{15a}\u{15b}\u{d6}\u{dc}\u{164}\u{165}\u{141}\u{d7}\u{10d}\u{e1}\u{ed}\u{f3}\u{fa}\u{104}\u{105}\u{17d}\u{17e}\u{118}\u{119}\u{ac}\u{17a}\u{10c}\u{15f}\u{ab}\u{bb}\u{2591}\u{2592}\u{2593}\u{2502}\u{2524}\u{c1}\u{c2}\u{11a}\u{15e}\u{2563}\u{2551}\u{2557}\u{255d}\u{17b}\u{17c}\u{2510}\u{2514}\u{2534}\u{252c}\u{251c}\u{2500}\u{253c}\u{102}\u{103}\u{255a}\u{2554}\u{2569}\u{2566}\u{2560}\u{2550}\u{256c}\u{a4}\u{111}\u{110}\u{10e}\u{cb}\u{10f}\u{147}\u{cd}\u{ce}\u{11b}\u{2518}\u{250c}\u{2588}\u{2584}\u{162}\u{16e}\u{2580}\u{d3}\u{df}\u{d4}\u{143}\u{144}\u{148}\u{160}\u{161}\u{154}\u{da}\u{155}\u{170}\u{fd}\u{dd}\u{163}\u{b4}\u{ad}\u{2dd}\u{2db}\u{2c7}\u{2d8}\u{a7}\u{f7}\u{b8}\u{b0}\u{a8}\u{2d9}\u{171}\u{158}\u{159}\u{25a0}\u{a0}",
    ),
    (
        "ibm855",
        "\u{452}\u{402}\u{453}\u{403}\u{451}\u{401}\u{454}\u{404}\u{455}\u{405}\u{456}\u{406}\u{457}\u{407}\u{458}\u{408}\u{459}\u{409}\u{45a}\u{40a}\u{45b}\u{40b}\u{45c}\u{40c}\u{45e}\u{40e}\u{45f}\u{40f}\u{44e}\u{42e}\u{44a}\u{42a}\u{430}\u{410}\u{431}\u{411}\u{446}\u{426}\u{434}\u{414}\u{435}\u{415}\u{444}\u{424}\u{433}\u{413}\u{ab}\u{bb}\u{2591}\u{2592}\u{2593}\u{2502}\u{2524}\u{445}\u{425}\u{438}\u{418}\u{2563}\u{2551}\u{2557}\u{255d}\u{439}\u{419}\u{2510}\u{2514}\u{2534}\u{252c}\u{251c}\u{2500}\u{253c}\u{43a}\u{41a}\u{255a}\u{2554}\u{2569}\u{2566}\u{2560}\u{2550}\u{256c}\u{a4}\u{43b}\u{41b}\u{43c}\u{41c}\u{43d}\u{41d}\u{43e}\u{41e}\u{43f}\u{2518}\u{250c}\u{2588}\u{2584}\u{41f}\u{44f}\u{2580}\u{42f}\u{440}\u{420}\u{441}\u{421}\u{442}\u{422}\u{443}\u{423}\u{436}\u{416}\u{432}\u{412}\u{44c}\u{42c}\u{2116}\u{ad}\u{44b}\u{42b}\u{437}\u{417}\u{448}\u{428}\u{44d}\u{42d}\u{449}\u{429}\u{447}\u{427}\u{a7}\u{25a0}\u{a0}",
    ),
    (
        "ibm857",
        "\u{c7}\u{fc}\u{e9}\u{e2}\u{e4}\u{e0}\u{e5}\u{e7}\u{ea}\u{eb}\u{e8}\u{ef}\u{ee}\u{131}\u{c4}\u{c5}\u{c9}\u{e6}\u{c6}\u{f4}\u{f6}\u{f2}\u{fb}\u{f9}\u{130}\u{d6}\u{dc}\u{f8}\u{a3}\u{d8}\u{15e}\u{15f}\u{e1}\u{ed}\u{f3}\u{fa}\u{f1}\u{d1}\u{11e}\u{11f}\u{bf}\u{ae}\u{ac}\u{bd}\u{bc}\u{a1}\u{ab}\u{bb}\u{2591}\u{2592}\u{2593}\u{2502}\u{2524}\u{c1}\u{c2}\u{c0}\u{a9}\u{2563}\u{2551}\u{2557}\u{255d}\u{a2}\u{a5}\u{2510}\u{2514}\u{2534}\u{252c}\u{251c}\u{2500}\u{253c}\u{e3}\u{c3}\u{255a}\u{2554}\u{2569}\u{2566}\u{2560}\u{2550}\u{256c}\u{a4}\u{ba}\u{aa}\u{ca}\u{cb}\u{c8}\u{fffd}\u{cd}\u{ce}\u{cf}\u{2518}\u{250c}\u{2588}\u{2584}\u{a6}\u{cc}\u{2580}\u{d3}\u{df}\u{d4}\u{d2}\u{f5}\u{d5}\u{b5}\u{fffd}\u{d7}\u{da}\u{db}\u{d9}\u{ec}\u{ff}\u{af}\u{b4}\u{ad}\u{b1}\u{fffd}\u{be}\u{b6}\u{a7}\u{f7}\u{b8}\u{b0}\u{a8}\u{b7}\u{b9}\u{b3}\u{b2}\u{25a0}\u{a0}",
    ),
    (
        "ibm860",
        "\u{c7}\u{fc}\u{e9}\u{e2}\u{e3}\u{e0}\u{c1}\u{e7}\u{ea}\u{ca}\u{e8}\u{cd}\u{d4}\u{ec}\u{c3}\u{c2}\u{c9}\u{c0}\u{c8}\u{f4}\u{f5}\u{f2}\u{da}\u{f9}\u{cc}\u{d5}\u{dc}\u{a2}\u{a3}\u{d9}\u{20a7}\u{d3}\u{e1}\u{ed}\u{f3}\u{fa}\u{f1}\u{d1}\u{aa}\u{ba}\u{bf}\u{d2}\u{ac}\u{bd}\u{bc}\u{a1}\u{ab}\u{bb}\u{2591}\u{2592}\u{2593}\u{2502}\u{2524}\u{2561}\u{2562}\u{2556}\u{2555}\u{2563}\u{2551}\u{2557}\u{255d}\u{255c}\u{255b}\u{2510}\u{2514}\u{2534}\u{252c}\u{251c}\u{2500}\u{253c}\u{255e}\u{255f}\u{255a}\u{2554}\u{2569}\u{2566}\u{2560}\u{2550}\u{256c}\u{2567}\u{2568}\u{2564}\u{2565}\u{2559}\u{2558}\u{2552}\u{2553}\u{256b}\u{256a}\u{2518}\u{250c}\u{2588}\u{2584}\u{258c}\u{2590}\u{2580}\u{3b1}\u{df}\u{393}\u{3c0}\u{3a3}\u{3c3}\u{b5}\u{3c4}\u{3a6}\u{398}\u{3a9}\u{3b4}\u{221e}\u{3c6}\u{3b5}\u{2229}\u{2261}\u{b1}\u{2265}\u{2264}\u{2320}\u{2321}\u{f7}\u{2248}\u{b0}\u{2219}\u{b7}\u{221a}\u{207f}\u{b2}\u{25a0}\u{a0}",
    ),
    (
        "ibm861",
        "\u{c7}\u{fc}\u{e9}\u{e2}\u{e4}\u{e0}\u{e5}\u{e7}\u{ea}\u{eb}\u{e8}\u{d0}\u{f0}\u{de}\u{c4}\u{c5}\u{c9}\u{e6}\u{c6}\u{f4}\u{f6}\u{fe}\u{fb}\u{dd}\u{fd}\u{d6}\u{dc}\u{f8}\u{a3}\u{d8}\u{20a7}\u{192}\u{e1}\u{ed}\u{f3}\u{fa}\u{c1}\u{cd}\u{d3}\u{da}\u{bf}\u{2310}\u{ac}\u{bd}\u{bc}\u{a1}\u{ab}\u{bb}\u{2591}\u{2592}\u{2593}\u{2502}\u{2524}\u{2561}\u{2562}\u{2556}\u{2555}\u{2563}\u{2551}\u{2557}\u{255d}\u{255c}\u{255b}\u{2510}\u{2514}\u{2534}\u{252c}\u{251c}\u{2500}\u{253c}\u{255e}\u{255f}\u{255a}\u{2554}\u{2569}\u{2566}\u{2560}\u{2550}\u{256c}\u{2567}\u{2568}\u{2564}\u{2565}\u{2559}\u{2558}\u{2552}\u{2553}\u{256b}\u{256a}\u{2518}\u{250c}\u{2588}\u{2584}\u{258c}\u{2590}\u{2580}\u{3b1}\u{df}\u{393}\u{3c0}\u{3a3}\u{3c3}\u{b5}\u{3c4}\u{3a6}\u{398}\u{3a9}\u{3b4}\u{221e}\u{3c6}\u{3b5}\u{2229}\u{2261}\u{b1}\u{2265}\u{2264}\u{2320}\u{2321}\u{f7}\u{2248}\u{b0}\u{2219}\u{b7}\u{221a}\u{207f}\u{b2}\u{25a0}\u{a0}",
    ),
    (
        "ibm863",
        "\u{c7}\u{fc}\u{e9}\u{e2}\u{c2}\u{e0}\u{b6}\u{e7}\u{ea}\u{eb}\u{e8}\u{ef}\u{ee}\u{2017}\u{c0}\u{a7}\u{c9}\u{c8}\u{ca}\u{f4}\u{cb}\u{cf}\u{fb}\u{f9}\u{a4}\u{d4}\u{dc}\u{a2}\u{a3}\u{d9}\u{db}\u{192}\u{a6}\u{b4}\u{f3}\u{fa}\u{a8}\u{b8}\u{b3}\u{af}\u{ce}\u{2310}\u{ac}\u{bd}\u{bc}\u{be}\u{ab}\u{bb}\u{2591}\u{2592}\u{2593}\u{2502}\u{2524}\u{2561}\u{2562}\u{2556}\u{2555}\u{2563}\u{2551}\u{2557}\u{255d}\u{255c}\u{255b}\u{2510}\u{2514}\u{2534}\u{252c}\u{251c}\u{2500}\u{253c}\u{255e}\u{255f}\u{255a}\u{2554}\u{2569}\u{2566}\u{2560}\u{2550}\u{256c}\u{2567}\u{2568}\u{2564}\u{2565}\u{2559}\u{2558}\u{2552}\u{2553}\u{256b}\u{256a}\u{2518}\u{250c}\u{2588}\u{2584}\u{258c}\u{2590}\u{2580}\u{3b1}\u{df}\u{393}\u{3c0}\u{3a3}\u{3c3}\u{b5}\u{3c4}\u{3a6}\u{398}\u{3a9}\u{3b4}\u{221e}\u{3c6}\u{3b5}\u{2229}\u{2261}\u{b1}\u{2265}\u{2264}\u{2320}\u{2321}\u{f7}\u{2248}\u{b0}\u{2219}\u{b7}\u{221a}\u{207f}\u{b2}\u{25a0}\u{a0}",
    ),
    (
        "ibm864",
        "\u{b0}\u{b7}\u{2219}\u{221a}\u{2592}\u{2500}\u{2502}\u{253c}\u{2524}\u{252c}\u{251c}\u{2534}\u{2510}\u{250c}\u{2514}\u{2518}\u{3b2}\u{221e}\u{3c6}\u{b1}\u{bd}\u{bc}\u{2248}\u{ab}\u{bb}\u{fef7}\u{fef8}\u{fffd}\u{fffd}\u{fefb}\u{fefc}\u{fffd}\u{a0}\u{ad}\u{fe82}\u{a3}\u{a4}\u{fe84}\u{fffd}\u{fffd}\u{fe8e}\u{fe8f}\u{fe95}\u{fe99}\u{60c}\u{fe9d}\u{fea1}\u{fea5}\u{660}\u{661}\u{662}\u{663}\u{664}\u{665}\u{666}\u{667}\u{668}\u{669}\u{fed1}\u{61b}\u{feb1}\u{feb5}\u{feb9}\u{61f}\u{a2}\u{fe80}\u{fe81}\u{fe83}\u{fe85}\u{feca}\u{fe8b}\u{fe8d}\u{fe91}\u{fe93}\u{fe97}\u{fe9b}\u{fe9f}\u{fea3}\u{fea7}\u{fea9}\u{feab}\u{fead}\u{feaf}\u{feb3}\u{feb7}\u{febb}\u{febf}\u{fec1}\u{fec5}\u{fecb}\u{fecf}\u{a6}\u{ac}\u{f7}\u{d7}\u{fec9}\u{640}\u{fed3}\u{fed7}\u{fedb}\u{fedf}\u{fee3}\u{fee7}\u{feeb}\u{feed}\u{feef}\u{fef3}\u{febd}\u{fecc}\u{fece}\u{fecd}\u{fee1}\u{fe7d}\u{651}\u{fee5}\u{fee9}\u{feec}\u{fef0}\u{fef2}\u{fed0}\u{fed5}\u{fef5}\u{fef6}\u{fedd}\u{fed9}\u{fef1}\u{25a0}\u{fffd}",
    ),
    (
        "ibm865",
        "\u{c7}\u{fc}\u{e9}\u{e2}\u{e4}\u{e0}\u{e5}\u{e7}\u{ea}\u{eb}\u{e8}\u{ef}\u{ee}\u{ec}\u{c4}\u{c5}\u{c9}\u{e6}\u{c6}\u{f4}\u{f6}\u{f2}\u{fb}\u{f9}\u{ff}\u{d6}\u{dc}\u{f8}\u{a3}\u{d8}\u{20a7}\u{192}\u{e1}\u{ed}\u{f3}\u{fa}\u{f1}\u{d1}\u{aa}\u{ba}\u{bf}\u{2310}\u{ac}\u{bd}\u{bc}\u{a1}\u{ab}\u{a4}\u{2591}\u{2592}\u{2593}\u{2502}\u{2524}\u{2561}\u{2562}\u{2556}\u{2555}\u{2563}\u{2551}\u{2557}\u{255d}\u{255c}\u{255b}\u{2510}\u{2514}\u{2534}\u{252c}\u{251c}\u{2500}\u{253c}\u{255e}\u{255f}\u{255a}\u{2554}\u{2569}\u{2566}\u{2560}\u{2550}\u{256c}\u{2567}\u{2568}\u{2564}\u{2565}\u{2559}\u{2558}\u{2552}\u{2553}\u{256b}\u{256a}\u{2518}\u{250c}\u{2588}\u{2584}\u{258c}\u{2590}\u{2580}\u{3b1}\u{df}\u{393}\u{3c0}\u{3a3}\u{3c3}\u{b5}\u{3c4}\u{3a6}\u{398}\u{3a9}\u{3b4}\u{221e}\u{3c6}\u{3b5}\u{2229}\u{2261}\u{b1}\u{2265}\u{2264}\u{2320}\u{2321}\u{f7}\u{2248}\u{b0}\u{2219}\u{b7}\u{221a}\u{207f}\u{b2}\u{25a0}\u{a0}",
    ),
    (
        "ibm869",
        "\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{386}\u{fffd}\u{b7}\u{ac}\u{a6}\u{2018}\u{2019}\u{388}\u{2015}\u{389}\u{38a}\u{3aa}\u{38c}\u{fffd}\u{fffd}\u{38e}\u{3ab}\u{a9}\u{38f}\u{b2}\u{b3}\u{3ac}\u{a3}\u{3ad}\u{3ae}\u{3af}\u{3ca}\u{390}\u{3cc}\u{3cd}\u{391}\u{392}\u{393}\u{394}\u{395}\u{396}\u{397}\u{bd}\u{398}\u{399}\u{ab}\u{bb}\u{2591}\u{2592}\u{2593}\u{2502}\u{2524}\u{39a}\u{39b}\u{39c}\u{39d}\u{2563}\u{2551}\u{2557}\u{255d}\u{39e}\u{39f}\u{2510}\u{2514}\u{2534}\u{252c}\u{251c}\u{2500}\u{253c}\u{3a0}\u{3a1}\u{255a}\u{2554}\u{2569}\u{2566}\u{2560}\u{2550}\u{256c}\u{3a3}\u{3a4}\u{3a5}\u{3a6}\u{3a7}\u{3a8}\u{3a9}\u{3b1}\u{3b2}\u{3b3}\u{2518}\u{250c}\u{2588}\u{2584}\u{3b4}\u{3b5}\u{2580}\u{3b6}\u{3b7}\u{3b8}\u{3b9}\u{3ba}\u{3bb}\u{3bc}\u{3bd}\u{3be}\u{3bf}\u{3c0}\u{3c1}\u{3c3}\u{3c2}\u{3c4}\u{384}\u{ad}\u{b1}\u{3c5}\u{3c6}\u{3c7}\u{a7}\u{3c8}\u{385}\u{b0}\u{a8}\u{3c9}\u{3cb}\u{3b0}\u{3ce}\u{25a0}\u{a0}",
    ),
];

/// A DXF's $DWGCODEPAGE as written by different programs (any case; ISO8859-1, ISO8859_1, 8859_1; MAC_ROMAN) → the key the label table uses.
pub fn codepage_key(cp: &str) -> String {
    let t = js::trim(cp).to_uppercase();
    let mut k = t.replace('_', "-");
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let after_8859 = k.strip_prefix("ISO").unwrap_or(&k).strip_prefix("8859").map(|r| r.strip_prefix('-').unwrap_or(r).to_string());
    if let Some(n) = after_8859.filter(|n| digits(n)) {
        k = format!("ISO8859-{n}");
    }
    if k == "MAC-ROMAN" || k == "MACROMAN" {
        return "MAC-ROMAN".into();
    }
    if k.strip_prefix("ANSI-").is_some_and(digits) {
        k = k.replacen('-', "_", 1);
    }
    if k.strip_prefix("DOS").map(|r| r.strip_prefix('-').unwrap_or(r)).is_some_and(digits) {
        k = k.replacen('-', "", 1);
    }
    if let Some(n) = k.strip_prefix("CP").filter(|n| digits(n)) {
        let ansi = matches!(n, "874" | "932" | "936" | "949" | "950")
            || (n.len() == 4 && n.starts_with("125") && n.as_bytes().get(3).is_some_and(u8::is_ascii_digit));
        k = format!("{}{n}", if ansi { "ANSI_" } else { "DOS" });
    }
    if label_of(&k).is_some() { k } else { t }
}

fn encoding(label: &str) -> Option<&'static Encoding> {
    Encoding::for_label(label.as_bytes())
}

/// `decoderFor(label).decode(bytes)`: a decoder for the label, or a table for the DOS pages; unknown → windows-1252.
fn decode_with(label: &str, bytes: &[u8]) -> String {
    if let Some(e) = encoding(label) {
        return e.decode_without_bom_handling(bytes).0.into_owned();
    }
    match SBCS.iter().find(|(k, _)| *k == label) {
        Some((_, hi)) => {
            let table: Vec<char> = hi.chars().collect();
            bytes
                .iter()
                .map(|b| if *b < 128 { char::from(*b) } else { table.get(usize::from(*b) - 128).copied().unwrap_or('\u{fffd}') })
                .collect()
        }
        None => encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned(),
    }
}

/// `grab(name)` of `dxfHeaderInfo`: the value of a header variable found in the (latin1) head of a file, trimmed; "" when it is not there.
fn grab(head: &str, name: &str) -> String {
    let upper: Vec<char> = head.chars().map(|c| if c.is_ascii() { c.to_ascii_uppercase() } else { c }).collect();
    let chars: Vec<char> = head.chars().collect();
    let pat: Vec<char> = format!("${}", name.to_uppercase()).chars().collect();
    let mut from = 0usize;
    while from + pat.len() <= upper.len() {
        let Some(p) = (from..=upper.len() - pat.len()).find(|&i| upper.get(i..i + pat.len()) == Some(&pat[..])) else { break };
        from = p + 1;
        let mut i = p + pat.len();
        let nl = |i: &mut usize| -> bool {
            if chars.get(*i) == Some(&'\r') {
                *i += 1;
            }
            if chars.get(*i) == Some(&'\n') {
                *i += 1;
                true
            } else {
                false
            }
        };
        if !nl(&mut i) {
            continue;
        }
        while chars.get(i).is_some_and(|c| js::is_ws(*c)) {
            i += 1;
        }
        let d0 = i;
        while chars.get(i).is_some_and(char::is_ascii_digit) {
            i += 1;
        }
        if i == d0 || !nl(&mut i) {
            continue;
        }
        let v: String = chars.get(i..).unwrap_or_default().iter().take_while(|c| **c != '\r' && **c != '\n').collect();
        return js::trim(&v).to_string();
    }
    String::new()
}

/// `dxfHeaderInfo(bytes)`: the header's `$ACADVER` (upper-case) and `$DWGCODEPAGE` (as [`codepage_key`]).
pub fn dxf_header_info(bytes: &[u8]) -> (String, String) {
    let head =
        encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes.get(..bytes.len().min(65536)).unwrap_or_default()).0.into_owned();
    (grab(&head, "ACADVER").to_uppercase(), codepage_key(&grab(&head, "DWGCODEPAGE")))
}

fn utf8_strict(bytes: &[u8]) -> Option<String> {
    let (t, had_errors) = encoding_rs::UTF_8.decode_with_bom_removal(bytes);
    if had_errors { None } else { Some(t.into_owned()) }
}

/// `decodeDxfBytes(bytes)` → (text, encoding).
pub fn decode_dxf_bytes(bytes: &[u8]) -> (String, String) {
    let (version, codepage) = dxf_header_info(bytes);
    let label = label_of(&codepage);
    let modern = is_modern(&version);
    let western = matches!(codepage.as_str(), "" | "ANSI_1252" | "ASCII" | "ISO8859-1" | "UNDEFINED");
    if modern || western || label.is_none() {
        if let Some(u) = utf8_strict(bytes) {
            return (u, "utf-8".into());
        }
        let l = label.unwrap_or("windows-1252");
        return (decode_with(l, bytes), l.into());
    }
    let label = label.unwrap_or("windows-1252");
    let legacy =
        label.starts_with("windows-125") && label.len() == 12 && label.as_bytes().get(11).is_some_and(|b| (b'0'..=b'8').contains(b))
            || label.strip_prefix("iso-8859-").is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))
            || label.strip_prefix("ibm").is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))
            || label == "windows-874";
    if legacy
        && let Some(u) = utf8_strict(bytes)
        && u.chars().any(|c| u32::from(c) > 0x7f)
        && !has_two_latin1_high(&u)
    {
        return (u, "utf-8".into());
    }
    (decode_with(label, bytes), label.into())
}

/// `/^AC10(2[1-9]|[3-9]\d)$/.test(v) || /^AC1[1-9]\d\d$/.test(v) && v > 'AC1020'`
fn is_modern(v: &str) -> bool {
    let b = v.as_bytes();
    let d = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    if b.len() != 6 || !v.starts_with("AC1") {
        return false;
    }
    if v.starts_with("AC10")
        && ((b.get(4) == Some(&b'2') && b.get(5).is_some_and(|c| (b'1'..=b'9').contains(c)))
            || (b.get(4).is_some_and(|c| (b'3'..=b'9').contains(c)) && d(5)))
    {
        return true;
    }
    b.get(3).is_some_and(|c| (b'1'..=b'9').contains(c)) && d(4) && d(5) && v > "AC1020"
}
/// `/[\u0080-\u00ff]{2}/.test(u)`
fn has_two_latin1_high(u: &str) -> bool {
    let mut prev = false;
    for c in u.chars() {
        let hi = ('\u{80}'..='\u{ff}').contains(&c);
        if hi && prev {
            return true;
        }
        prev = hi;
    }
    false
}

/// `dbcs(label, hi, lo)`: the character a double-byte code stands for, or None.
fn dbcs(label: &str, hi: u8, lo: u8) -> Option<Vec<u16>> {
    let e = encoding(label)?;
    let s = e.decode_without_bom_handling(&[hi, lo]).0.into_owned();
    let u: Vec<u16> = s.encode_utf16().collect();
    if u.is_empty() || s.contains('\u{fffd}') || u.len() > 2 { None } else { Some(u) }
}

fn hexv(u: u16) -> Option<u32> {
    char::from_u32(u32::from(u)).and_then(|c| c.to_digit(16))
}
fn hex4(u: &[u16], at: usize) -> Option<u32> {
    let mut v = 0u32;
    for i in 0..4 {
        v = v * 16 + hexv(*u.get(at + i)?)?;
    }
    Some(v)
}

/// `unescapeText(s, codepage)`: \U+XXXX and \M+ escapes → characters; an escape that does not decode stays as it was. (A lone
/// surrogate from \U+D800…DFFF, which a JS string can hold, reads as U+FFFD.)
pub fn unescape_text(s: &str, codepage: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let cp_label = label_of(&codepage_key(codepage));
    let u: Vec<u16> = s.encode_utf16().collect();
    let bs = u16::from(b'\\');
    let eq = |i: usize, c: u8, _ci: bool| u.get(i).is_some_and(|x| *x == u16::from(c));
    // \U+XXXX
    let mut a: Vec<u16> = Vec::with_capacity(u.len());
    let mut i = 0;
    while i < u.len() {
        if u.get(i) == Some(&bs)
            && eq(i + 1, b'U', false)
            && eq(i + 2, b'+', false)
            && let Some(h) = hex4(&u, i + 3)
        {
            a.push(h as u16);
            i += 7;
            continue;
        }
        a.push(u.get(i).copied().unwrap_or(0));
        i += 1;
    }
    // \M+[1-5]XXXX | \M+XXXX (case-insensitive)
    let mut out: Vec<u16> = Vec::with_capacity(a.len());
    let mut i = 0;
    while i < a.len() {
        if a.get(i) == Some(&bs)
            && a.get(i + 1).is_some_and(|x| *x == u16::from(b'M') || *x == u16::from(b'm'))
            && a.get(i + 2) == Some(&u16::from(b'+'))
        {
            let group =
                a.get(i + 3).and_then(|x| char::from_u32(u32::from(*x))).filter(|c| ('1'..='5').contains(c)).and_then(|c| c.to_digit(10));
            let (g, h, n) = match group.and_then(|g| hex4(&a, i + 4).map(|h| (Some(g), h, 8))) {
                Some(t) => t,
                None => match hex4(&a, i + 3) {
                    Some(h) => (None, h, 7),
                    None => {
                        out.push(a.get(i).copied().unwrap_or(0));
                        i += 1;
                        continue;
                    }
                },
            };
            #[allow(clippy::manual_unwrap_or)] // the lint misreads the or-pattern: other labels (windows-125x) must give gbk
            let label = match g {
                Some(1) => "shift_jis",
                Some(2) => "big5",
                Some(3) => "euc-kr",
                Some(4) => "johab",
                Some(_) => "gbk",
                // only the four double-byte labels count; any other code page's label falls back to gbk
                None => match cp_label {
                    Some(l @ ("shift_jis" | "gbk" | "euc-kr" | "big5")) => l,
                    _ => "gbk",
                },
            };
            match dbcs(label, (h >> 8) as u8, (h & 0xff) as u8) {
                Some(r) => out.extend(r),
                None => out.extend(a.get(i..i + n).unwrap_or_default()),
            }
            i += n;
            continue;
        }
        out.push(a.get(i).copied().unwrap_or(0));
        i += 1;
    }
    String::from_utf16_lossy(&out)
}

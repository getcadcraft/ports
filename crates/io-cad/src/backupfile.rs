//! `backupfile.js` (0.14.0, MW.260): backup (.bak) and autosave (.sv$) files. Such a file is a drawing under another
//! name, so there is no reader here: the first bytes say which of this crate's readers takes it.
//!
//! - [`is_backup_name`]: true for `*.bak` and `*.sv$`.
//! - [`backup_stem`]: `plan.sv$` → `plan`, `plan.dwg.bak` → `plan` (the name the opened drawing gets).
//! - [`sniff_drawing`]: DWG, DXF or CBOR, by content, never by name.
//! - [`safe_file_name`]: a name Windows, macOS and Linux all take.
//! - [`folder_backup_name`]: one folder for all backups, the drawing's full path known: `plan [Site A 1a2b3c4d].bak`.
//! - [`numbered_backup_name`]: `plan.bak`, `plan (2).bak`, …
//! - [`open_backup`]: what the window's Open does with such a file (open-ui.js `openLocalNow`): the drawing as
//!   `Doc::load` takes it, named after the backup and marked so that the first Save asks for a name.

use cc_cad::js;
use serde_json::Value;

use crate::dxf_binary::is_binary_dxf;

/// What a backup is inside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dwg,
    Dxf,
    /// a backup the application wrote of a drawing saved as CBOR (dxf-cbor.js)
    Cbor,
}
impl Kind {
    /// The reference's word for it (`doc.meta.backupKind`).
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Dwg => "dwg",
            Kind::Dxf => "dxf",
            Kind::Cbor => "cbor",
        }
    }
}

/// `name` without `suffix` at its end, whatever the capitals.
fn strip_suffix_ci<'a>(name: &'a str, suffix: &str) -> Option<&'a str> {
    let cut = name.len().checked_sub(suffix.len())?;
    let (head, tail) = (name.get(..cut)?, name.get(cut..)?);
    tail.eq_ignore_ascii_case(suffix).then_some(head)
}
fn strip_any<'a>(name: &'a str, suffixes: &[&str]) -> &'a str {
    suffixes.iter().find_map(|s| strip_suffix_ci(name, s)).unwrap_or(name)
}

/// `isBackupName(name)`: does the name end in `.bak` or `.sv$`?
pub fn is_backup_name(name: &str) -> bool {
    [".bak", ".sv$"].iter().any(|s| strip_suffix_ci(name, s).is_some())
}

/// `backupStem(name)`: the name the opened drawing gets: without `.bak` / `.sv$`, then without `.dwg` / `.dxf` /
/// `.cbor`; "Drawing1" when nothing is left.
pub fn backup_stem(name: &str) -> String {
    let s = strip_any(strip_any(name, &[".bak", ".sv$"]), &[".dwg", ".dxf", ".cbor"]);
    if s.is_empty() { "Drawing1".into() } else { s.to_string() }
}

/// dxf-cbor.js `isCbor`: the self-described CBOR tag.
fn is_cbor(b: &[u8]) -> bool {
    b.len() > 3 && b.starts_with(&[0xd9, 0xd9, 0xf7])
}
/// dxf-cbor.js `isCborDxf`: a CBOR map that names the format in its first 160 bytes.
fn is_cbor_dxf(b: &[u8]) -> bool {
    const FORMAT: &[u8] = b"cadcraft-dxf-cbor";
    if b.len() < 24 {
        return false;
    }
    let first = if is_cbor(b) { b.get(3) } else { b.first() };
    if first.map(|f| f >> 5) != Some(5) {
        return false;
    }
    b.get(..b.len().min(160)).is_some_and(|head| head.windows(FORMAT.len()).any(|w| w == FORMAT))
}

/// `sniffDrawing(bytes)`: what kind of drawing the bytes are; None when they are none.
pub fn sniff_drawing(bytes: &[u8]) -> Option<Kind> {
    if bytes.len() < 6 {
        return None;
    }
    if let Some([b'A', b'C', b'1', b'0', a, b]) = bytes.get(..6)
        && a.is_ascii_digit()
        && b.is_ascii_digit()
    {
        return Some(Kind::Dwg);
    }
    if is_binary_dxf(bytes) {
        return Some(Kind::Dxf);
    }
    if is_cbor_dxf(bytes) || is_cbor(bytes) {
        return Some(Kind::Cbor);
    }
    // a text DXF starts with group 0 SECTION, after any 999 comments: looked for in the first 32,768 bytes and 400 lines
    let head = bytes.get(..bytes.len().min(32_768)).unwrap_or(bytes);
    let head = head.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(head);
    let mut lines: Vec<&[u8]> = Vec::with_capacity(400);
    let mut start = 0usize;
    let mut i = 0usize;
    while lines.len() < 400 {
        match head.get(i) {
            None => {
                lines.push(head.get(start..).unwrap_or(&[]));
                break;
            }
            Some(b'\r' | b'\n') => {
                lines.push(head.get(start..i).unwrap_or(&[]));
                // \r\n is one end of line
                if head.get(i) == Some(&b'\r') && head.get(i.saturating_add(1)) == Some(&b'\n') {
                    i = i.saturating_add(1);
                }
                start = i.saturating_add(1);
            }
            Some(_) => {}
        }
        i = i.saturating_add(1);
    }
    // the bytes as the characters of the same numbers: white space is 9 to 13, 32 and 160
    let ws = |c: &u8| matches!(c, 9..=13 | 32 | 0xa0);
    let trim = |l: &[u8]| -> Vec<u8> {
        let a = l.iter().position(|c| !ws(c)).unwrap_or(l.len());
        let b = l.iter().rposition(|c| !ws(c)).map_or(a, |p| p.saturating_add(1));
        l.get(a..b).unwrap_or(&[]).to_vec()
    };
    let lines: Vec<Vec<u8>> = lines.into_iter().map(trim).collect();
    let at = |k: usize| lines.get(k).map(Vec::as_slice);
    let mut k = 0usize;
    while at(k) == Some(b"") {
        k = k.saturating_add(1);
    }
    while at(k) == Some(b"999") {
        k = k.saturating_add(2);
    }
    (at(k) == Some(b"0") && at(k.saturating_add(1)) == Some(b"SECTION")).then_some(Kind::Dxf)
}

/// `safeFileName(s, max)`: a name every system takes: what a path or a shell would trip over becomes a dash, `max`
/// characters at most, no dots or spaces at the end; "Drawing" when nothing is left.
pub fn safe_file_name(s: &str, max: usize) -> String {
    let mut out = String::with_capacity(s.len());
    let mut run = false;
    for c in s.chars() {
        let bad = matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\u{0}'..='\u{1f}');
        if bad && !run {
            out.push('-');
        }
        if !bad {
            out.push(c);
        }
        run = bad;
    }
    let cut = js::slice16(&out, max);
    let name = js::trim(cut.trim_end_matches(['.', ' ']));
    if name.is_empty() { "Drawing".into() } else { name.to_string() }
}

/// FNV-1a over the text's UTF-16 units, as eight hex digits: a name tag only.
fn hex8(s: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for u in s.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}

/// `file.replace(/\.[^.]+$/, '')`: without its last extension.
fn without_extension(file: &str) -> &str {
    match file.rfind('.') {
        Some(i) if i.saturating_add(1) < file.len() => file.get(..i).unwrap_or(file),
        _ => file,
    }
}

/// `folderBackupName(path)`: the backup's name in the one folder for all backups. The last folder says which drawing
/// it is to a person; the eight characters after it keep two folders of the same name apart (on Windows, whatever
/// the capitals and the slashes).
pub fn folder_backup_name(path: &str) -> String {
    let sep = |c: char| c == '/' || c == '\\';
    let mut parts: Vec<&str> = path.split(sep).filter(|p| !p.is_empty()).collect();
    let file = parts.pop().unwrap_or("Drawing");
    let windows = path.contains('\\') || matches!(path.as_bytes(), [d, b':', ..] if d.is_ascii_alphabetic());
    // p.slice(0, p.length - file.length), counted as the reference counts (UTF-16 units)
    let units: Vec<u16> = path.encode_utf16().collect();
    let keep = units.len().saturating_sub(file.encode_utf16().count());
    let dir = String::from_utf16_lossy(units.get(..keep).unwrap_or(&[]));
    let dir = dir.trim_end_matches(sep);
    let last = match parts.last() {
        Some(l) => safe_file_name(l.strip_suffix(':').unwrap_or(l), 40),
        None => "top".into(),
    };
    let tag = if windows { hex8(&dir.to_lowercase().replace('\\', "/")) } else { hex8(dir) };
    format!("{} [{last} {tag}].bak", safe_file_name(&backup_stem(without_extension(file)), 100))
}

/// `numberedBackupName(stem, n)`: `plan.bak`, `plan (2).bak`, …
pub fn numbered_backup_name(stem: &str, n: usize) -> String {
    let number = if n > 1 { format!(" ({n})") } else { String::new() };
    format!("{}{number}.bak", safe_file_name(stem, 140))
}

/// Why a backup did not open.
#[derive(Clone, Debug, PartialEq)]
pub enum BackupError {
    /// neither a DWG nor a DXF inside (the window says `app.open.not_backup`)
    NotDrawing,
    /// a kind this tree has no reader for (a CBOR backup: dxf-cbor.js is not ported)
    Unsupported(Kind),
    /// the reader's own refusal
    Read(String),
}

/// A backup opened as a drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenedBackup {
    /// what `Doc::load` takes, its `meta` carrying `name` (the stem), `source` (the file's name), `size`, `backupKind`
    /// and `askName: true` as open-ui.js sets them; the window adds what else it keeps there (`format`)
    pub drawing: Value,
    /// the name the drawing gets
    pub stem: String,
    pub kind: Kind,
}

/// open-ui.js `openLocalNow` for a backup: the bytes read by the reader their content calls for, the drawing named
/// after the backup. It opens as an unsaved drawing: the window marks it so (`doc.savedVersion = -1`) and says
/// `app.open.backup`; `askName` makes its first Save ask for a name, so the backup itself is never written over.
pub fn open_backup(name: &str, bytes: &[u8]) -> Result<OpenedBackup, BackupError> {
    // the reference sniffs the first 32,768 bytes
    let kind = sniff_drawing(bytes.get(..bytes.len().min(32_768)).unwrap_or(bytes)).ok_or(BackupError::NotDrawing)?;
    let as_name = match kind {
        Kind::Dwg => "backup.dwg",
        Kind::Dxf => "backup.dxf",
        Kind::Cbor => return Err(BackupError::Unsupported(kind)),
    };
    let mut drawing = crate::import_bytes(as_name, bytes).map_err(|e| BackupError::Read(e.0))?;
    let stem = backup_stem(name);
    let Some(top) = drawing.as_object_mut() else { return Err(BackupError::Read("not a drawing".into())) };
    let meta = top.entry("meta").or_insert_with(|| Value::Object(serde_json::Map::new()));
    if !meta.is_object() {
        *meta = Value::Object(serde_json::Map::new());
    }
    if let Some(m) = meta.as_object_mut() {
        m.insert("name".into(), Value::String(stem.clone()));
        m.insert("source".into(), Value::String(name.to_string()));
        m.insert("size".into(), Value::from(bytes.len()));
        m.insert("backupKind".into(), Value::String(kind.as_str().into()));
        m.insert("askName".into(), Value::Bool(true));
    }
    Ok(OpenedBackup { drawing, stem, kind })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DXF: &str = "  0\nSECTION\n  2\nHEADER\n  0\nENDSEC\n  0\nEOF\n";

    /// The reference's own test (`tests/bin/test-cadcraft-backup.mjs`, "the sniff: by content, never by name"), then
    /// more corners as `sniffDrawing` of 0.14.0 answers them under node.
    #[test]
    fn the_sniff_is_by_content() {
        for v in ["AC1012", "AC1014", "AC1015", "AC1018", "AC1021", "AC1024", "AC1027", "AC1032", "AC1009"] {
            assert_eq!(sniff_drawing(format!("{v}\0\0\0\0\0").as_bytes()), Some(Kind::Dwg), "DWG {v}");
        }
        assert_eq!(sniff_drawing(DXF.as_bytes()), Some(Kind::Dxf), "text DXF");
        assert_eq!(sniff_drawing(DXF.replace('\n', "\r\n").as_bytes()), Some(Kind::Dxf), "text DXF, CRLF");
        assert_eq!(sniff_drawing(&[&[0xef, 0xbb, 0xbf][..], DXF.as_bytes()].concat()), Some(Kind::Dxf), "text DXF with a byte order mark");
        assert_eq!(
            sniff_drawing(format!("999\nmade by a program\n999\nanother\n{DXF}").as_bytes()),
            Some(Kind::Dxf),
            "text DXF after comments"
        );
        let binary = crate::dxf_binary::text_to_binary_dxf(DXF, false).expect("binary DXF");
        assert_eq!(sniff_drawing(&binary), Some(Kind::Dxf), "binary DXF");
        assert_eq!(sniff_drawing(b"This is a letter, not a drawing.\n"), None, "a text file is refused");
        assert_eq!(sniff_drawing(b"0\nbananas\n"), None, "a 0 line without SECTION is refused");
        assert_eq!(sniff_drawing(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]), None, "garbage is refused");
        assert_eq!(sniff_drawing(b"PK\x03\x04 zip"), None, "a zip is refused");
        assert!(sniff_drawing(&[]).is_none() && sniff_drawing(b"AC10").is_none(), "empty and cut-off files are refused");

        // under node
        assert_eq!(sniff_drawing(b"AC1032"), Some(Kind::Dwg));
        for none in
            [&b"AC103"[..], b"AC10x2\0\0", b"AC1100\0\0", b"0\nsection\n", b"0\nSECTIO", b"     0\n", b"999\n999\n999\n0\nSECTION\n"]
        {
            assert_eq!(sniff_drawing(none), None, "{:?}", String::from_utf8_lossy(none));
        }
        assert_eq!(sniff_drawing(DXF.replace('\n', "\r").as_bytes()), Some(Kind::Dxf), "CR alone ends a line");
        assert_eq!(sniff_drawing(format!("\n\n  \n{DXF}").as_bytes()), Some(Kind::Dxf), "blank lines first");
        assert_eq!(sniff_drawing(format!("999\nc\n\n{DXF}").as_bytes()), None, "a blank line after a comment");
        assert_eq!(
            sniff_drawing(&[&[0xa0, b'0', 0xa0, b'\n'][..], b"SECTION\n"].concat()),
            Some(Kind::Dxf),
            "no-break spaces are white space"
        );
        // 400 lines and 32,768 bytes are looked at, no more
        assert_eq!(sniff_drawing(format!("{}0\nSECTION\n", "\n".repeat(398)).as_bytes()), Some(Kind::Dxf));
        assert_eq!(sniff_drawing(format!("{}0\nSECTION\n", "\n".repeat(399)).as_bytes()), None);
        assert_eq!(sniff_drawing(format!("{}0\nSECTION\n", " ".repeat(32_757)).as_bytes()), Some(Kind::Dxf));
        assert_eq!(sniff_drawing(format!("{}\n0\nSECTION\n", " ".repeat(32_768)).as_bytes()), None);
        // CBOR: the tag, or a map that names the format in its first 160 bytes
        assert_eq!(sniff_drawing(&[0xd9, 0xd9, 0xf7, 0xa0, 0, 0]), Some(Kind::Cbor));
        let map = |first: u8, pad: usize| [&[first][..], &vec![0u8; pad], b"cadcraft-dxf-cbor", &[0u8; 8]].concat();
        assert_eq!(sniff_drawing(&map(0xa1, 7)), Some(Kind::Cbor));
        assert_eq!(sniff_drawing(&map(0x81, 7)), None, "not a map");
        assert_eq!(sniff_drawing(&map(0xa1, 142)), Some(Kind::Cbor));
        assert_eq!(sniff_drawing(&map(0xa1, 150)), None, "the name past the first 160 bytes");
        assert_eq!(sniff_drawing(&[&[0xa1][..], b"cadcraft-dxf-cbor"].concat()), None, "shorter than 24 bytes");
    }

    /// The reference's own test ("names"), then more as 0.14.0 answers under node.
    #[test]
    fn the_names_of_backups() {
        assert!(is_backup_name("plan.bak") && is_backup_name("PLAN.SV$") && !is_backup_name("plan.dwg") && !is_backup_name("plan.bak.txt"));
        assert!(is_backup_name("a.BaK") && is_backup_name(".sv$") && is_backup_name("a.sv$.bak"));
        assert!(!is_backup_name("bak") && !is_backup_name("x.sv$ ") && !is_backup_name(""));
        for (name, stem) in [
            ("plan.bak", "plan"),
            ("plan.sv$", "plan"),
            ("plan.dwg.bak", "plan"),
            ("a.b.bak", "a.b"),
            ("PLAN.DXF.SV$", "PLAN"),
            ("x.cbor.bak", "x"),
            (".bak", "Drawing1"),
            ("", "Drawing1"),
            ("plan.dwg", "plan"),
            ("plan.bak.bak", "plan.bak"),
            ("plan.dwg.dxf.bak", "plan.dwg"),
            ("plan", "plan"),
        ] {
            assert_eq!(backup_stem(name), stem, "{name}");
        }

        let (n1, n2, n3) = (
            folder_backup_name("C:\\Work\\Site A\\plan.dwg"),
            folder_backup_name("C:\\Other\\Site A\\plan.dwg"),
            folder_backup_name("c:\\work\\site a\\plan.dwg"),
        );
        assert_eq!(n1, "plan [Site A fc2171e9].bak", "one folder: the name carries the folder");
        assert_eq!(n2, "plan [Site A 968a0a92].bak", "two folders of one name do not collide");
        assert_eq!(n3, "plan [site a fc2171e9].bak", "Windows paths: case does not matter");
        assert_eq!(folder_backup_name("/home/a/we:ird*?\"<>|/pl|an.dwg"), "pl-an [we-ird- 35b8b64e].bak", "Windows-safe");
        assert_eq!(folder_backup_name("/plan.dwg"), "plan [top 811c9dc5].bak", "a file at the root");
        for (path, name) in [
            ("plan.dwg", "plan [top 811c9dc5].bak"),
            ("", "Drawing [top 811c9dc5].bak"),
            ("/a/b/", "b [a ffa0fc0c].bak"),
            ("D:plan.dwg", "D-plan [top 811c9dc5].bak"),
            ("\\\\server\\share\\job\\plan.v2.dxf", "plan.v2 [job f87ec514].bak"),
            ("/x/y/plan.dwg.bak", "plan [y 78ee5b9a].bak"),
            ("/x/Ünï/plän.dwg", "plän [Ünï 887e0916].bak"),
            ("C:/Work/Site A/plan.dwg", "plan [Site A fc2171e9].bak"),
            ("/a/b:/c.dwg", "c [b a06d0902].bak"),
        ] {
            assert_eq!(folder_backup_name(path), name, "{path}");
        }
        let long = folder_backup_name(&format!("/a/{}/{}.dwg", "L".repeat(60), "N".repeat(150)));
        assert_eq!(long, format!("{} [{} 669427c6].bak", "N".repeat(100), "L".repeat(40)));

        assert_eq!(numbered_backup_name("plan", 1), "plan.bak");
        assert_eq!(numbered_backup_name("plan", 2), "plan (2).bak");
        assert_eq!(numbered_backup_name("pl/an", 12), "pl-an (12).bak");
        assert_eq!(numbered_backup_name("", 3), "Drawing (3).bak");
        assert_eq!(numbered_backup_name(&"x".repeat(150), 2), format!("{} (2).bak", "x".repeat(140)));
    }

    /// `safeFileName` of 0.14.0 under node.
    #[test]
    fn a_name_every_system_takes() {
        for (s, max, want) in [
            ("plan", 120, "plan"),
            ("a/b\\c:d*e?f\"g<h>i|j", 120, "a-b-c-d-e-f-g-h-i-j"),
            ("a//\\\\b", 120, "a-b"),
            ("name. . ", 120, "name"),
            ("  lead", 120, "lead"),
            ("", 120, "Drawing"),
            ("...", 120, "Drawing"),
            ("abc.. def", 5, "abc"),
            ("tab\there\u{1}\u{1f}", 120, "tab-here-"),
            ("é😀é😀é😀", 4, "é😀é"),
            ("a:", 1, "a"),
        ] {
            assert_eq!(safe_file_name(s, max), want, "{s:?}");
        }
        assert_eq!(safe_file_name(&"x".repeat(130), 120), "x".repeat(120));
    }

    /// A backup opens by what it is inside, whatever it is called: named after the backup, marked so that Save asks
    /// for a name (open-ui.js `openLocalNow`: `meta.name`, `source`, `size`, `backupKind`, `askName`).
    #[test]
    fn a_backup_opens_as_the_drawing_it_is() {
        let dxf = "  0\nSECTION\n  2\nENTITIES\n  0\nLINE\n  8\n0\n 10\n1\n 20\n2\n 11\n3\n 21\n4\n  0\nENDSEC\n  0\nEOF\n";
        for (name, stem) in [("plan.bak", "plan"), ("Plan.dwg.SV$", "Plan"), ("odd name.dxf.bak", "odd name")] {
            let got = open_backup(name, dxf.as_bytes()).expect("opens");
            assert_eq!((got.stem.as_str(), got.kind), (stem, Kind::Dxf));
            let m = &got.drawing["meta"];
            assert_eq!((m["name"].as_str(), m["source"].as_str(), m["size"].as_u64()), (Some(stem), Some(name), Some(dxf.len() as u64)));
            assert_eq!((m["backupKind"].as_str(), m["askName"].as_bool()), (Some("dxf"), Some(true)));
            let mut doc = cc_cad::Doc::new();
            doc.load(&got.drawing);
            assert_eq!(doc.count(), 1, "the line of the file");
        }
        // a binary DXF under a backup's name
        let binary = crate::dxf_binary::text_to_binary_dxf(dxf, false).expect("binary DXF");
        assert_eq!(open_backup("plan.bak", &binary).map(|o| o.kind), Ok(Kind::Dxf));
        // what is no drawing is refused, by content
        assert_eq!(open_backup("letter.bak", b"This is a letter, not a drawing.\n"), Err(BackupError::NotDrawing));
        assert_eq!(open_backup("empty.sv$", b""), Err(BackupError::NotDrawing));
        assert_eq!(open_backup("zip.bak", b"PK\x03\x04 zip"), Err(BackupError::NotDrawing));
        // a CBOR backup: this tree has no reader for it, and says so instead of guessing
        assert_eq!(open_backup("plan.bak", &[0xd9, 0xd9, 0xf7, 0xa0, 0, 0]), Err(BackupError::Unsupported(Kind::Cbor)));
        // a damaged DWG is the reader's to refuse or to read as far as it goes: never a panic
        let _ = open_backup("cut.bak", b"AC1032\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
    }
}

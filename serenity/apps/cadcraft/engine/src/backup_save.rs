//! `backup-save.js` (0.14.0, MW.260) — Settings › Files, "Keep a backup when saving": on each save the drawing as it
//! was before that save is written as `<name>.bak`, beside the drawing or into one folder for all. Off by default.
//! IO-injected, like the reference: the keeper owns the rules, never a file.
//!
//! ```text
//! let mut bk = BackupKeeper::new(io, lang);
//! bk.opened(&mut doc, name, bytes, path)        remember the drawing as it was opened
//! let job = bk.prepare(&mut doc, target_path)   BEFORE the save writes: holds the previous bytes while they are there
//! bk.commit(job, &result, data)                 after a save that worked: writes the backup, remembers what was saved
//! ```
//!
//! A backup that cannot be written is said in the command line and never stops the save.
//!
//! This is the reference's desktop half: files by their paths, a shell that lets the app write only what the person
//! chose, so a folder is asked for the first time it is needed. The browser half (folder handles kept in IndexedDB,
//! backups told apart by a number because a page is not told a drawing's folder) has nothing to stand on here and is
//! not ported.

use std::collections::BTreeMap;

use cc_cad::Doc;
use cc_io_cad::backupfile::{folder_backup_name, numbered_backup_name, safe_file_name};
use serde_json::Value;

use crate::lang::Lang;

/// The setting: `'off' | 'beside' | 'folder'`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    /// `plan.bak` next to `plan.dwg`
    Beside,
    /// every backup into the one folder the person chose
    Folder,
}
impl Mode {
    /// The setting as it is stored; anything else is off.
    pub fn of(s: &str) -> Mode {
        match s {
            "beside" => Mode::Beside,
            "folder" => Mode::Folder,
            _ => Mode::Off,
        }
    }
}

/// A folder the person chose: `{ name, path }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    pub path: String,
}

/// What the keeper asks of its host (`fileHost.desktop`, `fileHost.pickFolder`, `ask`, `print`).
pub trait BackupIo {
    /// Can this host keep a backup at all (`canKeepBackups`: it writes files and has a folder dialog)?
    fn can(&self) -> bool {
        true
    }
    /// The file's bytes; None when it is not there or cannot be read.
    fn read_file(&mut self, path: &str) -> Option<Vec<u8>>;
    /// Write a file. The error's text is what the person is told; a text with `not_allowed` in it means the shell
    /// does not let the app write there until the person has chosen the folder.
    fn write_file(&mut self, path: &str, bytes: &[u8]) -> Result<(), String>;
    /// The folder window (`pickFolder({ write: true, id: 'cadcraft-backup', title })`): the folder chosen, which the
    /// shell then lets the app write into; None when the window was closed.
    fn pick_folder(&mut self, title: &str) -> Option<Folder>;
    /// A question with two buttons (`skip`, `go`) → true for `go`.
    fn ask(&mut self, title: &str, text: &str, skip: &str, go: &str) -> bool;
    fn print(&mut self, line: &str);
    /// The host's clock in milliseconds (a drawing's backup id is made from it).
    fn now_ms(&self) -> f64;
}

/// The drawing as last opened or saved.
#[derive(Clone, Debug, Default, PartialEq)]
struct Place {
    data: Option<Vec<u8>>,
    name: String,
    path: Option<String>,
    /// a save made with the setting off left what is held out of date
    stale: bool,
}

/// How a save ended (`result.how`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// written to its file
    Written,
    /// handed to the person as a copy
    Downloaded,
}

/// The save's `{ how, name, path }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved<'a> {
    pub how: How,
    pub name: &'a str,
    pub path: Option<&'a str>,
}

/// What `prepare` hands to `commit`: the previous state of the drawing, held while it is still there.
#[derive(Debug)]
pub struct Job {
    id: String,
    prev: Option<Place>,
}

/// What happened to the backup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// there was nothing to back up (a first save, a save under another name or to another place)
    None,
    /// written here
    Where(String),
    /// not written, and why
    Why(String),
    /// the person said not this time
    Skipped,
}

/// `p.slice(0, Math.max(p.lastIndexOf('/'), p.lastIndexOf('\\')))`: the path without its last part.
fn dir_of_path(p: &str) -> String {
    match p.rfind(['/', '\\']) {
        Some(i) => p.get(..i).unwrap_or("").to_string(),
        // (the reference cuts the last character off a bare name; a bare name is no path the keeper is given)
        None => {
            let mut s = p.to_string();
            s.pop();
            s
        }
    }
}
/// `dir + sep + name`: a backslash when the folder is written with backslashes only.
fn join_path(dir: &str, name: &str) -> String {
    let sep = if dir.contains('\\') && !dir.contains('/') { '\\' } else { '/' };
    format!("{dir}{sep}{name}")
}
fn file_of_path(p: &str) -> &str {
    p.rsplit(['/', '\\']).next().unwrap_or(p)
}
/// `String(name || 'Drawing1').replace(/\.[^.]+$/, '')`
fn stem_of(name: &str) -> &str {
    let name = if name.is_empty() { "Drawing1" } else { name };
    match name.rfind('.') {
        Some(i) if i.saturating_add(1) < name.len() => name.get(..i).unwrap_or(name),
        _ => name,
    }
}

/// `Number.prototype.toString(36)` of a whole number of milliseconds.
fn base36(ms: f64) -> String {
    // a clock reading: whole, positive and far below 2^63
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let mut n = if ms.is_finite() && ms > 0.0 { ms.floor().min(9.0e15) as u64 } else { 0 };
    if n == 0 {
        return "0".into();
    }
    let mut digits = Vec::new();
    while n > 0 {
        digits.push(char::from_digit(u32::try_from(n % 36).unwrap_or(0), 36).unwrap_or('0'));
        n /= 36;
    }
    digits.iter().rev().collect()
}

/// The keeper (`createBackupKeeper`).
pub struct BackupKeeper<I: BackupIo> {
    io: I,
    lang: Lang,
    mode: Mode,
    /// `doc.meta.backupId` → the drawing as last opened or saved
    last: BTreeMap<String, Place>,
    seq: u64,
    /// the folder chosen for "one folder for all" (the reference keeps it in the browser's store: the host keeps it
    /// with its settings, through [`BackupKeeper::chosen`] and [`BackupKeeper::set_chosen`])
    folder: Option<Folder>,
}

impl<I: BackupIo> BackupKeeper<I> {
    pub fn new(io: I, lang: Lang) -> Self {
        BackupKeeper { io, lang, mode: Mode::Off, last: BTreeMap::new(), seq: 0, folder: None }
    }
    pub fn io(&mut self) -> &mut I {
        &mut self.io
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    /// The setting changed.
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }
    /// `can()`
    pub fn can(&self) -> bool {
        self.io.can()
    }
    /// `chosen()`: the folder for "one folder for all", when one is chosen.
    pub fn chosen(&self) -> Option<&Folder> {
        self.folder.as_ref()
    }
    /// The folder as the host's settings remember it.
    pub fn set_chosen(&mut self, folder: Option<Folder>) {
        self.folder = folder;
    }
    /// `choose()`: the folder window (the Settings button, and the first backup that needs a folder).
    pub fn choose(&mut self) -> Option<Folder> {
        let title = self.lang.s("backup.folder.title");
        let f = self.io.pick_folder(&title)?;
        self.folder = Some(f.clone());
        Some(f)
    }

    fn on(&self) -> bool {
        self.mode != Mode::Off && self.io.can()
    }
    /// `idOf(doc)`: `doc.meta.backupId`, made the first time it is asked for.
    fn id_of(&mut self, doc: &mut Doc) -> String {
        if let Some(Value::String(id)) = doc.meta.get("backupId")
            && !id.is_empty()
        {
            return id.clone();
        }
        self.seq = self.seq.saturating_add(1);
        let id = format!("b{}-{}", base36(self.io.now_ms()), self.seq);
        doc.meta.insert("backupId".into(), Value::String(id.clone()));
        id
    }
    /// A question first: the shell shows its folder window after it.
    fn question(&mut self, text: &str, go: &str) -> bool {
        let (title, skip) = (self.lang.s("backup.ask.title"), self.lang.s("backup.ask.skip"));
        self.io.ask(&title, text, &skip, go)
    }

    /// `opened(doc, file, hostFile)`: remember the drawing as it was opened. Where it came from is kept even with the
    /// setting off, so the setting can be switched on later.
    pub fn opened(&mut self, doc: &mut Doc, name: &str, bytes: &[u8], path: Option<&str>) {
        let id = self.id_of(doc);
        let data = self.on().then(|| bytes.to_vec());
        self.last.insert(id, Place { data, name: name.to_string(), path: path.map(str::to_string), stale: false });
    }

    /// `prepare(doc, target)`: before the save writes. `target` is the path Save will write or came from (a drawing
    /// opened before the setting was on is read from it). None when the setting is off.
    pub fn prepare(&mut self, doc: &mut Doc, target: Option<&str>) -> Option<Job> {
        let id = self.id_of(doc);
        if !self.on() {
            // a save made with the setting off leaves what is held (and the file on disk, after a download) out of date
            if let Some(prev) = self.last.get_mut(&id) {
                prev.data = None;
                prev.stale = true;
            }
            return None;
        }
        let mut prev = self.last.get(&id).cloned();
        let remembered = prev.as_ref().filter(|p| p.data.is_none() && !p.stale).and_then(|p| p.path.clone());
        let unread = prev.as_ref().is_none_or(|p| p.data.is_none() && !p.stale);
        let disk = match target {
            Some(t) => Some(t.to_string()),
            None if unread => remembered,
            None => None,
        };
        // the file on disk, while it is still the previous save (moved or no longer readable: what is remembered)
        if let Some(path) = disk
            && let Some(data) = self.io.read_file(&path)
        {
            prev = Some(Place { data: Some(data), name: file_of_path(&path).to_string(), path: Some(path), stale: false });
        }
        Some(Job { id, prev })
    }

    /// `job.commit({ result, data })`: after a save that worked: the backup is written when this save went over the
    /// file the previous state came from, said in the command line, and what was saved is remembered for the next.
    pub fn commit(&mut self, job: Job, result: &Saved<'_>, data: &[u8]) -> Outcome {
        let Job { id, prev } = job;
        let downloaded = result.how == How::Downloaded;
        let dest_path: Option<String> =
            result.path.map(str::to_string).or_else(|| if downloaded { prev.as_ref().and_then(|p| p.path.clone()) } else { None });
        // a backup is of the same drawing file only: a Save as to another name or place starts afresh
        let same_file = prev.as_ref().is_some_and(|p| match result.path {
            Some(path) => p.path.as_deref() == Some(path),
            None => p.name.to_lowercase() == result.name.to_lowercase(),
        });
        let mut out = Outcome::None;
        if same_file && let Some(bytes) = prev.as_ref().and_then(|p| p.data.as_deref()) {
            out = match self.write(bytes, result.name, dest_path.as_deref()) {
                Ok(o) => o,
                Err(why) => Outcome::Why(why),
            };
            let line = match &out {
                Outcome::Where(file) => self.lang.t("backup.done", &[("file", file.clone())]),
                Outcome::Why(why) => self.lang.t("backup.failed", &[("why", why.clone())]),
                _ => self.lang.s("backup.skipped"),
            };
            self.io.print(&line);
        }
        self.last.insert(id, Place { data: Some(data.to_vec()), name: result.name.to_string(), path: dest_path, stale: false });
        out
    }

    /// `write(doc, prev, dest)`: the backup's place by the setting, and the bytes written there. Err: the write's own
    /// failure, in its words.
    fn write(&mut self, bytes: &[u8], dest_name: &str, dest_path: Option<&str>) -> Result<Outcome, String> {
        let name = numbered_backup_name(stem_of(dest_name), 1);
        let folder_title = self.lang.s("backup.folder.title");
        let choose = self.lang.s("backup.ask.choose");
        if self.mode == Mode::Beside {
            let Some(path) = dest_path else { return Ok(Outcome::Why(self.lang.s("backup.why.no_place"))) };
            let to = join_path(&dir_of_path(path), &name);
            if let Err(e) = self.io.write_file(&to, bytes) {
                if !e.contains("not_allowed") {
                    return Err(e);
                }
                let text = self.lang.t("backup.ask.beside", &[("file", dest_name.to_string())]);
                if !self.question(&text, &choose) || self.io.pick_folder(&folder_title).is_none() {
                    return Ok(Outcome::Skipped);
                }
                self.io.write_file(&to, bytes)?;
            }
            return Ok(Outcome::Where(to));
        }
        let folder = match self.folder.clone() {
            Some(f) => f,
            None => {
                let text = self.lang.s("backup.ask.folder");
                if !self.question(&text, &choose) {
                    return Ok(Outcome::Skipped);
                }
                let Some(f) = self.choose() else { return Ok(Outcome::Skipped) };
                f
            }
        };
        let file = dest_path.map_or_else(|| safe_file_name(&name, 120), folder_backup_name);
        let to = join_path(&folder.path, &file);
        self.io.write_file(&to, bytes)?;
        Ok(Outcome::Where(to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The reference test's fake desktop bridge: the shell writes only what the person chose.
    #[derive(Default)]
    struct Desk {
        files: BTreeMap<String, Vec<u8>>,
        granted: Vec<String>,
        /// folders the folder window will give, in order
        folders: Vec<String>,
        /// the answer to a question
        go: bool,
        /// a path that cannot be written for another reason
        full: Option<String>,
        said: Vec<String>,
        asked: Vec<String>,
        can: bool,
    }
    impl BackupIo for Desk {
        fn can(&self) -> bool {
            self.can
        }
        fn read_file(&mut self, path: &str) -> Option<Vec<u8>> {
            self.files.get(path).cloned()
        }
        fn write_file(&mut self, path: &str, bytes: &[u8]) -> Result<(), String> {
            if self.full.as_deref().is_some_and(|f| path.starts_with(f)) {
                return Err("disk full".into());
            }
            if !self.granted.iter().any(|g| path.starts_with(&format!("{g}/")) || path.starts_with(&format!("{g}\\"))) {
                return Err("not_allowed: outside".into());
            }
            self.files.insert(path.into(), bytes.to_vec());
            Ok(())
        }
        fn pick_folder(&mut self, title: &str) -> Option<Folder> {
            self.asked.push(format!("pick:{title}"));
            if self.folders.is_empty() {
                return None;
            }
            let p = self.folders.remove(0);
            self.granted.push(p.clone());
            Some(Folder { name: p.rsplit('/').next().unwrap_or("").to_string(), path: p })
        }
        fn ask(&mut self, title: &str, text: &str, skip: &str, go: &str) -> bool {
            self.asked.push(format!("{title}|{text}|cancel={skip},go={go}"));
            self.go
        }
        fn print(&mut self, line: &str) {
            self.said.push(line.into());
        }
        fn now_ms(&self) -> f64 {
            1_796_947_200_000.0
        }
    }

    fn lang() -> Lang {
        let text = include_str!("../../../../assets/lang/cadcraft/0.14.0/en.json");
        Lang::new(&serde_json::from_str::<Value>(text).expect("the catalog"))
    }
    fn keeper(mode: Mode, files: &[(&str, &str)], folders: &[&str]) -> BackupKeeper<Desk> {
        let io = Desk {
            files: files.iter().map(|(p, s)| ((*p).to_string(), s.as_bytes().to_vec())).collect(),
            folders: folders.iter().map(|s| (*s).to_string()).collect(),
            go: true,
            can: true,
            ..Desk::default()
        };
        let mut k = BackupKeeper::new(io, lang());
        k.set_mode(mode);
        k
    }
    fn written<'a>(name: &'a str, path: &'a str) -> Saved<'a> {
        Saved { how: How::Written, name, path: Some(path) }
    }
    fn down(name: &str) -> Saved<'_> {
        Saved { how: How::Downloaded, name, path: None }
    }
    /// `save(k, d, data, result, target)` of the reference's test: prepare, then commit.
    fn save(k: &mut BackupKeeper<Desk>, d: &mut Doc, data: &str, result: &Saved<'_>, target: Option<&str>) -> Option<Outcome> {
        let job = k.prepare(d, target)?;
        Some(k.commit(job, result, data.as_bytes()))
    }
    fn backups(k: &mut BackupKeeper<Desk>) -> Vec<(String, String)> {
        k.io()
            .files
            .iter()
            .filter(|(p, _)| p.ends_with(".bak"))
            .map(|(p, b)| (p.clone(), String::from_utf8_lossy(b).into_owned()))
            .collect()
    }
    fn pair(p: &str, s: &str) -> (String, String) {
        (p.to_string(), s.to_string())
    }

    const ASK_BESIDE: &str = "Keep a backup|To write the backup beside \"plan.dwg\", choose the folder it is in (or a folder above it). This is asked once for a folder.|cancel=Not this time,go=Choose folder";
    const ASK_FOLDER: &str = "Keep a backup|Choose the folder that backups of your drawings go into.|cancel=Not this time,go=Choose folder";
    const PICK: &str = "pick:Folder for drawing backups";
    const P: &str = "/p/a/plan.dwg";

    /// The reference's own test (`test-cadcraft-backup.mjs`, "desktop: the shell writes only what the person chose"),
    /// beside the drawing: the file on disk before the save, after the folder was chosen; a second save is not asked
    /// again. The lines are the reference's, run under node with the real catalog.
    #[test]
    fn desktop_beside_the_drawing() {
        let mut k = keeper(Mode::Beside, &[(P, "disk0")], &["/p/a"]);
        let mut d = Doc::new();
        assert_eq!(save(&mut k, &mut d, "first", &written("plan.dwg", P), Some(P)), Some(Outcome::Where("/p/a/plan.bak".into())));
        assert_eq!(backups(&mut k), [pair("/p/a/plan.bak", "disk0")]);
        assert_eq!(k.io().said, ["Backup written: /p/a/plan.bak (the drawing as it was before this save)."]);
        assert_eq!(k.io().asked, [ASK_BESIDE, PICK]);
        k.io().files.insert(P.into(), b"first".to_vec());
        assert_eq!(save(&mut k, &mut d, "second", &written("plan.dwg", P), Some(P)), Some(Outcome::Where("/p/a/plan.bak".into())));
        assert_eq!(backups(&mut k), [pair("/p/a/plan.bak", "first")]);
        assert_eq!(k.io().asked.len(), 2, "not asked again");
        // the drawing got its id: 'b' + the clock in base 36 + '-' + a count
        assert_eq!(d.meta.get("backupId"), Some(&json!("bmxi7ytc0-1")));
    }

    /// The reference's own test, one folder for all: two drawings of one name get two names; the folder is asked for
    /// once and remembered. Names as the reference writes them under node.
    #[test]
    fn desktop_one_folder_for_all() {
        let mut k = keeper(Mode::Folder, &[(P, "disk0"), ("/p/b/plan.dwg", "diskB")], &["/bk"]);
        for p in [P, "/p/b/plan.dwg"] {
            let mut d = Doc::new();
            assert!(matches!(save(&mut k, &mut d, "x", &written("plan.dwg", p), Some(p)), Some(Outcome::Where(_))));
        }
        assert_eq!(backups(&mut k), [pair("/bk/plan [a f75e58da].bak", "disk0"), pair("/bk/plan [b f65e5747].bak", "diskB")]);
        assert_eq!(k.io().asked, [ASK_FOLDER, PICK]);
        assert_eq!(k.chosen(), Some(&Folder { name: "bk".into(), path: "/bk".into() }));
        assert_eq!(
            k.io().said,
            [
                "Backup written: /bk/plan [a f75e58da].bak (the drawing as it was before this save).",
                "Backup written: /bk/plan [b f65e5747].bak (the drawing as it was before this save)."
            ]
        );
        // a drawing with no path (a copy handed over): the plain name, the folder as the settings remember it
        let mut k = keeper(Mode::Folder, &[], &[]);
        k.set_chosen(Some(Folder { name: "bk".into(), path: "/bk".into() }));
        k.io().granted.push("/bk".into());
        let mut d = Doc::new();
        k.opened(&mut d, "Plan.DWG", b"opened", None);
        assert_eq!(save(&mut k, &mut d, "x", &down("plan.dwg"), None), Some(Outcome::Where("/bk/plan.bak".into())));
        assert_eq!(backups(&mut k), [pair("/bk/plan.bak", "opened")]);
        assert!(k.io().asked.is_empty());
    }

    /// The reference under node, the same steps: the file on disk is what is backed up when Save names its path; a
    /// save to another place starts afresh; the same place again is backed up.
    #[test]
    fn a_save_under_another_name_starts_afresh() {
        let mut k = keeper(Mode::Beside, &[(P, "changed on disk")], &[]);
        k.io().granted.push("/p/a".into());
        let mut d = Doc::new();
        k.opened(&mut d, "plan.dwg", b"opened", Some(P));
        assert_eq!(save(&mut k, &mut d, "first", &written("plan.dwg", P), Some(P)), Some(Outcome::Where("/p/a/plan.bak".into())));
        assert_eq!(backups(&mut k), [pair("/p/a/plan.bak", "changed on disk")]);
        k.io().granted.push("/p/c".into());
        k.io().said.clear();
        let other = "/p/c/copy.dwg";
        assert_eq!(save(&mut k, &mut d, "v2", &written("copy.dwg", other), Some(other)), Some(Outcome::None));
        assert!(k.io().said.is_empty() && backups(&mut k).len() == 1);
        k.io().files.insert(other.into(), b"v2".to_vec());
        assert_eq!(save(&mut k, &mut d, "v3", &written("copy.dwg", other), Some(other)), Some(Outcome::Where("/p/c/copy.bak".into())));
        assert_eq!(backups(&mut k), [pair("/p/a/plan.bak", "changed on disk"), pair("/p/c/copy.bak", "v2")]);
        // a new drawing saved for the first time: nothing on disk, nothing to back up
        let mut k = keeper(Mode::Beside, &[], &[]);
        assert_eq!(save(&mut k, &mut Doc::new(), "x", &written("new.dwg", "/p/n/new.dwg"), Some("/p/n/new.dwg")), Some(Outcome::None));
        assert!(k.io().said.is_empty());
    }

    /// The reference's test "off by default; switched on after the open; a save while off", with paths (run under
    /// node with the desktop bridge): off does nothing; after a save made with the setting off the older file is not
    /// passed off as the previous one; switched on after the open, the drawing is read from its file.
    #[test]
    fn off_by_default_and_switched_on_later() {
        let mut k = keeper(Mode::Off, &[(P, "opened")], &[]);
        k.io().granted.push("/p/a".into());
        let mut d = Doc::new();
        k.opened(&mut d, "plan.dwg", b"opened", Some(P));
        assert!(k.prepare(&mut d, Some(P)).is_none() && backups(&mut k).is_empty(), "off: nothing");
        k.set_mode(Mode::Beside);
        assert_eq!(save(&mut k, &mut d, "first", &down("plan.dwg"), None), Some(Outcome::None));
        assert!(backups(&mut k).is_empty());
        assert_eq!(save(&mut k, &mut d, "second", &down("plan.dwg"), None), Some(Outcome::Where("/p/a/plan.bak".into())));
        assert_eq!(backups(&mut k), [pair("/p/a/plan.bak", "first")], "the next save is backed up");

        let mut k = keeper(Mode::Off, &[(P, "opened")], &[]);
        k.io().granted.push("/p/a".into());
        let mut d = Doc::new();
        k.opened(&mut d, "plan.dwg", b"opened", Some(P));
        k.set_mode(Mode::Beside);
        assert_eq!(save(&mut k, &mut d, "x", &down("plan.dwg"), None), Some(Outcome::Where("/p/a/plan.bak".into())));
        assert_eq!(backups(&mut k), [pair("/p/a/plan.bak", "opened")], "switched on after the open: read from the file");

        // a host that cannot keep backups: the setting does nothing
        let mut k = keeper(Mode::Beside, &[(P, "opened")], &[]);
        k.io().can = false;
        assert!(!k.can() && k.prepare(&mut Doc::new(), Some(P)).is_none());
        assert_eq!(
            (Mode::of("beside"), Mode::of("folder"), Mode::of("off"), Mode::of("")),
            (Mode::Beside, Mode::Folder, Mode::Off, Mode::Off)
        );
    }

    /// The reference under node: "Not this time" and a folder window closed are said and the save stands; no place
    /// beside a drawing that has no path; another failure is said in its own words.
    #[test]
    fn a_backup_that_cannot_be_written_is_said() {
        let skipped = "No backup was written for this save.";
        let mut k = keeper(Mode::Beside, &[(P, "disk0")], &[]);
        k.io().go = false;
        let mut d = Doc::new();
        assert_eq!(save(&mut k, &mut d, "first", &written("plan.dwg", P), Some(P)), Some(Outcome::Skipped));
        assert_eq!((k.io().said.clone(), k.io().asked.clone()), (vec![skipped.to_string()], vec![ASK_BESIDE.to_string()]));
        k.io().go = true;
        k.io().asked.clear();
        assert_eq!(save(&mut k, &mut d, "second", &written("plan.dwg", P), Some(P)), Some(Outcome::Skipped));
        assert_eq!(k.io().asked, [ASK_BESIDE, PICK]);
        assert!(backups(&mut k).is_empty());

        let mut k = keeper(Mode::Folder, &[(P, "disk0")], &[]);
        k.io().go = false;
        let mut d = Doc::new();
        assert_eq!(save(&mut k, &mut d, "x", &written("plan.dwg", P), Some(P)), Some(Outcome::Skipped));
        assert_eq!((k.io().said.clone(), k.io().asked.clone()), (vec![skipped.to_string()], vec![ASK_FOLDER.to_string()]));
        k.io().go = true;
        k.io().asked.clear();
        assert_eq!(save(&mut k, &mut d, "x", &written("plan.dwg", P), Some(P)), Some(Outcome::Skipped));
        assert_eq!(k.io().asked, [ASK_FOLDER, PICK]);
        assert!(k.chosen().is_none());

        let why = "this drawing is not in a folder CadCraft was given, so there is no place beside it. Open it from its folder, or choose One folder for all in Settings.";
        let mut k = keeper(Mode::Beside, &[], &[]);
        let mut d = Doc::new();
        k.opened(&mut d, "plan.dwg", b"opened", None);
        assert_eq!(save(&mut k, &mut d, "x", &down("plan.dwg"), None), Some(Outcome::Why(why.into())));
        assert_eq!(k.io().said, [format!("The drawing was saved, but no backup was written: {why}")]);

        let mut k = keeper(Mode::Beside, &[(P, "disk0")], &[]);
        k.io().granted.push("/p/a".into());
        k.io().full = Some("/p/a/plan.bak".into());
        let mut d = Doc::new();
        assert_eq!(save(&mut k, &mut d, "x", &written("plan.dwg", P), Some(P)), Some(Outcome::Why("disk full".into())));
        assert_eq!(k.io().said, ["The drawing was saved, but no backup was written: disk full"]);
        // the save stands and is remembered all the same: the next one is backed up
        k.io().full = None;
        k.io().files.insert(P.into(), b"x".to_vec());
        assert_eq!(save(&mut k, &mut d, "y", &written("plan.dwg", P), Some(P)), Some(Outcome::Where("/p/a/plan.bak".into())));
        assert_eq!(backups(&mut k), [pair("/p/a/plan.bak", "x")]);
    }

    /// A Windows path keeps its backslashes (the reference under node: `C:\Jobs\A\plan.bak`).
    #[test]
    fn windows_paths() {
        let p = "C:\\Jobs\\A\\plan.dwg";
        let mut k = keeper(Mode::Beside, &[(p, "win0")], &[]);
        k.io().granted.push("C:\\Jobs\\A".into());
        assert_eq!(
            save(&mut k, &mut Doc::new(), "x", &written("plan.dwg", p), Some(p)),
            Some(Outcome::Where("C:\\Jobs\\A\\plan.bak".into()))
        );
        assert_eq!(k.io().said, ["Backup written: C:\\Jobs\\A\\plan.bak (the drawing as it was before this save)."]);
        assert_eq!(
            (dir_of_path("/a/b/c.dwg"), dir_of_path("a\\b/c.dwg"), dir_of_path("/c.dwg")),
            ("/a/b".to_string(), "a\\b".to_string(), String::new())
        );
        assert_eq!(
            (join_path("/a", "x"), join_path("C:\\a", "x"), join_path("C:\\a/b", "x")),
            ("/a/x".to_string(), "C:\\a\\x".to_string(), "C:\\a/b/x".to_string())
        );
        assert_eq!(
            (stem_of("plan.v2.dwg"), stem_of(""), stem_of("plan"), file_of_path("a/b\\c.dwg")),
            ("plan.v2", "Drawing1", "plan", "c.dwg")
        );
        assert_eq!(
            (base36(0.0), base36(35.0), base36(36.0), base36(1_796_947_200_000.0)),
            ("0".into(), "z".into(), "10".into(), "mxi7ytc0".to_string())
        );
    }
}

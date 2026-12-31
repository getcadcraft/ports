//! folder-scan.js (BimCraft 0.17.0): makes sense of a project folder the way a person would. Models (`.rvt/.rfa/.rte/.rft`) grouped with their
//! numbered backups ("Tower.0004.rvt" belongs to "Tower.rvt"), links resolved against the folder (by relative path, then by the tail of an
//! absolute path, then by file name; Revit library tables are labelled, not "missing"), drawings and IFC models, the model a person would
//! most likely open, Revit's own housekeeping folders and lock/temp leftovers.
//!
//! Files are JSON objects `{ "path": "a/b.rvt", "file": { "size": n, "lastModified": ms } }` (`path` relative to the picked folder with "/").
//! `scan_folder` is the JavaScript's `scanFolder` with the two file readers handed in as a [`Reader`] (header check and Revit read: the
//! JavaScript calls `checkCompoundFile` / `readRevit` on the `File`); the copies of a group are read in order, not three at a time, so the
//! progress events come in a fixed order. `fmt_day` writes the day in UTC (the JavaScript writes it in the computer's time zone).
//! Where the JavaScript throws (a file object without a text `path`, a reference that is `null`) the functions return `Err`.

use std::collections::HashMap;

use serde_json::{Map, Value as J, json};

use crate::js;
use crate::jsv::{self, jnum, jstr, sval};
use crate::rvt_reader::Words;

const MODEL_EXT: [&str; 4] = ["rvt", "rfa", "rte", "rft"];
const CAD_EXT: [&str; 3] = ["dwg", "dxf", "dgn"];
const LEFTOVER_EXT: [&str; 10] = ["dwl", "dwl2", "bak", "err", "log", "tmp", "sv$", "ac$", "lck", "slog"];

/// `HOUSEKEEPING_DIR.test(seg)`: `/(_backup|_log)$|^revit_temp$|^\.|^__macosx$/i`.
pub fn is_housekeeping_dir(seg: &str) -> bool {
    let s = js::lower(seg);
    s.ends_with("_backup") || s.ends_with("_log") || s == "revit_temp" || s.starts_with('.') || s == "__macosx"
}

/// `isBundleName(name)`: a project bundle is known by its name (`…ccbundle.zip` or `…ccbundle`).
pub fn is_bundle_name(name: &str) -> bool {
    let l = js::lower(name);
    l.ends_with(".ccbundle") || l.ends_with(".ccbundle.zip")
}

fn ext_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 => js::lower(&name[i + 1..]),
        _ => String::new(),
    }
}
fn dir_of(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}
fn base_of(path: &str) -> &str {
    path.rfind('/').map_or(path, |i| &path[i + 1..])
}

/// `normalizePath(p)`: "a/b/../c" → "a/c"; None when the path climbs above the picked folder.
pub fn normalize_path(p: &str) -> Option<String> {
    let mut out: Vec<&str> = Vec::new();
    let q = p.replace('\\', "/");
    for seg in q.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            out.pop()?;
            continue;
        }
        out.push(seg);
    }
    Some(out.join("/"))
}

/// `isHousekeepingPath(path)`.
pub fn is_housekeeping_path(path: &str) -> bool {
    dir_of(path).split('/').any(|seg| !seg.is_empty() && is_housekeeping_dir(seg))
}

fn path_of(f: &J) -> Result<&str, String> {
    match jsv::get(f, "path") {
        Some(J::String(s)) => Ok(s),
        _ => Err("Cannot read properties of undefined (reading 'toLowerCase')".into()),
    }
}
fn file_num(f: &J, k: &str) -> f64 {
    jsv::get_o(jsv::get(f, "file"), k).map_or(f64::NAN, |v| jsv::num(Some(v)))
}
fn or_zero(x: f64) -> f64 {
    if x.is_nan() { 0.0 } else { x }
}

/// The folder's files for link lookups (case-insensitive, like Windows).
#[derive(Clone, Debug, Default)]
pub struct Index {
    by_path: HashMap<String, J>,
    pub paths: Vec<String>,
    by_name: HashMap<String, Vec<J>>,
    pub names: Vec<String>,
}

impl Index {
    pub fn to_json(&self) -> J {
        let mut names = Map::new();
        for n in &self.names {
            names.insert(n.clone(), J::Array(self.by_name.get(n).cloned().unwrap_or_default()));
        }
        let mut paths = Map::new();
        for p in &self.paths {
            paths.insert(p.clone(), self.by_path.get(p).cloned().unwrap_or(J::Null));
        }
        json!({ "byPath": paths, "byName": names })
    }
}

/// `indexFiles(files)`.
pub fn index_files(files: &[J]) -> Result<Index, String> {
    let mut ix = Index::default();
    for f in files {
        let p = js::lower(path_of(f)?);
        if !ix.by_path.contains_key(&p) {
            ix.paths.push(p.clone());
        }
        ix.by_path.insert(p, f.clone());
        let n = js::lower(base_of(path_of(f)?));
        if !ix.by_name.contains_key(&n) {
            ix.names.push(n.clone());
        }
        ix.by_name.entry(n).or_default().push(f.clone());
    }
    Ok(ix)
}

/// What a link resolves to.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub status: &'static str,
    pub matched: Option<J>,
    pub how: &'static str,
}

fn text_field(r: &J, k: &str) -> Result<String, String> {
    match jsv::get(r, k) {
        None | Some(J::Null) => Ok(String::new()),
        Some(J::String(s)) => Ok(s.clone()),
        Some(v) if jsv::truthy(Some(v)) => Err("p.replace is not a function".into()),
        Some(_) => Ok(String::new()),
    }
}

fn is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    p.starts_with('/') || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'/')
}

/// `resolveLink(ref, modelDir, index)`: where a model's reference points inside the folder.
pub fn resolve_link(r: &J, model_dir: &str, index: &Index) -> Result<Resolved, String> {
    let path = text_field(r, "path")?;
    let absolute = text_field(r, "absolute")?;
    let raw = if !path.is_empty() { path.clone() } else { absolute.clone() };
    let raw = js::trim(&raw).to_string();
    let tries: Vec<String> = [&path, &absolute].iter().filter(|p| !p.is_empty()).map(|p| p.replace('\\', "/")).collect();
    for p in &tries {
        if !is_absolute(p) {
            let joined = normalize_path(&format!("{}{p}", if model_dir.is_empty() { String::new() } else { format!("{model_dir}/") }));
            if let Some(j) = joined.filter(|j| !j.is_empty()) {
                if let Some(hit) = index.by_path.get(&js::lower(&j)) {
                    return Ok(Resolved { status: "found", matched: Some(hit.clone()), how: "path" });
                }
            }
        }
        // Tail of the path: \\server\share\Project\Cad\X-Refs\a.dwg → X-Refs/a.dwg in a picked "Cad".
        let b = p.as_bytes();
        let mut q: &str = p;
        if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'/' {
            q = &p[3..];
        }
        let q = q.trim_start_matches('/');
        let segs = normalize_path(q).unwrap_or_default();
        let parts: Vec<&str> = segs.split('/').filter(|s| !s.is_empty()).collect();
        for k in 1..parts.len() {
            if let Some(hit) = index.by_path.get(&js::lower(&parts[k..].join("/"))) {
                return Ok(Resolved { status: "found", matched: Some(hit.clone()), how: "path" });
            }
        }
    }
    let name = js::lower(base_of(&raw.replace('\\', "/")));
    if !name.is_empty() {
        if let Some(same) = index.by_name.get(&name).filter(|s| !s.is_empty()) {
            let md = js::lower(model_dir);
            let mut near: Option<&J> = None;
            for f in same {
                if js::lower(dir_of(path_of(f)?)) == md {
                    near = Some(f);
                    break;
                }
            }
            let near = match near {
                Some(n) => n,
                None => {
                    let mut best = &same[0];
                    for f in same.iter().skip(1) {
                        if js::len16(path_of(f)?) < js::len16(path_of(best)?) {
                            best = f;
                        }
                    }
                    best
                }
            };
            return Ok(Resolved { status: "found_by_name", matched: Some(near.clone()), how: "name" });
        }
    }
    let ty = js::lower(&match jsv::get(r, "type") {
        Some(v) if jsv::truthy(Some(v)) => sval(Some(v)),
        _ => String::new(),
    });
    if ty.contains("keynote") || ty.contains("assembly code") {
        return Ok(Resolved { status: "library", matched: None, how: "" });
    }
    Ok(Resolved { status: "missing", matched: None, how: "" })
}

/// One copy of a model: the main file or a numbered backup, with what the health check said.
#[derive(Clone, Debug, PartialEq)]
pub struct Copy {
    pub entry: J,
    pub num: Option<String>,
    pub status: Option<String>,
    pub message: Option<String>,
    pub expected_at_least: Option<f64>,
    checked: bool,
}

impl Copy {
    fn new(entry: J, num: Option<String>) -> Copy {
        Copy { entry, num, status: None, message: None, expected_at_least: None, checked: false }
    }
    pub fn to_json(&self) -> J {
        let mut m = Map::new();
        m.insert("entry".into(), self.entry.clone());
        if let Some(n) = &self.num {
            m.insert("num".into(), jstr(n));
        }
        if let Some(s) = &self.status {
            m.insert("status".into(), jstr(s));
        }
        if self.checked {
            m.insert("message".into(), self.message.as_deref().map_or(J::Null, jstr));
            m.insert("expectedAtLeast".into(), self.expected_at_least.map_or(J::Null, jnum));
        }
        J::Object(m)
    }
}

/// A model and its numbered backups (`groupModels`), with what a scan and `pickFocus` add.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub key: String,
    pub dir: String,
    pub name: String,
    pub ext: String,
    pub main: Option<Copy>,
    pub backups: Vec<Copy>,
    /// the newest sound copy: 0 = the main file, 1.. = the backups in order (None: no sound copy, or not scanned)
    pub best: Option<usize>,
    /// `g.info`: None = never read; Some(None) = the read failed
    pub info: Option<Option<J>>,
    pub links: Option<Vec<J>>,
    pub linked_by: Option<Vec<String>>,
    pub roles: Option<Vec<&'static str>>,
    pub when: Option<f64>,
}

impl Group {
    fn copies(&self) -> Vec<&Copy> {
        self.main.iter().chain(self.backups.iter()).collect()
    }
    fn best_copy(&self) -> Option<&Copy> {
        let i = self.best?;
        self.copies().get(i).copied()
    }
    pub fn to_json(&self) -> J {
        let mut m = Map::new();
        m.insert("key".into(), jstr(&self.key));
        m.insert("dir".into(), jstr(&self.dir));
        m.insert("name".into(), jstr(&self.name));
        m.insert("ext".into(), jstr(&self.ext));
        m.insert("main".into(), self.main.as_ref().map_or(J::Null, Copy::to_json));
        m.insert("backups".into(), J::Array(self.backups.iter().map(Copy::to_json).collect()));
        if self.info.is_some() || self.links.is_some() {
            m.insert("best".into(), self.best_copy().map_or(J::Null, Copy::to_json));
        }
        if let Some(i) = &self.info {
            m.insert("info".into(), i.clone().unwrap_or(J::Null));
        }
        if let Some(l) = &self.links {
            m.insert("links".into(), J::Array(l.clone()));
        }
        if let Some(l) = &self.linked_by {
            m.insert("linkedBy".into(), J::Array(l.iter().map(|s| jstr(s)).collect()));
        }
        if let Some(r) = &self.roles {
            m.insert("roles".into(), J::Array(r.iter().map(|s| jstr(s)).collect()));
        }
        if let Some(w) = self.when {
            m.insert("when".into(), jnum(w));
        }
        J::Object(m)
    }
}

/// `groupModels(files)`: model files with their numbered backups.
pub fn group_models(files: &[J]) -> Result<Vec<Group>, String> {
    let mut groups: Vec<Group> = Vec::new();
    for f in files {
        let path = path_of(f)?;
        let ext = ext_of(path);
        if !MODEL_EXT.contains(&ext.as_str()) {
            continue;
        }
        let name = base_of(path);
        let stem = &name[..name.len().saturating_sub(ext.len() + 1)];
        // BACKUP_RE = /^(.*)\.(\d{4})$/: a dot and four digits at the end, the rest on one line
        let m: Option<(&str, &str)> = (stem.len() >= 5 && stem.is_char_boundary(stem.len() - 5))
            .then(|| (&stem[..stem.len() - 5], &stem[stem.len() - 5..]))
            .filter(|(b, t)| {
                t.starts_with('.') && t[1..].bytes().all(|c| c.is_ascii_digit()) && !b.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
            });
        let base = m.map_or(stem, |(b, _)| b);
        let dir = dir_of(path);
        let key = js::lower(&format!("{dir}/{base}.{ext}"));
        let at = match groups.iter().position(|g| g.key == key) {
            Some(i) => i,
            None => {
                groups.push(Group {
                    key,
                    dir: dir.to_string(),
                    name: format!("{base}.{ext}"),
                    ext: ext.clone(),
                    main: None,
                    backups: Vec::new(),
                    best: None,
                    info: None,
                    links: None,
                    linked_by: None,
                    roles: None,
                    when: None,
                });
                groups.len() - 1
            }
        };
        let g = &mut groups[at];
        match m {
            Some((_, t)) => g.backups.push(Copy::new(f.clone(), Some(t[1..].to_string()))),
            None => g.main = Some(Copy::new(f.clone(), None)),
        }
    }
    for g in &mut groups {
        // newest first: insertion sort on the number text (stable)
        let mut i = 1;
        while i < g.backups.len() {
            let mut j = i;
            while j > 0 && g.backups[j - 1].num < g.backups[j].num {
                g.backups.swap(j - 1, j);
                j -= 1;
            }
            i += 1;
        }
    }
    let mut i = 1;
    while i < groups.len() {
        let mut j = i;
        while j > 0 && group_after(&groups[j - 1], &groups[j]) {
            groups.swap(j - 1, j);
            j -= 1;
        }
        i += 1;
    }
    Ok(groups)
}

fn group_after(a: &Group, b: &Group) -> bool {
    let c = lc(&a.dir, &b.dir);
    let c = if c == std::cmp::Ordering::Equal { lc(&a.name, &b.name) } else { c };
    c == std::cmp::Ordering::Greater
}

/// `a.localeCompare(b)` (plain, digits one at a time).
fn lc(a: &str, b: &str) -> std::cmp::Ordering {
    if a == b { std::cmp::Ordering::Equal } else { cc_io_dwg::compile::collate_plain(a, b) }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// `fmtDay(ms)`: "Mar 4, 2025" (UTC).
pub fn fmt_day(ms: f64) -> String {
    if !ms.is_finite() || ms.abs() > 8.64e15 {
        return "Invalid Date".into();
    }
    let days = (ms / 86_400_000.0).floor() as i64;
    // civil date from days since 1970-01-01
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let mon = MONTHS.get(usize::try_from(m - 1).unwrap_or(0)).copied().unwrap_or("Jan");
    format!("{mon} {d}, {y}")
}

fn starter(stem: &str) -> bool {
    let s = js::lower(stem);
    ["blank", "template", "default", "untitled"].iter().any(|w| s.starts_with(w))
        || s.strip_prefix("project").is_some_and(|r| r.bytes().all(|c| c.is_ascii_digit()))
}

fn strip_ext(name: &str) -> &str {
    // name.replace(/\.[^.]+$/, '')
    match name.rfind('.') {
        Some(i) if i + 1 < name.len() => &name[..i],
        _ => name,
    }
}

/// What `pickFocus` gives: the group to start with (an index into the groups) and the reasons in words.
#[derive(Clone, Debug, PartialEq)]
pub struct Focus {
    pub group: usize,
    pub reasons: Vec<String>,
}

/// `pickFocus(groups)`: gives every model a role and picks the one to start with (see the JavaScript's description): readable project files
/// (`.rvt`/`.rte`), not linked, not starters; centrals and backup-only models count only if nothing better exists; newest saved work wins.
pub fn pick_focus(groups: &mut [Group], t: Words<'_>) -> Result<Option<Focus>, String> {
    let mut by_path: HashMap<String, usize> = HashMap::new();
    for (gi, g) in groups.iter().enumerate() {
        for c in g.copies() {
            by_path.insert(js::lower(path_of(&c.entry)?), gi);
        }
    }
    for g in groups.iter_mut() {
        g.linked_by = Some(Vec::new());
    }
    for gi in 0..groups.len() {
        let name = groups[gi].name.clone();
        let links = groups[gi].links.clone().unwrap_or_default();
        for l in &links {
            let target = match jsv::get(l, "match") {
                Some(mt) if jsv::truthy(Some(mt)) => by_path.get(&js::lower(path_of(mt)?)).copied(),
                _ => None,
            };
            if let Some(ti) = target {
                if ti != gi {
                    let tl = groups[ti].linked_by.get_or_insert_with(Vec::new);
                    if !tl.contains(&name) {
                        tl.push(name.clone());
                    }
                }
            }
        }
    }
    for g in groups.iter_mut() {
        let stem = strip_ext(&g.name).to_string();
        let ws = match &g.info {
            Some(Some(i)) => match jsv::get_o(jsv::get(i, "basic"), "worksharing") {
                Some(v) if jsv::truthy(Some(v)) => sval(Some(v)),
                _ => String::new(),
            },
            _ => String::new(),
        };
        let mut roles: Vec<&'static str> = Vec::new();
        if g.linked_by.as_ref().is_some_and(|l| !l.is_empty()) {
            roles.push("linked");
        }
        if starter(&stem) {
            roles.push("starter");
        }
        if js::lower(&stem).contains("central") || js::lower(&ws).contains("central") {
            roles.push("central");
        }
        if g.ext == "rfa" || g.ext == "rft" {
            roles.push("family");
        }
        if g.main.is_none() {
            roles.push("backups");
        }
        g.roles = Some(roles);
        g.when = Some(match g.best_copy() {
            Some(c) => or_zero(file_num(&c.entry, "lastModified")),
            None => 0.0,
        });
    }
    let has = |g: &Group, r: &str| g.roles.as_ref().is_some_and(|x| x.contains(&r));
    let project: Vec<usize> = (0..groups.len())
        .filter(|&i| {
            let g = &groups[i];
            g.best.is_some()
                && matches!(&g.info, Some(Some(i)) if jsv::truthy(Some(i)))
                && (g.ext == "rvt" || g.ext == "rte")
                && !has(g, "linked")
                && !has(g, "starter")
        })
        .collect();
    let tiers: [Vec<usize>; 3] = [
        project.iter().copied().filter(|&i| !has(&groups[i], "central") && !has(&groups[i], "backups")).collect(),
        project.iter().copied().filter(|&i| !has(&groups[i], "central")).collect(),
        project.clone(),
    ];
    let Some(pool) = tiers.into_iter().find(|t| !t.is_empty()) else {
        return Ok(None);
    };
    // the first of the pool after a stable sort: newest first, then the larger file
    let size_of = |i: usize| groups[i].best_copy().map_or(f64::NAN, |c| file_num(&c.entry, "size"));
    let when_of = |i: usize| groups[i].when.unwrap_or(0.0);
    let mut pick = pool[0];
    for &i in pool.iter().skip(1) {
        // the comparator `b.when - a.when || b.size - a.size` with a = i, b = pick: i comes first when it is negative
        let c = when_of(pick) - when_of(i);
        let v = if c != 0.0 && !c.is_nan() { c } else { size_of(pick) - size_of(i) };
        if v < 0.0 {
            pick = i;
        }
    }
    let mut reasons: Vec<String> = Vec::new();
    let pg = groups[pick].clone();
    let w = pg.when.unwrap_or(0.0);
    reasons.push(if w != 0.0 { t("folder.why.newest.date", &[("date", &fmt_day(w))]) } else { t("folder.why.newest", &[]) });
    if has(&pg, "backups") {
        reasons.push(t("folder.why.backups", &[]));
    }
    if pg.main.is_some() && pg.best != Some(0) {
        reasons.push(t("folder.why.damaged", &[]));
    }
    // A damaged "obvious" sibling with an older last good copy (e.g. "- 2014.rvt" beside "- 2014_KA.rvt").
    let pick_stem = js::lower(strip_ext(&pg.name));
    for (gi, g) in groups.iter().enumerate() {
        let Some(main) = &g.main else {
            continue;
        };
        if gi == pick || main.status.as_deref() == Some("ok") {
            continue;
        }
        let stem = js::lower(strip_ext(&g.name));
        if pick_stem.starts_with(&stem) || stem.starts_with(&pick_stem) {
            let gw = g.when.unwrap_or(0.0);
            reasons.push(if g.best.is_some() && gw != 0.0 {
                t("folder.why.sibling.date", &[("name", &g.name), ("date", &fmt_day(gw))])
            } else {
                t("folder.why.sibling", &[("name", &g.name)])
            });
        }
    }
    let background: Vec<&Group> = groups.iter().filter(|g| has(g, "linked")).collect();
    if !background.is_empty() {
        let n = background.len().to_string();
        let names = background.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(", ");
        reasons.push(t("folder.why.linked", &[("n", &n), ("names", &names)]));
    }
    if has(&pg, "central") {
        reasons.push(t("folder.why.central", &[]));
    }
    Ok(Some(Focus { group: pick, reasons }))
}

/// What the header check says of a file (`checkCompoundFile`); `Err(message)` is a check that threw.
#[derive(Clone, Debug, Default)]
pub struct Health {
    pub ok: bool,
    pub code: Option<String>,
    pub message: Option<String>,
    pub expected_at_least: Option<f64>,
}
/// A failed read of a model (`readRevit` throwing): its message and `code`.
#[derive(Clone, Debug, Default)]
pub struct ReadFailure {
    pub message: String,
    pub code: Option<String>,
}

/// The two file readers of a scan.
pub struct Reader<'a> {
    pub check: &'a dyn Fn(&J) -> Result<Health, String>,
    /// `readRevit(file, baseName)`: the model's read-out
    pub read: &'a dyn Fn(&J, &str) -> Result<J, ReadFailure>,
}

/// The result of `scanFolder`.
#[derive(Clone, Debug)]
pub struct Scan {
    pub name: String,
    pub index: Index,
    pub files: usize,
    pub total_size: f64,
    pub models: Vec<Group>,
    pub links: Vec<J>,
    pub cad: Vec<J>,
    pub ifc: Vec<J>,
    pub bundles: Vec<J>,
    pub housekeeping: Vec<(String, usize)>,
    pub leftovers: Vec<J>,
    pub other: Vec<J>,
    pub focus: Option<Focus>,
    pub problems: usize,
    /// `(label, total)` of the progress events, in order
    pub progress: Vec<(String, usize)>,
}

impl Scan {
    pub fn to_json(&self) -> J {
        json!({
            "name": self.name,
            "index": self.index.to_json(),
            "files": self.files,
            "totalSize": jnum(self.total_size),
            "models": self.models.iter().map(Group::to_json).collect::<Vec<_>>(),
            "links": self.links,
            "cad": self.cad,
            "ifc": self.ifc,
            "bundles": self.bundles,
            "housekeeping": self.housekeeping.iter().map(|(p, c)| json!({ "path": p, "count": c })).collect::<Vec<_>>(),
            "leftovers": self.leftovers,
            "other": self.other,
            "focus": self.focus.as_ref().map_or(J::Null, |f| json!({ "group": self.models.get(f.group).map_or(J::Null, Group::to_json), "reasons": f.reasons })),
            "problems": self.problems,
        })
    }
}

fn sort_by_path(v: &mut [J]) {
    let key = |j: &J| jsv::get(j, "path").map(|p| sval(Some(p))).unwrap_or_default();
    let mut i = 1;
    while i < v.len() {
        let mut j = i;
        while j > 0 && lc(&key(&v[j - 1]), &key(&v[j])) == std::cmp::Ordering::Greater {
            v.swap(j - 1, j);
            j -= 1;
        }
        i += 1;
    }
}

/// `scanFolder({ name, files, skipped }, …)`: the folder made sense of. `skipped` are the directories the picker did not enter.
pub fn scan_folder(name: &str, files: &[J], skipped: &[String], reader: &Reader<'_>, t: Words<'_>) -> Result<Scan, String> {
    let mut live: Vec<J> = Vec::new();
    let mut housekeeping: Vec<(String, usize)> = Vec::new();
    let (mut leftovers, mut cad, mut ifc, mut bundles, mut other) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for d in skipped {
        if !housekeeping.iter().any(|(p, _)| p == d) {
            housekeeping.push((d.clone(), 0));
        }
    }
    for f in files {
        let path = path_of(f)?;
        if is_housekeeping_path(path) {
            let segs: Vec<&str> = dir_of(path).split('/').collect();
            let at = segs.iter().position(|s| is_housekeeping_dir(s)).map_or(0, |i| i + 1);
            let hk = segs[..at].join("/");
            match housekeeping.iter_mut().find(|(p, _)| *p == hk) {
                Some(e) => e.1 += 1,
                None => housekeeping.push((hk, 1)),
            }
            continue;
        }
        live.push(f.clone());
        let ext = ext_of(path);
        if LEFTOVER_EXT.contains(&ext.as_str()) {
            leftovers.push(f.clone());
        } else if is_bundle_name(path) {
            bundles.push(f.clone());
        } else if CAD_EXT.contains(&ext.as_str()) {
            cad.push(f.clone());
        } else if ext == "ifc" {
            ifc.push(f.clone());
        } else if !MODEL_EXT.contains(&ext.as_str()) {
            other.push(f.clone());
        }
    }
    let mut groups = group_models(&live)?;
    let index = index_files(&live)?;
    let copies: usize = groups.iter().map(|g| usize::from(g.main.is_some()) + g.backups.len()).sum();
    let mut progress: Vec<(String, usize)> = Vec::new();
    for g in &mut groups {
        // Every copy: header-only health check.
        let mut all: Vec<Copy> = g.main.iter().cloned().chain(g.backups.iter().cloned()).collect();
        for c in &mut all {
            let h = (reader.check)(&c.entry).unwrap_or_else(|m| Health {
                ok: false,
                code: Some("error".into()),
                message: Some(m),
                expected_at_least: None,
            });
            c.status = Some(
                if h.ok {
                    "ok"
                } else if h.code.as_deref() == Some("truncated") {
                    "truncated"
                } else {
                    "error"
                }
                .to_string(),
            );
            c.message = Some(if h.ok { String::new() } else { h.message.unwrap_or_default() });
            c.expected_at_least = h.expected_at_least.filter(|x| *x != 0.0 && !x.is_nan());
            c.checked = true;
            progress.push((path_of(&c.entry)?.to_string(), copies));
        }
        // The card: the main file if it is sound, else the newest sound backup.
        g.best = all.iter().position(|c| c.status.as_deref() == Some("ok"));
        let has_main = g.main.is_some();
        if let Some(bi) = g.best {
            let base = base_of(path_of(&all[bi].entry)?).to_string();
            match (reader.read)(&all[bi].entry, &base) {
                Ok(info) => g.info = Some(Some(info)),
                Err(e) => {
                    all[bi].status = Some(if e.code.as_deref() == Some("truncated") { "truncated" } else { "error" }.to_string());
                    all[bi].message = Some(e.message);
                    g.info = Some(None);
                }
            }
        }
        let mut it = all.into_iter();
        g.main = if has_main { it.next() } else { None };
        g.backups = it.collect();
        let mut links: Vec<J> = Vec::new();
        if let Some(Some(info)) = &g.info {
            if let Some(J::Array(refs)) = jsv::get(info, "references") {
                for r in refs {
                    if r.is_null() {
                        return Err("Cannot read properties of null (reading 'path')".into());
                    }
                    if !(jsv::truthy(jsv::get(r, "path")) || jsv::truthy(jsv::get(r, "absolute"))) {
                        continue;
                    }
                    let res = resolve_link(r, &g.dir, &index)?;
                    let mut m: Map<String, J> = r.as_object().cloned().unwrap_or_default();
                    m.insert("status".into(), jstr(res.status));
                    m.insert("match".into(), res.matched.unwrap_or(J::Null));
                    m.insert("how".into(), jstr(res.how));
                    links.push(J::Object(m));
                }
            }
        }
        g.links = Some(links);
    }
    let focus = pick_focus(&mut groups, t)?;
    // Links across the folder, and which models use each drawing.
    let mut link_keys: Vec<String> = Vec::new();
    let mut link_map: HashMap<String, Map<String, J>> = HashMap::new();
    let mut used_by_keys: Vec<String> = Vec::new();
    let mut used_by: HashMap<String, Vec<String>> = HashMap::new();
    for g in &groups {
        for l in g.links.iter().flatten() {
            let rf = {
                let p = jsv::get(l, "path");
                let r = if jsv::truthy(p) { p } else { jsv::get(l, "absolute") };
                r.map_or_else(|| "undefined".to_string(), |v| sval(Some(v)))
            };
            let mt = jsv::get(l, "match").filter(|m| jsv::truthy(Some(m)));
            let k = match mt {
                Some(m) => format!("f:{}", js::lower(path_of(m)?)),
                None => format!("r:{}", js::lower(&rf)),
            };
            if !link_map.contains_key(&k) {
                link_keys.push(k.clone());
                let mut row = Map::new();
                row.insert("type".into(), jsv::get(l, "type").cloned().unwrap_or(J::Null));
                row.insert("ref".into(), jstr(&rf));
                row.insert("status".into(), jsv::get(l, "status").cloned().unwrap_or(J::Null));
                row.insert("match".into(), mt.cloned().unwrap_or(J::Null));
                row.insert("how".into(), jsv::get(l, "how").cloned().unwrap_or(J::Null));
                row.insert("usedBy".into(), J::Array(vec![]));
                link_map.insert(k.clone(), row);
            }
            if let Some(row) = link_map.get_mut(&k) {
                if let Some(J::Array(u)) = row.get_mut("usedBy") {
                    if !u.iter().any(|x| x.as_str() == Some(g.name.as_str())) {
                        u.push(jstr(&g.name));
                    }
                }
            }
            if let Some(m) = mt {
                let p = js::lower(path_of(m)?);
                if !used_by.contains_key(&p) {
                    used_by_keys.push(p.clone());
                }
                let e = used_by.entry(p).or_default();
                if !e.contains(&g.name) {
                    e.push(g.name.clone());
                }
            }
        }
    }
    let order = |s: &J| match s.as_str() {
        Some("missing") => 0,
        Some("found_by_name") => 1,
        Some("found") => 2,
        _ => 3,
    };
    let mut links: Vec<J> = link_keys.iter().filter_map(|k| link_map.remove(k)).map(J::Object).collect();
    let mut i = 1;
    while i < links.len() {
        let mut j = i;
        while j > 0 {
            let (a, b) = (&links[j - 1], &links[j]);
            let (oa, ob) = (order(&a["status"]), order(&b["status"]));
            let after = oa > ob
                || (oa == ob && lc(a["ref"].as_str().unwrap_or(""), b["ref"].as_str().unwrap_or("")) == std::cmp::Ordering::Greater);
            if !after {
                break;
            }
            links.swap(j - 1, j);
            j -= 1;
        }
        i += 1;
    }
    let total_size = files.iter().fold(0.0, |n, f| n + or_zero(file_num(f, "size")));
    let mut cad_out: Vec<J> = Vec::new();
    for f in &cad {
        let mut m: Map<String, J> = f.as_object().cloned().unwrap_or_default();
        let u = used_by.get(&js::lower(path_of(f)?)).cloned().unwrap_or_default();
        m.insert("usedBy".into(), J::Array(u.iter().map(|s| jstr(s)).collect()));
        cad_out.push(J::Object(m));
    }
    sort_by_path(&mut cad_out);
    sort_by_path(&mut ifc);
    sort_by_path(&mut bundles);
    let mut hk: Vec<(String, usize)> = housekeeping;
    let mut i = 1;
    while i < hk.len() {
        let mut j = i;
        while j > 0 && lc(&hk[j - 1].0, &hk[j].0) == std::cmp::Ordering::Greater {
            hk.swap(j - 1, j);
            j -= 1;
        }
        i += 1;
    }
    let problems = groups.iter().map(|g| g.copies().iter().filter(|c| c.status.as_deref() != Some("ok")).count()).sum();
    Ok(Scan {
        name: name.to_string(),
        index,
        files: files.len(),
        total_size,
        models: groups,
        links,
        cad: cad_out,
        ifc,
        bundles,
        housekeeping: hk,
        leftovers,
        other,
        focus,
        problems,
        progress,
    })
}

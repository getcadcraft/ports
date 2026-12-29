//! `kept-marks.js` — marks that no longer change, because a drawing that shows them was issued. No DOM.
//!
//! The model stores them: `state.keptMarks = [{ id, m, p, s, ids }]`
//!   `id`   `part:b1` | `asm:B1` | `foot:F1` (what the mark names, and the mark); `m` the mark; `p` the phase it was kept in;
//!   `s`    a fingerprint of the piece's form (marks.js), so the same piece gets the same mark wherever it stands;
//!   `ids`  the parts (an assembly's main parts, the footings) that had the mark.
//!
//! This is the logic of the module on plain inputs ([`KeptGroup`], [`KeptInput`], [`KeptSheet`]); `marks.rs` does not yet hand
//! it the forms of its pieces, so `mark_parts` does not take a kept list.

use crate::js::{locale_compare_num, num_to_string};
use crate::zip::crc32;
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

fn hex(s: &str) -> String {
    format!("{:08X}", crc32(s.as_bytes()))
}

/// `printOf(form)`: 16 hex digits for a form: short in the file, and two forms by chance alike are as good as impossible.
pub fn print_of(form: &str) -> String {
    let rev: String = form.chars().rev().collect();
    format!("{}{}", hex(form), hex(&format!("mark {rev}")))
}

/// `lettersOf(mark)`: the mark without its leading `12-` and its trailing number.
pub fn letters_of(mark: &str) -> String {
    let bytes = mark.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    if i > 0 && bytes.get(i) == Some(&b'-') {
        start = i + 1;
    }
    let rest = mark.get(start..).unwrap_or("");
    rest.trim_end_matches(|c: char| c.is_ascii_digit()).to_string()
}

/// One record of `state.keptMarks`.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub id: String,
    pub m: String,
    pub p: f64,
    pub s: String,
    pub ids: Vec<String>,
}

/// A group: a kind of piece that needs one mark.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptGroup {
    pub print: String,
    pub ids: Vec<String>,
    pub phase: f64,
    pub letters: String,
}

/// `claimKept` answer: (group index, mark) in the order they were given, and every kept mark of this kind.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Claimed {
    pub marks: Vec<(usize, String)>,
    pub taken: BTreeSet<String>,
}

/// `claimKept(groups, kept, kind, { phased })`:
/// 1. A group with the form a mark was kept for has that mark.
/// 2. A mark whose form is gone from the model stays with the parts that had it, when they were all changed: that is a revision of
///    the same drawing. When they became different pieces, the largest group keeps it.
///
/// Any other group takes a number nobody has: `taken` has every kept mark, also those of pieces that are gone.
pub fn claim_kept(groups: &[KeptGroup], kept: &[Kept], kind: &str, phased: bool) -> Claimed {
    let mut out = Claimed::default();
    let list: Vec<&Kept> = kept.iter().filter(|k| k.id == format!("{kind}:{}", k.m)).collect();
    out.taken = list.iter().map(|k| k.m.clone()).collect();
    if list.is_empty() {
        return out;
    }
    let mut of: HashMap<&str, usize> = HashMap::new();
    for (gi, g) in groups.iter().enumerate() {
        for id in &g.ids {
            of.insert(id.as_str(), gi);
        }
    }
    // group index → how many of the mark's parts it holds (insertion order kept, as a JS Map's)
    let shared = |k: &Kept| -> Vec<(usize, usize)> {
        let mut n: Vec<(usize, usize)> = Vec::new();
        for id in &k.ids {
            if let Some(&gi) = of.get(id.as_str())
                && groups.get(gi).is_some_and(|g| g.letters == letters_of(&k.m))
            {
                match n.iter_mut().find(|(g, _)| *g == gi) {
                    Some(e) => e.1 += 1,
                    None => n.push((gi, 1)),
                }
            }
        }
        n
    };
    let mut by: HashMap<&str, Vec<usize>> = HashMap::new();
    for (gi, g) in groups.iter().enumerate() {
        by.entry(g.print.as_str()).or_default().push(gi);
    }
    let mut left: Vec<(&Kept, Vec<(usize, usize)>)> = Vec::new();
    let mut marked: HashSet<usize> = HashSet::new();
    for k in &list {
        let n = shared(k);
        let count = |gi: usize| n.iter().find(|(g, _)| *g == gi).map_or(0, |e| e.1);
        let mut cands: Vec<usize> = by
            .get(k.s.as_str())
            .map(|v| v.as_slice())
            .unwrap_or(&[])
            .iter()
            .copied()
            .filter(|gi| {
                !marked.contains(gi)
                    && groups.get(*gi).is_some_and(|x| x.letters == letters_of(&k.m) && (!phased || x.phase == k.p || count(*gi) > 0))
            })
            .collect();
        // stable sort: most shared parts first, then the earlier phase
        cands.sort_by(|a, b| {
            count(*b).cmp(&count(*a)).then_with(|| {
                let (pa, pb) = (groups.get(*a).map_or(0.0, |g| g.phase), groups.get(*b).map_or(0.0, |g| g.phase));
                pa.partial_cmp(&pb).unwrap_or(std::cmp::Ordering::Equal)
            })
        });
        match cands.first() {
            Some(&gi) => {
                marked.insert(gi);
                out.marks.push((gi, k.m.clone()));
            }
            None => left.push((k, n)),
        }
    }
    let mut pairs: Vec<(usize, usize, usize)> = Vec::new(); // (left index, group, count)
    for (li, (_, n)) in left.iter().enumerate() {
        for (gi, c) in n {
            pairs.push((li, *gi, *c));
        }
    }
    pairs.sort_by(|a, b| {
        b.2.cmp(&a.2).then_with(|| {
            let (ma, mb) = (left.get(a.0).map_or("", |l| l.0.m.as_str()), left.get(b.0).map_or("", |l| l.0.m.as_str()));
            locale_compare_num(ma, mb).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
        })
    });
    let mut done: HashSet<usize> = HashSet::new();
    for (li, gi, _) in pairs {
        if !done.contains(&li)
            && !marked.contains(&gi)
            && let Some((k, _)) = left.get(li)
        {
            marked.insert(gi);
            out.marks.push((gi, k.m.clone()));
            done.insert(li);
        }
    }
    out
}

/// `footingForm(f)`: what makes two footings the same (`JSON.stringify([f.L, f.B, f.H, f.concrete, f.mat, f.starters])`).
pub fn footing_form(f: &Value) -> String {
    let pick = |k: &str| f.get(k).cloned().unwrap_or(Value::Null);
    let list = Value::Array(["L", "B", "H", "concrete", "mat", "starters"].iter().map(|k| pick(k)).collect());
    crate::js::stringify(&list)
}

/// What `keptFrom` reads of the marks: the part and assembly rows, the form of every piece (`parts:<mark>` / `asm:<mark>`), and the
/// mark of each footing, assembly and part id.
#[derive(Debug, Clone, Default)]
pub struct KeptInput {
    pub parts: Vec<KeptRow>,
    pub assemblies: Vec<KeptAsm>,
    /// `marks.forms`: key `part:<mark>` / `asm:<mark>` → form text
    pub forms: HashMap<String, String>,
    /// `marks.footingMark`: footing id → mark
    pub footing_mark: HashMap<String, String>,
    /// `marks.asmMark`: assembly id → mark
    pub asm_mark: HashMap<String, String>,
    /// `marks.asmOf`: part id → assembly id
    pub asm_of: HashMap<String, String>,
}
#[derive(Debug, Clone, Default)]
pub struct KeptRow {
    pub mark: String,
    pub phase: Option<f64>,
    pub ids: Vec<String>,
}
#[derive(Debug, Clone, Default)]
pub struct KeptAsm {
    pub mark: String,
    pub phase: Option<f64>,
    pub ids: Vec<String>,
    pub members: Vec<String>,
}
/// A footing for `keptFrom`: its id, phase and the record (for [`footing_form`]).
#[derive(Debug, Clone)]
pub struct KeptFooting {
    pub id: String,
    pub phase: Option<f64>,
    pub rec: Value,
}
/// A drawing sheet as `keptFrom` reads it: the keys of the parts it prints (`kind:id`) and the places of its field details.
#[derive(Debug, Clone, Default)]
pub struct KeptSheet {
    pub prints: Vec<String>,
    pub places: Vec<(String, String)>,
}

fn phase_of(p: Option<f64>) -> f64 {
    match p {
        Some(v) if v != 0.0 && !v.is_nan() => v,
        _ => 1.0,
    }
}

/// `keptFrom(marks, footings, sheets)`: the records for what these sheets show (`None` = the whole model).
pub fn kept_from(marks: &KeptInput, footings: &[KeptFooting], sheets: Option<&[KeptSheet]>) -> Vec<Kept> {
    let mut parts: Option<HashSet<String>> = None;
    let mut asm_set: HashSet<String> = HashSet::new();
    let mut feet: Option<HashSet<String>> = None;
    if let Some(sheets) = sheets {
        let by_mark: HashMap<&str, &KeptAsm> = marks.assemblies.iter().map(|a| (a.mark.as_str(), a)).collect();
        let mut f: HashSet<String> = HashSet::new();
        let mut p: HashSet<String> = HashSet::new();
        for sh in sheets {
            for key in &sh.prints {
                let id = key.split_once(':').map_or(key.as_str(), |x| x.1);
                if key.starts_with("footing:") {
                    if let Some(m) = marks.footing_mark.get(id) {
                        f.insert(m.clone());
                    }
                } else if let Some(m) = marks.asm_of.get(id).and_then(|a| marks.asm_mark.get(a)) {
                    asm_set.insert(m.clone());
                }
            }
            for (a, b) in &sh.places {
                for m in [a, b] {
                    if by_mark.contains_key(m.as_str()) {
                        asm_set.insert(m.clone());
                    }
                }
            }
        }
        for m in &asm_set {
            if let Some(a) = by_mark.get(m.as_str()) {
                p.extend(a.members.iter().cloned());
            }
        }
        parts = Some(p);
        feet = Some(f);
    }
    let form = |k: String| marks.forms.get(&k).cloned().unwrap_or_default();
    let rec = |kind: &str, m: &str, p: f64, form: &str, ids: &[String]| Kept {
        id: format!("{kind}:{m}"),
        m: m.to_string(),
        p,
        s: print_of(form),
        ids: ids.to_vec(),
    };
    let mut out = Vec::new();
    for r in &marks.parts {
        if parts.as_ref().is_none_or(|p| p.contains(&r.mark)) {
            out.push(rec("part", &r.mark, phase_of(r.phase), &form(format!("part:{}", r.mark)), &r.ids));
        }
    }
    for r in &marks.assemblies {
        if parts.is_none() || asm_set.contains(&r.mark) {
            out.push(rec("asm", &r.mark, phase_of(r.phase), &form(format!("asm:{}", r.mark)), &r.ids));
        }
    }
    let mut f: Vec<(String, Vec<&KeptFooting>)> = Vec::new();
    for x in footings {
        if let Some(m) = marks.footing_mark.get(&x.id)
            && feet.as_ref().is_none_or(|s| s.contains(m))
        {
            match f.iter_mut().find(|(k, _)| k == m) {
                Some(e) => e.1.push(x),
                None => f.push((m.clone(), vec![x])),
            }
        }
    }
    for (m, list) in &f {
        if let Some(first) = list.first() {
            let ids: Vec<String> = list.iter().map(|x| x.id.clone()).collect();
            out.push(rec("foot", m, phase_of(first.phase), &footing_form(&first.rec), &ids));
        }
    }
    out
}

fn str_of(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => num_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Bool(b)) => b.to_string(),
        Some(other) => crate::js::stringify(other),
    }
}

impl Kept {
    /// The record as `state.keptMarks` holds it: `{ id, m, p, s, ids }`.
    pub fn to_value(&self) -> Value {
        serde_json::json!({ "id": self.id, "m": self.m, "p": self.p, "s": self.s, "ids": self.ids })
    }
}

/// `cleanKept(x)`: a record from a file, or None.
pub fn clean_kept(x: &Value) -> Option<Kept> {
    let o: &Map<String, Value> = x.as_object()?;
    let m = str_of(o.get("m").filter(|v| crate::js::truthy(Some(*v))));
    let id = str_of(o.get("id").filter(|v| crate::js::truthy(Some(*v))));
    if !mark_ok(&m) || !["part:", "asm:", "foot:"].iter().any(|k| id == format!("{k}{m}")) {
        return None;
    }
    let s = str_of(o.get("s"));
    if s.len() != 16 || !s.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b)) {
        return None;
    }
    let p = match o.get("p") {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(t)) => crate::js::str_to_number(t),
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Null) => 0.0,
        // Number([5]) is 5: an array reads as its elements joined by commas
        Some(Value::Array(a)) => crate::js::str_to_number(&a.iter().map(|v| str_of(Some(v))).collect::<Vec<_>>().join(",")),
        _ => f64::NAN,
    };
    let ids = match o.get("ids") {
        Some(Value::Array(a)) => a
            .iter()
            .take(20000)
            .map(|v| str_of(Some(v)))
            .filter(|i| {
                (1..=80).contains(&i.chars().count()) && i.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-'))
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(Kept { id, m, p: if p.fract() == 0.0 && (1.0..=999.0).contains(&p) { p } else { 1.0 }, s, ids })
}

/// `/^(\d{1,3}-)?[A-Za-z]{1,3}\d{1,6}$/`.
fn mark_ok(m: &str) -> bool {
    let b = m.as_bytes();
    let mut i = 0usize;
    let d = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if (1..=3).contains(&d) && b.get(d) == Some(&b'-') {
        i = d + 1;
    }
    let l = b.get(i..).unwrap_or(&[]).iter().take_while(|c| c.is_ascii_alphabetic()).count();
    if !(1..=3).contains(&l) {
        return false;
    }
    i += l;
    let n = b.get(i..).unwrap_or(&[]);
    (1..=6).contains(&n.len()) && n.iter().all(u8::is_ascii_digit)
}

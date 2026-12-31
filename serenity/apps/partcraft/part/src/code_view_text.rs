//! code-view-text.js (0.17.0, 0.16 MW.936): the pure half of the Code view. The text is the part script with the person's own comments and
//! blank lines kept with the statement they precede: on the step (`feature.codeNote`) or, for a line that is not a step (part, param,
//! material …), in `part.codeNotes`. No DOM and no words.
//!
//! The part is a JSON value. Differences from the JS: a text's characters are `char`s (the JS counts UTF-16 units; `map_offset` counts units
//! as the JS does); `unquote` is `serde_json`'s string reader (a lone surrogate escape, which JSON.parse lets through, stays quoted);
//! `Number(x) || 1` of a value is `to_number`'s (numbers and strings; anything else reads as not a number).

use crate::js;
use crate::jv;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// `/\s/` of the JS.
fn ws(c: char) -> bool {
    js::is_ws(c)
}
fn trim_end(s: &str) -> &str {
    s.trim_end_matches(ws)
}

/// `splitComment(line)`: the part of a line before a comment (a # outside quotes, at the start or after a space) and the comment.
pub fn split_comment(line: &str) -> (String, String) {
    let cs: Vec<char> = line.chars().collect();
    let mut q = false;
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if q {
            if c == '\\' {
                i += 1;
            } else if c == '"' {
                q = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            q = true;
        } else if c == '#' && (i == 0 || ws(cs[i - 1])) {
            return (cs[..i].iter().collect(), cs[i..].iter().collect());
        }
        i += 1;
    }
    (line.to_string(), String::new())
}

/// `GENERATED`: `/^\s*#(@| text is not written here| linked patterns are not written here| The next steps were changed by hand)/`.
fn generated(s: &str) -> bool {
    let Some(rest) = s.trim_start_matches(ws).strip_prefix('#') else { return false };
    rest.starts_with('@')
        || rest.starts_with(" text is not written here")
        || rest.starts_with(" linked patterns are not written here")
        || rest.starts_with(" The next steps were changed by hand")
}
/// `LOOPS`: `/^\s*#@loops[ \t]/`.
fn loops(s: &str) -> bool {
    s.trim_start_matches(ws).strip_prefix("#@loops").is_some_and(|r| r.starts_with([' ', '\t']))
}
fn line_term(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `words(s)`: `s.trim().match(/"(?:\\.|[^"\\])*"?|[^\s]+/g) || []`.
pub fn words(s: &str) -> Vec<String> {
    let cs: Vec<char> = js::trim(s).chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if ws(c) {
            i += 1;
        } else if c == '"' {
            let st = i;
            i += 1;
            while i < cs.len() {
                if cs[i] == '\\' {
                    match cs.get(i + 1) {
                        Some(n) if !line_term(*n) => i += 2,
                        _ => break,
                    }
                } else if cs[i] != '"' {
                    i += 1;
                } else {
                    break;
                }
            }
            if cs.get(i) == Some(&'"') {
                i += 1;
            }
            out.push(cs[st..i].iter().collect());
        } else {
            let st = i;
            while i < cs.len() && !ws(cs[i]) {
                i += 1;
            }
            out.push(cs[st..i].iter().collect());
        }
    }
    out
}
/// `unquote(s)`.
fn unquote(s: &str) -> String {
    if !s.starts_with('"') {
        return s.to_string();
    }
    match serde_json::from_str::<Value>(s) {
        Ok(Value::String(x)) => x,
        _ => s.to_string(),
    }
}

/// `innerKey(body)`: what names a line inside a statement, so a note stays by it when its values change.
fn inner_key(body: &str) -> String {
    let w = words(body);
    let first = w.first().map_or("", String::as_str);
    if ["point", "line", "circle", "arc", "spline", "ellipse", "conic", "text", "pattern"].contains(&first) {
        return w.iter().take(2).cloned().collect::<Vec<_>>().join(" ");
    }
    if let Some(w1) = w.get(1) {
        if w1.starts_with(|c: char| c.is_ascii_alphabetic())
            && !first.is_empty()
            && first.chars().all(|c| c.is_ascii_lowercase())
            && w.len() >= 3
        {
            return w.iter().take(3).cloned().collect::<Vec<_>>().join(" ");
        }
    }
    first.to_string()
}

/// One line of a statement.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: String,
    pub text: String,
    pub comment: String,
    pub before: Vec<String>,
}
/// One statement of a script (a line at the left edge and the indented lines under it).
#[derive(Clone, Debug)]
pub struct Statement {
    pub kw: String,
    pub name: String,
    pub key: String,
    /// 1-based line of the head and of the last line.
    pub line: usize,
    pub end: usize,
    pub lead: Vec<String>,
    pub lead_line: usize,
    pub header: String,
    pub rows: Vec<Row>,
}
impl Statement {
    pub fn to_json(&self) -> Value {
        json!({
            "kw": self.kw, "name": self.name, "key": self.key, "line": self.line, "end": self.end, "lead": self.lead, "leadLine": self.lead_line,
            "header": self.header,
            "rows": self.rows.iter().map(|r| json!({"key": r.key, "text": r.text, "comment": r.comment, "before": r.before})).collect::<Vec<_>>(),
        })
    }
}
/// The answer of `statements`.
#[derive(Clone, Debug, Default)]
pub struct Statements {
    pub list: Vec<Statement>,
    pub tail: Vec<String>,
    pub raw: Vec<String>,
}

fn counted(map: &mut HashMap<String, usize>, k: &str) -> String {
    let n = map.get(k).copied().unwrap_or(0);
    map.insert(k.to_string(), n + 1);
    if n > 0 { format!("{k}#{}", n + 1) } else { k.to_string() }
}

/// `statements(text)`: the script cut into statements, each with the comments that belong to it.
pub fn statements(text: &str) -> Statements {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut raw: Vec<String> = Vec::new();
    let mut cur_line = String::new();
    let mut it = t.chars().peekable();
    loop {
        match it.next() {
            None => {
                raw.push(std::mem::take(&mut cur_line));
                break;
            }
            Some('\n') => raw.push(std::mem::take(&mut cur_line)),
            Some('\r') => {
                if it.peek() == Some(&'\n') {
                    it.next();
                }
                raw.push(std::mem::take(&mut cur_line));
            }
            Some(c) => cur_line.push(c),
        }
    }
    if raw.last().is_some_and(String::is_empty) {
        raw.pop();
    }
    let mut out = Statements { raw: raw.clone(), ..Default::default() };
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut keys: Vec<HashMap<String, usize>> = Vec::new();
    let mut pending: Vec<(usize, String)> = Vec::new();
    for (i, line) in raw.iter().enumerate() {
        let (code, comment) = split_comment(line);
        if js::trim(&code).is_empty() {
            if !generated(line) {
                pending.push((i + 1, trim_end(line).to_string()));
            } else if !out.list.is_empty() && line.starts_with(ws) {
                if let Some(c) = out.list.last_mut() {
                    c.end = i + 1;
                }
            }
            continue;
        }
        if !code.starts_with(ws) {
            let w = words(&code);
            let head = w.iter().take(2).cloned().collect::<Vec<_>>().join(" ");
            let kw = w.first().cloned().unwrap_or_default();
            let key = counted(&mut seen, if kw == "pcscript" || kw == "part" { &kw } else { &head });
            let header = trim_end(line).to_string();
            out.list.push(Statement {
                name: unquote(w.get(1).map_or("", String::as_str)),
                key,
                line: i + 1,
                end: i + 1,
                lead: pending.iter().map(|p| p.1.clone()).collect(),
                lead_line: pending.first().map_or(i + 1, |p| p.0),
                header: header.clone(),
                rows: vec![Row { key: String::new(), text: header, comment: js::trim(&comment).to_string(), before: Vec::new() }],
                kw,
            });
            keys.push(HashMap::new());
            pending.clear();
            continue;
        }
        let (Some(cur), Some(ks)) = (out.list.last_mut(), keys.last_mut()) else { continue };
        cur.rows.push(Row {
            key: counted(ks, &inner_key(&code)),
            text: trim_end(line).to_string(),
            comment: js::trim(&comment).to_string(),
            before: pending.iter().map(|p| p.1.clone()).collect(),
        });
        cur.end = i + 1;
        pending.clear();
    }
    out.tail = pending.into_iter().map(|p| p.1).collect();
    out
}
impl Statements {
    pub fn to_json(&self) -> Value {
        json!({"list": self.list.iter().map(Statement::to_json).collect::<Vec<_>>(), "tail": self.tail, "raw": self.raw})
    }
}

/// The note of a statement: what the person's text has that the generated one does not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub lead: Option<Vec<String>>,
    pub inner: Vec<(String, Vec<String>)>,
    pub trail: Vec<(String, String)>,
}
impl Note {
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        if let Some(l) = &self.lead {
            o.insert("lead".into(), json!(l));
        }
        if !self.inner.is_empty() {
            o.insert("in".into(), json!(self.inner.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()));
        }
        if !self.trail.is_empty() {
            o.insert("trail".into(), json!(self.trail.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()));
        }
        Value::Object(o)
    }
}
/// `noteOf(user, gn)`: null (None) when nothing.
pub fn note_of(user: &Statement, gn: Option<&Statement>) -> Option<Note> {
    let mut note = Note::default();
    let blank = vec![String::new()];
    if user.lead != gn.map_or(&blank, |g| &g.lead).clone() {
        note.lead = Some(user.lead.clone());
    }
    let gen_row: HashMap<&str, &Row> = gn.map(|g| g.rows.iter().map(|r| (r.key.as_str(), r)).collect()).unwrap_or_default();
    for r in &user.rows {
        let any = r.before.iter().any(|x| !js::trim(x).is_empty());
        let before: Vec<String> = r.before.iter().filter(|l| !js::trim(l).is_empty() || any).cloned().collect();
        if !before.is_empty() {
            note.inner.push((r.key.clone(), before));
        }
        if !r.comment.is_empty()
            && !generated(&r.comment)
            && Some(r.comment.as_str()) != gen_row.get(r.key.as_str()).map(|g| g.comment.as_str())
        {
            note.trail.push((r.key.clone(), r.comment.clone()));
        }
    }
    (note.lead.is_some() || !note.inner.is_empty() || !note.trail.is_empty()).then_some(note)
}

/// `stepFinder(part)`: the live steps by type and name, each taken once, in order (indices into `part.features`).
fn step_finder(part: &Value) -> impl FnMut(&Statement) -> Option<usize> + use<> {
    let mut left: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, f) in jv::arr(part.get("features")).iter().enumerate() {
        left.entry(format!("{}\n{}", js::string_of(f.get("type")), js::string_of(f.get("name")))).or_default().push(i);
    }
    move |st: &Statement| {
        let v = left.get_mut(&format!("{}\n{}", st.kw, st.name))?;
        if v.is_empty() { None } else { Some(v.remove(0)) }
    }
}

fn note_json(n: &Note) -> Value {
    n.to_json()
}

/// `takeNotes(userText, canonical, part)`: read the comments of `user_text` into the part (steps and `codeNotes`).
pub fn take_notes(user_text: &str, canonical: &str, part: &mut Value) {
    let user = statements(user_text);
    let gen_all = statements(canonical);
    let gn: HashMap<&str, &Statement> = gen_all.list.iter().map(|s| (s.key.as_str(), s)).collect();
    let mut find = step_finder(part);
    let mut other = Map::new();
    if let Some(Value::Array(fs)) = part.get_mut("features") {
        for f in fs.iter_mut() {
            jv::del(f, "codeNote");
        }
    }
    let mut set: Vec<(usize, Value)> = Vec::new();
    for st in &user.list {
        let f = find(st);
        let Some(note) = note_of(st, gn.get(st.key.as_str()).copied()) else { continue };
        match f {
            Some(i) => set.push((i, note_json(&note))),
            None => {
                other.insert(st.key.clone(), note_json(&note));
            }
        }
    }
    if let Some(Value::Array(fs)) = part.get_mut("features") {
        for (i, n) in set {
            if let Some(f) = fs.get_mut(i) {
                jv::set(f, "codeNote", n);
            }
        }
    }
    if !user.tail.is_empty() {
        other.insert("\nend".into(), json!({"lead": user.tail}));
    }
    if other.is_empty() {
        jv::del(part, "codeNotes");
    } else {
        jv::set(part, "codeNotes", Value::Object(other));
    }
}

/// `new Map(pairs)`: pairs in order, a later pair with the same key replaces the value in the first's place.
fn pairs_map(v: Option<&Value>) -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = Vec::new();
    for p in jv::arr(v) {
        let k = js::string_of(jv::arr(Some(p)).first());
        let val = jv::arr(Some(p)).get(1).cloned().unwrap_or(Value::Null);
        match out.iter_mut().find(|(x, _)| *x == k) {
            Some(e) => e.1 = val,
            None => out.push((k, val)),
        }
    }
    out
}
fn lines_of(v: &Value) -> Vec<String> {
    jv::arr(Some(v)).iter().map(|x| js::string_of(Some(x))).collect()
}

/// `compose(canonical, part)`: the generated script with the part's kept comments put back.
pub fn compose(canonical: &str, part: &Value) -> String {
    let gn = statements(canonical);
    let mut find = step_finder(part);
    let features = jv::arr(part.get("features"));
    let empty = json!({});
    let other = part.get("codeNotes").filter(|o| jv::truthy(Some(o))).unwrap_or(&empty);
    let mut out: Vec<String> = Vec::new();
    for st in &gn.list {
        let f = find(st);
        let note: Value = match f {
            Some(i) => features.get(i).and_then(|f| f.get("codeNote")).cloned(),
            None => None,
        }
        .or_else(|| if f.is_none() { other.get(st.key.as_str()).cloned() } else { None })
        .filter(|n| jv::truthy(Some(n)))
        .unwrap_or_else(|| json!({}));
        let mut inner = pairs_map(note.get("in"));
        let trail = pairs_map(note.get("trail"));
        match note.get("lead").filter(|l| jv::truthy(Some(l))) {
            Some(l) => out.extend(lines_of(l)),
            None => out.extend(st.lead.iter().cloned()),
        }
        for row in &st.rows {
            if !row.key.is_empty() {
                match inner.iter().find(|(k, _)| *k == row.key) {
                    Some((_, v)) => out.extend(lines_of(v)),
                    None => out.extend(row.before.iter().cloned()),
                }
            }
            inner.retain(|(k, _)| *k != row.key);
            let add = trail.iter().find(|(k, _)| *k == row.key).map(|(_, v)| v);
            match add {
                Some(a) if jv::truthy(Some(a)) && row.comment.is_empty() => out.push(format!("{}   {}", row.text, js::string_of(Some(a)))),
                _ => out.push(row.text.clone()),
            }
        }
        // the writer's own "#@…" lines were not kept as rows: put them back after the statement
        out.extend(gn.raw.iter().skip(st.line).take(st.end.saturating_sub(st.line)).filter(|l| generated(l)).cloned());
        for (k, lines) in &inner {
            if !k.is_empty() {
                out.extend(lines_of(lines).into_iter().filter(|l| !js::trim(l).is_empty()));
            }
        }
    }
    match other.get("\nend").and_then(|e| e.get("lead")).filter(|l| jv::truthy(Some(l))) {
        Some(l) => out.extend(lines_of(l)),
        None => out.extend(gn.tail.iter().cloned()),
    }
    let mut s = out.into_iter().filter(|l| !loops(l)).collect::<Vec<_>>().join("\n");
    s.push('\n');
    s
}

/// What `withLoops` answers: the text, and `back(line)`.
#[derive(Clone, Debug)]
pub struct WithLoops {
    pub text: String,
    origin: Option<Vec<usize>>,
}
impl WithLoops {
    /// `back(n)`: the line of the typed text a line of the made one came from.
    pub fn back(&self, n: usize) -> usize {
        match &self.origin {
            None => n,
            Some(o) => n.checked_sub(1).and_then(|i| o.get(i)).copied().unwrap_or(n),
        }
    }
}
/// `/^\s*#@loops[ \t]+(\S+)/`: the id.
fn loops_id(l: &str) -> Option<String> {
    let r = l.trim_start_matches(ws).strip_prefix("#@loops")?;
    let r = r.strip_prefix([' ', '\t'])?.trim_start_matches([' ', '\t']);
    let id: String = r.chars().take_while(|c| !ws(*c)).collect();
    (!id.is_empty()).then_some(id)
}
/// `/^\s+text[ \t]+(\S+)/`: the id.
fn text_id(l: &str) -> Option<String> {
    let t = l.trim_start_matches(ws);
    if t.len() == l.len() {
        return None;
    }
    let r = t.strip_prefix("text")?.strip_prefix([' ', '\t'])?.trim_start_matches([' ', '\t']);
    let id: String = r.chars().take_while(|c| !ws(*c)).collect();
    (!id.is_empty()).then_some(id)
}
/// `withLoops(text, canonical)`: the text with the `#@loops` data lines of each `text` line put back after it.
pub fn with_loops(text: &str, canonical: &str) -> WithLoops {
    let gn = statements(canonical);
    let user = statements(text);
    let mut data: HashMap<String, Vec<(String, Vec<String>)>> = HashMap::new();
    let mut any = false;
    for st in &gn.list {
        for l in gn.raw.iter().skip(st.line).take(st.end.saturating_sub(st.line)) {
            if let Some(id) = loops_id(l) {
                any = true;
                let by = data.entry(st.key.clone()).or_default();
                match by.iter_mut().find(|(k, _)| *k == id) {
                    Some((_, v)) => v.push(l.clone()),
                    None => by.push((id, vec![l.clone()])),
                }
            }
        }
    }
    if !any {
        return WithLoops { text: text.to_string(), origin: None };
    }
    let (mut out, mut origin): (Vec<String>, Vec<usize>) = (Vec::new(), Vec::new());
    for (i, l) in user.raw.iter().enumerate() {
        if loops(l) {
            continue;
        }
        out.push(l.clone());
        origin.push(i + 1);
        let Some(id) = text_id(l) else { continue };
        let n = i + 1;
        let Some(st) = user.list.iter().find(|s| n >= s.line && n <= s.end) else { continue };
        if let Some(lines) = data.get(&st.key).and_then(|m| m.iter().find(|(k, _)| *k == id)).map(|(_, v)| v) {
            for x in lines {
                out.push(x.clone());
                origin.push(i + 1);
            }
        }
    }
    let mut s = out.join("\n");
    if text.ends_with('\n') {
        s.push('\n');
    }
    WithLoops { text: s, origin: Some(origin) }
}

/// `Number(v)` as far as the callers need it (NaN when it is not one of a number or a string).
fn to_number(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => js::str_num(s),
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        _ => f64::NAN,
    }
}
/// `Number(x) || 1`.
fn num_or_1(v: Option<&Value>) -> f64 {
    let n = to_number(v);
    if n == 0.0 || n.is_nan() { 1.0 } else { n }
}

/// `idHints(text, part, types)`: the live ids for the steps a text names, so a text edit keeps them: (line, id) in order. `is_head(kw)` is
/// `!!types[kw]`.
pub fn id_hints(text: &str, part: &Value, is_head: &dyn Fn(&str) -> bool) -> Vec<(usize, String)> {
    let all = statements(text);
    let list: Vec<&Statement> = all.list.iter().filter(|s| is_head(&s.kw)).collect();
    let live = jv::arr(part.get("features"));
    let mut find = step_finder(part);
    let mut hit: HashMap<usize, String> = HashMap::new();
    for (k, st) in list.iter().enumerate() {
        if let Some(i) = find(st) {
            hit.insert(k, js::string_of(live.get(i).and_then(|f| f.get("id"))));
        }
    }
    let used: HashSet<String> = hit.values().cloned().collect();
    let free_live: Vec<&Value> = live.iter().filter(|f| !used.contains(&js::string_of(f.get("id")))).collect();
    let free_text: Vec<usize> = (0..list.len()).filter(|k| !hit.contains_key(k)).collect();
    for &k in &free_text {
        let kw = &list[k].kw;
        let c: Vec<&&Value> = free_live.iter().filter(|f| js::string_of(f.get("type")) == *kw).collect();
        if c.len() == 1 && free_text.iter().filter(|j| list[**j].kw == *kw).count() == 1 {
            hit.insert(k, js::string_of(c[0].get("id")));
        }
    }
    let mut next = num_or_1(part.get("seq"));
    for f in live {
        let id = js::string_of(f.get("id"));
        let tail: String = id.chars().skip(1).collect();
        let n = js::str_num(&tail) + 1.0;
        if n.is_finite() && n > next {
            next = n;
        }
    }
    let mut out = Vec::new();
    for (k, st) in list.iter().enumerate() {
        match hit.get(&k) {
            Some(id) => out.push((st.line, id.clone())),
            None => {
                out.push((st.line, format!("f{}", js::num_str(next))));
                next += 1.0;
            }
        }
    }
    out
}

/// `stable(v)`: `JSON.stringify` with the keys of every object sorted.
pub fn stable(v: &Value) -> String {
    match v {
        Value::Array(a) => format!("[{}]", a.iter().map(stable).collect::<Vec<_>>().join(",")),
        Value::Object(o) => {
            let mut ks: Vec<&String> = o.keys().collect();
            ks.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            format!(
                "{{{}}}",
                ks.iter().map(|k| format!("{}:{}", Value::String((*k).clone()), stable(&o[*k]))).collect::<Vec<_>>().join(",")
            )
        }
        Value::Number(n) => js::num_str(n.as_f64().unwrap_or(f64::NAN)),
        other => other.to_string(),
    }
}
/// `eq(a, b)`: undefined (None) is equal only to undefined.
fn eq(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => stable(x) == stable(y),
        _ => false,
    }
}
/// `overlay(live, before, after, skip)`: `live` with the keys that differ between `before` and `after` taken from `after`.
fn overlay(live: &Value, before: &Value, after: &Value, skip: &[&str]) -> Value {
    let mut out = live.clone();
    let mut keys: Vec<String> = Vec::new();
    for o in [before, after] {
        if let Some(m) = o.as_object() {
            for k in m.keys() {
                if !keys.contains(k) {
                    keys.push(k.clone());
                }
            }
        }
    }
    for k in keys {
        if skip.contains(&k.as_str()) || eq(before.get(&k), after.get(&k)) {
            continue;
        }
        match after.get(&k) {
            None => jv::del(&mut out, &k),
            Some(v) => jv::set(&mut out, &k, v.clone()),
        }
    }
    out
}
fn by_id(v: Option<&Value>) -> HashMap<String, &Value> {
    jv::arr(v).iter().map(|f| (js::string_of(f.get("id")), f)).collect()
}

/// `mergeText(live, before, after)`: the live part with only what the text changed.
pub fn merge_text(live: &Value, before: &Value, after: &Value) -> Value {
    let mut out = overlay(live, before, after, &["features", "params", "seq", "format", "version", "codeNotes"]);
    let (live_by, was_by) = (by_id(live.get("features")), by_id(before.get("features")));
    let feats: Vec<Value> = jv::arr(after.get("features"))
        .iter()
        .map(|f| {
            let id = js::string_of(f.get("id"));
            match (live_by.get(&id), was_by.get(&id)) {
                (Some(l), Some(w)) if jv::strict_eq(l.get("type"), f.get("type")) => overlay(l, w, f, &[]),
                _ => f.clone(),
            }
        })
        .collect();
    jv::set(&mut out, "features", Value::Array(feats));
    if !eq(before.get("params"), after.get("params")) && jv::truthy(after.get("params")) {
        let ap = after.get("params").cloned().unwrap_or(Value::Null);
        let name = |v: &Value| js::string_of(v.get("name"));
        let lv: HashMap<String, &Value> = jv::arr(live.get("params").and_then(|p| p.get("vars"))).iter().map(|v| (name(v), v)).collect();
        let bv: HashMap<String, &Value> = jv::arr(before.get("params").and_then(|p| p.get("vars"))).iter().map(|v| (name(v), v)).collect();
        let empty = json!({});
        let mut params = overlay(
            live.get("params").filter(|p| jv::truthy(Some(p))).unwrap_or(&empty),
            before.get("params").filter(|p| jv::truthy(Some(p))).unwrap_or(&empty),
            &ap,
            &["vars"],
        );
        let vars: Vec<Value> = jv::arr(ap.get("vars"))
            .iter()
            .map(|v| match (lv.get(&name(v)), bv.get(&name(v))) {
                (Some(l), Some(b)) => overlay(l, b, v, &[]),
                _ => v.clone(),
            })
            .collect();
        jv::set(&mut params, "vars", Value::Array(vars));
        jv::set(&mut out, "params", params);
    }
    let seq = js::max(num_or_1(live.get("seq")), num_or_1(after.get("seq")));
    jv::set(&mut out, "seq", jv::num(seq));
    out
}

/// `modelOf(part)`: the model in a part, without the kept comments.
pub fn model_of(part: &Value) -> String {
    let mut p = part.clone();
    jv::del(&mut p, "codeNotes");
    jv::del(&mut p, "seq");
    let fs: Vec<Value> = jv::arr(part.get("features"))
        .iter()
        .map(|f| {
            let mut g = f.clone();
            jv::del(&mut g, "codeNote");
            g
        })
        .collect();
    jv::set(&mut p, "features", Value::Array(fs));
    stable(&p)
}

/// A changed run of `diff_lines` (line indices, ends excluded).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub a0: usize,
    pub a1: usize,
    pub b0: usize,
    pub b1: usize,
}
/// `diffLines(a, b)`: line diff → changed runs.
pub fn diff_lines(a: &str, b: &str) -> Vec<Run> {
    let x: Vec<&str> = a.split('\n').collect();
    let y: Vec<&str> = b.split('\n').collect();
    let mut p = 0;
    while p < x.len() && p < y.len() && x[p] == y[p] {
        p += 1;
    }
    let mut s = 0;
    while s < x.len() - p && s < y.len() - p && x[x.len() - 1 - s] == y[y.len() - 1 - s] {
        s += 1;
    }
    let (n, m) = (x.len() - p - s, y.len() - p - s);
    if n == 0 && m == 0 {
        return Vec::new();
    }
    if (n as f64) * (m as f64) > 4e6 {
        return vec![Run { a0: p, a1: p + n, b0: p, b1: p + m }];
    }
    let w = m + 1;
    let mut l = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            l[i * w + j] = if x[p + i] == y[p + j] { l[(i + 1) * w + j + 1] + 1 } else { l[(i + 1) * w + j].max(l[i * w + j + 1]) };
        }
    }
    let mut runs: Vec<Run> = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    let mut open = false;
    while i < n || j < m {
        if i < n && j < m && x[p + i] == y[p + j] {
            open = false;
            i += 1;
            j += 1;
            continue;
        }
        if !open {
            runs.push(Run { a0: p + i, a1: p + i, b0: p + j, b1: p + j });
            open = true;
        }
        let Some(run) = runs.last_mut() else { break };
        if j >= m || (i < n && l[(i + 1) * w + j] >= l[i * w + j + 1]) {
            i += 1;
            run.a1 = p + i;
        } else {
            j += 1;
            run.b1 = p + j;
        }
    }
    runs
}

/// `mapOffset(a, b, pos)`: where the character position `pos` (UTF-16 units) of text a is in text b: the same line and column where the line stays.
pub fn map_offset(a: &str, b: &str, pos: usize) -> usize {
    let a16: Vec<u16> = a.encode_utf16().collect();
    let head = a16.get(..pos.min(a16.len())).unwrap_or(&[]);
    let mut line = i64::try_from(head.iter().filter(|c| **c == 10).count()).unwrap_or(0);
    let col = head.len() - head.iter().rposition(|c| *c == 10).map_or(0, |i| i + 1);
    let mut delta = 0i64;
    let to_i = |u: usize| i64::try_from(u).unwrap_or(0);
    for r in diff_lines(a, b) {
        if line < to_i(r.a0) {
            break;
        }
        if line < to_i(r.a1) {
            let k = (line - to_i(r.a0)).min((to_i(r.b1) - to_i(r.b0) - 1).max(0));
            line = to_i(r.b0) + k - delta;
            break;
        }
        delta += (to_i(r.b1) - to_i(r.b0)) - (to_i(r.a1) - to_i(r.a0));
    }
    let y: Vec<&str> = b.split('\n').collect();
    let to = usize::try_from((line + delta).min(to_i(y.len()) - 1).max(0)).unwrap_or(0);
    let at: usize = y.iter().take(to).map(|l| js::len16(l) + 1).sum();
    at + col.min(y.get(to).map_or(0, |l| js::len16(l)))
}

/// `changedLines(a, b)`: the 1-based lines of b that are new or changed against a (blank lines left out).
pub fn changed_lines(a: &str, b: &str) -> Vec<usize> {
    let y: Vec<&str> = b.split('\n').collect();
    let mut out = Vec::new();
    for r in diff_lines(a, b) {
        for i in r.b0..r.b1 {
            if y.get(i).is_some_and(|l| !js::trim(l).is_empty()) {
                out.push(i + 1);
            }
        }
    }
    out
}

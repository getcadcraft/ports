//! params-uses.js (0.17.0): where each parameter is used, 0.17 form. The 0.14 reader in `params_uses.rs` keeps five lists; this one has all
//! thirteen: `direct`, `via`, `vars`, `configs`, `scripts`, `when` (Build when), `values` (a cell of Sizes per copy), `texts`, `rules`,
//! `drawing`, `props`, `pictures`, `studies`, with `paramSources` / `sourceText` / `sourceTitle` and the renamers `renameElsewhere`.
//! `scriptParams` and `Uses::count` of the 0.14 file are reused unchanged for the part they share.
//!
//! Differences from the JS: a `lookup(...)` in a formula is read by [`expr`] as it is for the rest of the port (no lookup tables); a script
//! text, a link target or a feature id that is not a string is read as `String(v)`; `partAdapter.targets` is [`params_part::targets`].

use crate::expr;
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::omap::OMap;
use crate::params::Params;
use crate::params_part;
use crate::params_uses::script_params;
use serde_json::{Map, Value};

/// One parameter's uses (every list of `paramUses`).
#[derive(Clone, Debug, Default)]
pub struct Uses17 {
    pub direct: Vec<Value>,
    pub via: Vec<Value>,
    pub vars: Vec<String>,
    pub configs: Vec<String>,
    pub scripts: Vec<(String, bool)>,
    pub when: Vec<Value>,
    pub values: Vec<Value>,
    pub texts: Vec<Value>,
    pub rules: Vec<Value>,
    pub drawing: bool,
    pub props: Vec<String>,
    pub pictures: Vec<String>,
    pub studies: Vec<String>,
}

impl Uses17 {
    /// The JS object, keys in the JS's order.
    pub fn to_json(&self) -> Value {
        let scripts = self.scripts.iter().map(|(n, a)| jv::obj(vec![("name", n.as_str().into()), ("all", (*a).into())])).collect();
        jv::obj(vec![
            ("direct", Value::Array(self.direct.clone())),
            ("via", Value::Array(self.via.clone())),
            ("vars", jv::strs(&self.vars)),
            ("configs", jv::strs(&self.configs)),
            ("scripts", Value::Array(scripts)),
            ("when", Value::Array(self.when.clone())),
            ("values", Value::Array(self.values.clone())),
            ("texts", Value::Array(self.texts.clone())),
            ("rules", Value::Array(self.rules.clone())),
            ("drawing", Value::Array(if self.drawing { vec![Value::Bool(true)] } else { Vec::new() })),
            ("props", jv::strs(&self.props)),
            ("pictures", jv::strs(&self.pictures)),
            ("studies", jv::strs(&self.studies)),
        ])
    }
}

/// `codeUses(u)`: the uses that fix what kind of value it holds.
pub fn code_uses(u: Option<&Uses17>) -> usize {
    u.map_or(0, |u| {
        [u.direct.len(), u.via.len(), u.vars.len(), u.configs.len(), u.scripts.len(), u.when.len(), u.values.len(), u.texts.len()]
            .iter()
            .fold(0usize, |a, b| a.saturating_add(*b))
    })
}

/// `usesCount(u)`: how many places use it (0 = unused).
pub fn uses_count(u: Option<&Uses17>) -> usize {
    u.map_or(0, |u| {
        [code_uses(Some(u)), u.rules.len(), usize::from(u.drawing), u.props.len(), u.pictures.len(), u.studies.len()]
            .iter()
            .fold(0usize, |a, b| a.saturating_add(*b))
    })
}

/// The matches of `/\{PREFIX([^{}]*)\}/g` in `s`: (start, end, inner), byte offsets.
fn brace_matches<'a>(s: &'a str, prefix: &str) -> Vec<(usize, usize, &'a str)> {
    let mut out = Vec::new();
    let head = format!("{{{prefix}");
    let mut from = 0usize;
    while let Some(off) = s.get(from..).and_then(|r| r.find(&head)) {
        let at = from.saturating_add(off);
        let body = at.saturating_add(head.len());
        let rest = s.get(body..).unwrap_or("");
        match rest.find(['{', '}']) {
            Some(n) if rest.as_bytes().get(n) == Some(&b'}') => {
                let end = body.saturating_add(n);
                out.push((at, end.saturating_add(1), s.get(body..end).unwrap_or("")));
                from = end.saturating_add(1);
            }
            _ => from = at.saturating_add(1),
        }
    }
    out
}

fn uses_of_expr(src: &str, known: &OMap<Uses17>) -> Vec<String> {
    expr::parse(src, None).map(|r| r.uses.into_iter().filter(|n| known.has(n)).collect()).unwrap_or_default()
}

/// `namesInValues(f)` (pattern-values.js): the names the cells of a feature's `values` use.
pub fn names_in_values(f: &Value) -> Vec<String> {
    fn cells(v: Option<&Value>) -> Vec<&Value> {
        match v {
            Some(Value::Object(o)) => o.values().collect(),
            Some(Value::Array(a)) => a.iter().collect(),
            _ => Vec::new(),
        }
    }
    let mut out: Vec<String> = Vec::new();
    for row in cells(f.get("values")) {
        for s in cells(Some(row)) {
            if let Ok(r) = expr::parse(&js::str_of(Some(s)), None) {
                for n in r.uses {
                    if !out.contains(&n) {
                        out.push(n);
                    }
                }
            }
        }
    }
    out
}

/// `namesOnDrawings(drawing)`: the names `{param:name}` writes in any word, and the columns of a configuration table.
pub fn names_on_drawings(drawing: Option<&Value>) -> Vec<String> {
    fn walk(x: &Value, out: &mut Vec<String>, depth: usize) {
        if depth > 4000 {
            return;
        }
        match x {
            Value::String(s) => {
                if s.contains("{param:") {
                    for (_, _, inner) in brace_matches(s, "param:") {
                        out.push(js::trim(inner).to_string());
                    }
                }
            }
            Value::Object(o) => {
                if let Some(cols) = o.get("cfg").and_then(|c| c.get("cols")).and_then(Value::as_array) {
                    out.extend(cols.iter().filter_map(|c| c.as_str().map(str::to_string)));
                }
                for v in o.values() {
                    walk(v, out, depth.saturating_add(1));
                }
            }
            Value::Array(a) => {
                for v in a {
                    walk(v, out, depth.saturating_add(1));
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Some(d) = drawing {
        walk(d, &mut out, 0);
    }
    out
}

fn obj_of(pairs: Vec<(&str, Option<Value>)>) -> Value {
    Value::Object(pairs.into_iter().filter_map(|(k, v)| v.map(|v| (k.to_string(), v))).collect::<Map<String, Value>>())
}

/// `paramUses(part)` with every list of 0.17.
pub fn param_uses(part: &Value) -> OMap<Uses17> {
    let pj = part.get("params").filter(|v| jv::truthy(Some(v)));
    let p = pj.map(Params::from_json).unwrap_or_default();
    // allVars: the shared file's variables a local one does not stand in front of, then the local ones
    let mut list: Vec<(String, String)> = Vec::new();
    let own: Vec<&str> = p.vars.iter().map(|v| v.name.as_str()).collect();
    for v in jv::arr(pj.and_then(|x| x.get("shared")).and_then(|s| s.get("vars"))) {
        let name = js::str_of(v.get("name"));
        if !own.contains(&name.as_str()) {
            list.push((name, js::str_of(v.get("expr"))));
        }
    }
    list.extend(p.vars.iter().map(|v| (v.name.clone(), v.expr.clone())));
    let mut out: OMap<Uses17> = OMap::new();
    for (n, _) in &list {
        out.set(n, Uses17::default());
    }
    if out.is_empty() {
        return out;
    }
    let names = out.key_vec();
    let mut deps: OMap<Vec<String>> = OMap::new();
    for (n, e) in &list {
        deps.set(n, uses_of_expr(e, &out));
    }
    for (n, ds) in deps.iter() {
        for d in ds {
            if d != n
                && let Some(u) = out.get_mut(d)
                && !u.vars.iter().any(|x| x == n)
            {
                u.vars.push(n.to_string());
            }
        }
    }
    let above = |name: &str, out: &OMap<Uses17>| -> OMap<Vec<String>> {
        let mut seen: OMap<Vec<String>> = OMap::new();
        let mut stack: Vec<(String, Vec<String>)> = vec![(name.to_string(), Vec::new())];
        let mut guard = 0usize;
        while let Some((n, path)) = stack.pop() {
            guard = guard.saturating_add(1);
            if guard > 1_000_000 {
                break;
            }
            let ups = out.get(&n).map(|u| u.vars.clone()).unwrap_or_default();
            for up in ups {
                if up != name && !seen.has(&up) {
                    let mut np = path.clone();
                    np.push(up.clone());
                    seen.set(&up, np.clone());
                    stack.push((up, np));
                }
            }
        }
        seen
    };
    let tg = params_part::targets(part);
    let describe = |target: &str| -> Value {
        let t = tg.get(target);
        jv::obj(vec![
            ("target", target.into()),
            ("label", t.map_or(target, |x| x.label.as_str()).into()),
            ("feature", t.map_or(Value::Null, |x| x.feature.as_str().into())),
            ("kind", if t.is_some_and(|x| x.constraint.is_some()) { "dimension" } else { "feature" }.into()),
        ])
    };
    let link_uses: Vec<(String, Vec<String>)> = p.links.iter().map(|l| (l.target.clone(), uses_of_expr(&l.expr, &out))).collect();
    for name in &names {
        let up = above(name, &out);
        let mut direct = Vec::new();
        let mut via = Vec::new();
        for (target, uses) in &link_uses {
            if uses.iter().any(|u| u == name) {
                direct.push(describe(target));
            }
        }
        for (target, uses) in &link_uses {
            if uses.iter().any(|u| u == name) {
                continue;
            }
            if let Some(v) = uses.iter().find(|n| up.has(n)) {
                let mut d = describe(target);
                jv::set(&mut d, "through", jv::strs(up.get(v).map_or(&[][..], Vec::as_slice)));
                via.push(d);
            }
        }
        if let Some(u) = out.get_mut(name) {
            u.direct = direct;
            u.via = via;
        }
    }
    let features = jv::arr(part.get("features"));
    for f in features {
        if jv::truthy(f.get("buildWhen")) {
            for n in uses_of_expr(&js::str_of(f.get("buildWhen")), &out) {
                if let Some(u) = out.get_mut(&n) {
                    u.when.push(obj_of(vec![("feature", f.get("id").cloned()), ("label", f.get("name").cloned())]));
                }
            }
        }
    }
    for f in features {
        if jv::truthy(f.get("values")) {
            for n in names_in_values(f) {
                if let Some(u) = out.get_mut(&n) {
                    u.values.push(obj_of(vec![("feature", f.get("id").cloned()), ("label", f.get("name").cloned())]));
                }
            }
        }
    }
    for row in jv::arr(part.get("configs").and_then(|c| c.get("rows"))) {
        if let Some(vals) = row.get("values").and_then(Value::as_object) {
            for n in vals.keys() {
                if let Some(u) = out.get_mut(n) {
                    u.configs.push(js::str_of(row.get("name")));
                }
            }
        }
    }
    for sc in jv::arr(part.get("studies").and_then(|s| s.get("script")).and_then(|s| s.get("scripts"))) {
        let (rn, all) = script_params(&js::str_of(sc.get("text")));
        for n in &names {
            if all || rn.iter().any(|x| x == n) {
                let flag = all && !rn.iter().any(|x| x == n);
                if let Some(u) = out.get_mut(n) {
                    u.scripts.push((js::str_of(sc.get("name")), flag));
                }
            }
        }
    }
    // 0.16 MW.1245: the other places a part names a parameter
    for l in jv::arr(pj.and_then(|x| x.get("wlinks"))) {
        if let Some(u) = l.get("name").and_then(Value::as_str).and_then(|n| out.get_mut(n)) {
            u.texts.push(l.get("target").cloned().unwrap_or(Value::Null));
        }
    }
    for r in jv::arr(part.get("rules")) {
        let mut named: Vec<String> = uses_of_expr(&js::str_of(r.get("when")), &out);
        if jv::truthy(r.get("value")) {
            named.extend(uses_of_expr(&js::str_of(r.get("value")), &out));
        }
        if let Some(tg) = r.get("target").and_then(Value::as_str).filter(|n| out.has(n)) {
            named.push(tg.to_string());
        }
        let mut seen: Vec<String> = Vec::new();
        for n in named {
            if seen.contains(&n) {
                continue;
            }
            seen.push(n.clone());
            if let Some(u) = out.get_mut(&n) {
                u.rules.push(obj_of(vec![("id", r.get("id").cloned())]));
            }
        }
    }
    for n in names_on_drawings(part.get("drawing")) {
        if let Some(u) = out.get_mut(&n) {
            u.drawing = true;
        }
    }
    for f in jv::arr(part.get("props").and_then(|p| p.get("fields"))) {
        if jv::is_str(f.get("kind"), "formula") {
            let text = js::string_of(f.get("value"));
            let mut named: Vec<String> = Vec::new();
            for (_, _, inner) in brace_matches(&text, "") {
                let s = js::trim(inner);
                let found = if out.has(s) { vec![s.to_string()] } else { uses_of_expr(s, &out) };
                for n in found {
                    if !named.contains(&n) {
                        named.push(n);
                    }
                }
            }
            for n in named {
                if let Some(u) = out.get_mut(&n) {
                    u.props.push(js::str_of(f.get("name")));
                }
            }
        }
    }
    for pp in jv::arr(part.get("picParams")) {
        if jv::truthy(pp.get("follow")) {
            for n in uses_of_expr(&js::str_of(pp.get("follow")), &out) {
                if let Some(u) = out.get_mut(&n) {
                    u.pictures.push(js::str_of(pp.get("name")));
                }
            }
        }
    }
    let mut study = |n: Option<&Value>, kind: &str| {
        if let Some(u) = n.and_then(Value::as_str).and_then(|n| out.get_mut(n))
            && !u.studies.iter().any(|k| k == kind)
        {
            u.studies.push(kind.to_string());
        }
    };
    for q in jv::arr(part.get("studies").and_then(|s| s.get("design")).and_then(|s| s.get("source")).and_then(|s| s.get("params"))) {
        study(q.get("name"), "design");
    }
    for q in jv::arr(part.get("paramSweep").and_then(|s| s.get("specs"))) {
        study(q.get("name"), "sweep");
    }
    out
}

/// `renameElsewhere(part, from, to)`: the conditions the part must meet, `{param:name}` in the drawings' words, and the worked-out
/// properties' formulas. Scripts are text the person wrote: not changed.
pub fn rename_elsewhere(part: &mut Value, from: &str, to: &str) {
    for e in part.get_mut("expects").and_then(Value::as_array_mut).into_iter().flatten() {
        for k in ["expr", "expr2"] {
            if let Some(s) = e.get(k).and_then(Value::as_str).map(str::to_string) {
                jv::set(e, k, expr::rename_in(&s, from, to).into());
            }
        }
    }
    fn walk(x: &mut Value, from: &str, to: &str, depth: usize) {
        if depth > 4000 {
            return;
        }
        let each = |v: &mut Value| match v {
            Value::String(s) => {
                if s.contains("{param:") {
                    *s = replace_groups(
                        s,
                        "param:",
                        |inner, m| if js::trim(inner) == from { format!("{{param:{to}}}") } else { m.to_string() },
                    );
                }
            }
            other => walk(other, from, to, depth.saturating_add(1)),
        };
        match x {
            Value::Object(o) => o.values_mut().for_each(each),
            Value::Array(a) => a.iter_mut().for_each(each),
            _ => {}
        }
    }
    for k in ["drawing", "drawingSet"] {
        if let Some(x) = part.get_mut(k) {
            walk(x, from, to, 0);
        }
    }
    for f in part.get_mut("props").and_then(|p| p.get_mut("fields")).and_then(Value::as_array_mut).into_iter().flatten() {
        if jv::is_str(f.get("kind"), "formula") {
            let text = js::string_of(f.get("value"));
            let new = replace_groups(&text, "", |inner, _| {
                format!("{{{}}}", if js::trim(inner) == from { to.to_string() } else { expr::rename_in(inner, from, to) })
            });
            jv::set(f, "value", new.into());
        }
    }
}

/// `s.replace(/\{PREFIX([^{}]*)\}/g, (m, inner) => f(inner, m))`.
fn replace_groups(s: &str, prefix: &str, f: impl Fn(&str, &str) -> String) -> String {
    let mut out = String::new();
    let mut at = 0usize;
    for (a, b, inner) in brace_matches(s, prefix) {
        out.push_str(s.get(at..a).unwrap_or(""));
        out.push_str(&f(inner, s.get(a..b).unwrap_or("")));
        at = b;
    }
    out.push_str(s.get(at..).unwrap_or(""));
    out
}

/// What drives one parameter (`paramSources`): the first input it drives, how many more, the parameters it feeds.
#[derive(Clone, Debug, Default)]
pub struct Source {
    pub text: Option<String>,
    pub more: usize,
    pub via: Vec<String>,
    pub list: Vec<String>,
    pub other: bool,
}
impl Source {
    pub fn to_json(&self) -> Value {
        jv::obj(vec![
            ("text", self.text.as_deref().map_or(Value::Null, Value::from)),
            ("more", jv::unum(self.more)),
            ("via", jv::strs(&self.via)),
            ("list", jv::strs(&self.list)),
            ("other", self.other.into()),
        ])
    }
}

struct Input {
    label: String,
    feature: Option<String>,
    own: bool,
}

/// `paramSources(part, uses)`.
/// `Err` where the JS throws: a part that has no `features` list but a text that follows a parameter.
pub fn param_sources(part: &Value, uses: Option<&OMap<Uses17>>) -> Result<OMap<Source>, String> {
    let mine;
    let uses = match uses {
        Some(u) => u,
        None => {
            mine = param_uses(part);
            &mine
        }
    };
    let features = jv::arr(part.get("features"));
    let mut order: OMap<usize> = OMap::new();
    for (i, f) in features.iter().enumerate() {
        order.set(&js::str_of(f.get("id")), i);
    }
    let name_of_feature = |id: &str| -> String {
        features.iter().find(|f| js::str_of(f.get("id")) == id).map_or_else(|| id.to_string(), |f| js::str_of(f.get("name")))
    };
    let mut out: OMap<Source> = OMap::new();
    let build = |out: &mut OMap<Source>, name: &str, inputs: Vec<Input>, feeds: Vec<String>, other: bool| {
        let mut sorted: Vec<(usize, &Input)> = inputs.iter().enumerate().collect();
        let rank = |x: &Input| x.feature.as_deref().and_then(|f| order.get(f)).map_or(1e9, |i| js::f(*i));
        sorted.sort_by(|a, b| {
            rank(a.1)
                .partial_cmp(&rank(b.1))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(usize::from(b.1.own).cmp(&usize::from(a.1.own)))
                .then(a.0.cmp(&b.0))
        });
        let mut list: Vec<String> = Vec::new();
        for (_, x) in &sorted {
            if !list.contains(&x.label) {
                list.push(x.label.clone());
            }
        }
        out.set(
            name,
            Source {
                text: list.first().cloned(),
                more: list.len().saturating_sub(1),
                via: if list.is_empty() { feeds.clone() } else { Vec::new() },
                other: list.is_empty() && feeds.is_empty() && other,
                list,
            },
        );
    };
    let links = jv::arr(part.get("params").and_then(|p| p.get("links")));
    for (name, u) in uses.iter() {
        let mut inputs: Vec<Input> = Vec::new();
        for x in &u.direct {
            let target = js::str_of(x.get("target"));
            let own = links.iter().any(|l| js::str_of(l.get("target")) == target && js::trim(&js::string_of(l.get("expr"))) == name);
            inputs.push(Input {
                label: js::str_of(x.get("label")),
                feature: x.get("feature").and_then(Value::as_str).map(str::to_string),
                own,
            });
        }
        for x in &u.when {
            inputs.push(Input {
                label: t("when.use", &[("name", F::S(js::str_of(x.get("label"))))]),
                feature: x.get("feature").and_then(Value::as_str).map(str::to_string),
                own: false,
            });
        }
        for x in &u.values {
            inputs.push(Input {
                label: t("patternvals.use", &[("name", F::S(js::str_of(x.get("label"))))]),
                feature: x.get("feature").and_then(Value::as_str).map(str::to_string),
                own: false,
            });
        }
        for target in &u.texts {
            if !part.get("features").is_some_and(Value::is_array) {
                return Err("Cannot read properties of undefined (reading 'find')".into());
            }
            let s = js::string_of(Some(target));
            let id = s.split('.').next().unwrap_or("").to_string();
            inputs.push(Input { label: t("cfgsrc.text", &[("name", F::S(name_of_feature(&id)))]), feature: Some(id), own: false });
        }
        let feeds: Vec<String> = u.vars.iter().chain(u.pictures.iter()).cloned().collect();
        let other = !u.scripts.is_empty() || !u.rules.is_empty() || u.drawing || !u.props.is_empty();
        build(&mut out, name, inputs, feeds, other);
    }
    // picture parameters (MW.690) are not in the numbers' list: they drive the features whose sketch shows them
    for pp in jv::arr(part.get("picParams")) {
        let pname = js::str_of(pp.get("name"));
        if out.has(&pname) {
            continue;
        }
        let inputs: Vec<Input> = features
            .iter()
            .filter(|f| {
                jv::is_str(f.get("picture"), &pname)
                    || jv::arr(f.get("sketch").and_then(|s| s.get("pictures"))).iter().any(|q| jv::is_str(q.get("param"), &pname))
            })
            .map(|f| Input {
                label: t("cfgsrc.picture", &[("name", F::S(js::str_of(f.get("name"))))]),
                feature: f.get("id").and_then(Value::as_str).map(str::to_string),
                own: false,
            })
            .collect();
        build(&mut out, &pname, inputs, Vec::new(), false);
    }
    Ok(out)
}

/// `paramSource(part, name)`.
pub fn param_source(part: &Value, name: &str) -> Result<Option<Source>, String> {
    Ok(param_sources(part, None)?.get(name).cloned())
}

/// `sourceText(src)`.
pub fn source_text(src: Option<&Source>) -> String {
    let Some(s) = src else { return String::new() };
    if let Some(text) = s.text.as_ref().filter(|x| !x.is_empty()) {
        return if s.more > 0 { t("cfgsrc.more", &[("text", F::S(text.clone())), ("n", F::from(s.more))]) } else { text.clone() };
    }
    if !s.via.is_empty() {
        return t("cfgsrc.feeds", &[("names", F::S(s.via.join(", ")))]);
    }
    t(if s.other { "cfgsrc.other" } else { "cfgsrc.unused" }, &[])
}

/// `sourceTitle(src)`.
pub fn source_title(src: Option<&Source>) -> String {
    match src {
        Some(s) if !s.list.is_empty() => s.list.join(", "),
        _ => source_text(src),
    }
}

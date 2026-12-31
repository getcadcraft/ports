//! permit-checklist.js (BimCraft 0.17.0, BK.109): the supporting documents an approving authority asks for, per authority, each linked to the
//! sheet or schedule in the model that satisfies it. No DOM. Authorities are data (`cadcraft-submission-checklist` packs), never code.
//! ADVISORY ONLY: a missing document never stops the package being built.
//!
//! `clean_checklist` reads an untrusted pack, `is_unverified`, `model_facts`, `clean_state`, `resolve_checklist`, `summary`, the words of a
//! row (`by_text`, `hint_text`) and the two outputs (`checklist_markdown`, `checklist_csv`) follow the JavaScript. Packs, facts, states and
//! rows are JSON (`serde_json::Value`), as the JavaScript holds them. The person's choices in the IFC (`readState`, `saveStateOp`) are in
//! `permit_checklist_model.rs`.
//!
//! `t(key, params)` is the caller's word lookup; `params` is None where the JavaScript passes none.

#![allow(clippy::arithmetic_side_effects)]

use regex::{Regex, RegexBuilder};
use serde_json::{Map, Value as J};

use crate::js::{self, num_str};
use crate::jsv::{self, jnum, jobj, jstr, sstr, sval};

pub const FORMAT: &str = "cadcraft-submission-checklist";
pub const STATE_PSET: &str = "CadCraft_SubmissionChecklist";
pub const VIEW_KINDS: [&str; 6] = ["plan", "rcp", "callout", "elevation", "section", "schedule"];
pub const SCHEDULE_KINDS: [&str; 4] = ["doors", "windows", "rooms", "walls"];

/// The caller's word lookup.
pub type T<'a> = &'a dyn Fn(&str, Option<&J>) -> String;

/// `clip(s, n)`: one line, control and bidi marks as spaces, at most n characters.
pub fn clip(v: Option<&J>, n: usize) -> String {
    let s: String =
        sval(v).chars().map(|c| if matches!(c as u32, 0..=0x1f | 0x7f | 0x202a..=0x202e | 0x2066..=0x2069) { ' ' } else { c }).collect();
    js::slice16(&s.split(cc_cad::js::is_ws).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" "), n)
}
fn clip_s(s: &str, n: usize) -> String {
    clip(Some(&jstr(s)), n)
}

/// `ID`: `/^[a-z0-9]+(?:-[a-z0-9]+)*$/`.
pub fn is_id(s: &str) -> bool {
    !s.is_empty() && s.split('-').all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
}
fn is_day(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}
fn is_https(s: &str) -> bool {
    // `/^https:\/\/[a-z0-9.-]+\.[a-z]{2,}(\/|$)/i`
    match RegexBuilder::new(r"^https://[a-z0-9.-]+\.[a-z]{2,}(/|$)").case_insensitive(true).unicode(false).build() {
        Ok(r) => r.is_match(s),
        Err(_) => false,
    }
}

fn is_object(v: Option<&J>) -> bool {
    matches!(v, Some(J::Object(_) | J::Array(_)))
}
fn strings(list: &[J], keep: &[&str]) -> Vec<J> {
    list.iter().filter(|k| matches!(k, J::String(s) if keep.contains(&s.as_str()))).cloned().collect()
}

/// `cleanChecklist(o)`: untrusted data, known fields only, bounded: `{ pack | null, problems }`.
pub fn clean_checklist(o: &J) -> J {
    let mut problems: Vec<String> = Vec::new();
    let out =
        |pack: J, problems: Vec<String>| jobj(vec![("pack", pack), ("problems", J::Array(problems.iter().map(|p| jstr(p)).collect()))]);
    if !matches!(o, J::Object(_) | J::Array(_)) || jsv::get(o, "format") != Some(&jstr(FORMAT)) {
        return out(J::Null, vec![format!("not a {FORMAT} file")]);
    }
    let version = jsv::get(o, "version");
    if !matches!(version, Some(J::Number(n)) if n.as_f64() == Some(1.0)) {
        return out(J::Null, vec![format!("version {} is not known (1 is)", sstr(version))]);
    }
    let id = clip(jsv::get(o, "id"), 80);
    if !is_id(&id) {
        problems.push("id must be lower-case words joined by dashes".into());
    }
    let j = match jsv::get(o, "jurisdiction") {
        Some(x @ (J::Object(_) | J::Array(_))) => x.clone(),
        _ => J::Object(Map::new()),
    };
    let review = jsv::get(o, "review");
    let generic = review == Some(&jstr("generic"));
    let practitioner = review == Some(&jstr("practitioner"));
    let from_pack = jsv::get(o, "fromPack") == Some(&J::Bool(true));
    let sub = jsv::get(o, "subFormat");
    let proc_ = jsv::get(o, "process");
    let country_raw = sval(jsv::get(&j, "country"));
    let country_ok = country_raw.len() == 2 && country_raw.bytes().all(|c| c.is_ascii_uppercase());
    let name = clip(jsv::get(o, "name"), 160);
    let authority = clip(jsv::get(o, "authority"), 200);
    let reviewed_by = if practitioner { clip(jsv::get(o, "reviewedBy"), 160) } else { String::new() };
    let mut pack = Map::new();
    pack.insert("format".into(), jstr(FORMAT));
    pack.insert("version".into(), jnum(1.0));
    pack.insert("id".into(), jstr(&id));
    pack.insert("name".into(), jstr(&name));
    pack.insert("authority".into(), jstr(&authority));
    pack.insert("submission".into(), jstr(&clip(jsv::get(o, "submission"), 300)));
    pack.insert(
        "jurisdiction".into(),
        jobj(vec![
            ("country", if country_ok { jsv::get(&j, "country").cloned().unwrap_or(J::Null) } else { jstr("") }),
            ("region", jstr(&clip(jsv::get(&j, "region"), 12))),
            ("name", jstr(&clip(jsv::get(&j, "name"), 120))),
        ]),
    );
    pack.insert(
        "review".into(),
        jstr(if generic {
            "generic"
        } else if practitioner {
            "practitioner"
        } else {
            "unchecked"
        }),
    );
    pack.insert("fromPack".into(), J::Bool(from_pack));
    pack.insert("subFormat".into(), if from_pack && is_object(sub) { sub.cloned().unwrap_or(J::Null) } else { J::Null });
    pack.insert("process".into(), if from_pack && is_object(proc_) { proc_.cloned().unwrap_or(J::Null) } else { J::Null });
    pack.insert("reviewedBy".into(), jstr(&reviewed_by));
    pack.insert("note".into(), jstr(&clip(jsv::get(o, "note"), 400)));
    if name.is_empty() {
        problems.push("name is missing".into());
    }
    if !generic && !country_ok {
        problems.push("jurisdiction.country (two capital letters) is missing".into());
    }
    if !generic && authority.is_empty() {
        problems.push("authority is missing".into());
    }
    if practitioner && reviewed_by.is_empty() {
        problems.push("a pack marked as reviewed by a practitioner must name them (reviewedBy)".into());
    }
    let mut sources: Vec<J> = Vec::new();
    if let Some(J::Array(list)) = jsv::get(o, "sources") {
        for s in list.iter().take(12) {
            let title = clip(jsv::get(s, "title"), 300);
            let url = clip(jsv::get(s, "url"), 400);
            let fetched = clip(jsv::get(s, "fetched"), 10);
            let licence = clip(jsv::get(s, "licence"), 400);
            let via = clip(jsv::get(s, "via"), 500);
            let short = js::slice16(&title, 40);
            if title.is_empty() {
                problems.push("a source has no title".into());
            }
            if !is_https(&url) {
                problems.push(format!("source \"{short}\": url must be an https address"));
            }
            if !is_day(&fetched) {
                problems.push(format!("source \"{short}\": fetched must be a date (YYYY-MM-DD)"));
            }
            if licence.is_empty() {
                problems.push(format!("source \"{short}\": license is missing"));
            }
            sources.push(jobj(vec![
                ("title", jstr(&title)),
                ("url", jstr(&url)),
                ("fetched", jstr(&fetched)),
                ("licence", jstr(&licence)),
                ("via", jstr(&via)),
            ]));
        }
    }
    if !generic && sources.is_empty() {
        problems.push("an authority's list must cite at least one source".into());
    }
    let n_sources = sources.len();
    pack.insert("sources".into(), J::Array(sources));
    let mut seen: Vec<String> = Vec::new();
    let mut items: Vec<J> = Vec::new();
    if let Some(J::Array(list)) = jsv::get(o, "items") {
        for it in list.iter().take(200) {
            let id = clip(jsv::get(it, "id"), 60);
            let title = clip(jsv::get(it, "title"), 160);
            let source = match jsv::get(it, "source") {
                Some(J::Number(n)) if n.as_f64().is_some_and(|x| x.is_finite() && x == x.trunc()) => n.as_f64().unwrap_or(0.0),
                _ => 0.0,
            };
            let supplied = jsv::get(it, "supplied") == Some(&J::Bool(true));
            let scale = match jsv::get(it, "scale") {
                Some(sc @ (J::Object(_) | J::Array(_))) => {
                    let mut m = Map::new();
                    m.insert("text".into(), jstr(&clip(jsv::get(sc, "text"), 120)));
                    for k in ["maxDenominator", "minDenominator"] {
                        if let Some(v @ J::Number(n)) = jsv::get(sc, k) {
                            if n.as_f64().is_some_and(f64::is_finite) {
                                m.insert(k.into(), v.clone());
                            }
                        }
                    }
                    J::Object(m)
                }
                _ => J::Null,
            };
            let mut item = Map::new();
            item.insert("id".into(), jstr(&id));
            item.insert("title".into(), jstr(&title));
            item.insert("detail".into(), jstr(&clip(jsv::get(it, "detail"), 900)));
            item.insert("clause".into(), jstr(&clip(jsv::get(it, "clause"), 120)));
            item.insert("when".into(), jstr(if jsv::get(it, "when") == Some(&jstr("if-applicable")) { "if-applicable" } else { "always" }));
            item.insert("source".into(), jnum(source));
            item.insert("supplied".into(), J::Bool(supplied));
            item.insert("site".into(), J::Bool(jsv::get(it, "site") == Some(&J::Bool(true))));
            item.insert("scale".into(), scale);
            if !is_id(&id) {
                problems.push(format!("an item id must be lower-case words joined by dashes: \"{id}\""));
                continue;
            }
            if seen.contains(&id) {
                problems.push(format!("item id used twice: {id}"));
                continue;
            }
            seen.push(id.clone());
            if title.is_empty() {
                problems.push(format!("item {id} has no title"));
            }
            if n_sources > 0 && !(source >= 0.0 && source < n_sources as f64) {
                problems.push(format!("item {id}: source {} is not one of the pack's sources", num_str(source)));
            }
            let mut satisfy: Vec<J> = Vec::new();
            if let Some(J::Array(list)) = jsv::get(it, "satisfy") {
                for s in list.iter().take(8) {
                    if let Some(J::Array(v)) = jsv::get(s, "view") {
                        let k = strings(v, &VIEW_KINDS);
                        if k.len() != v.len() {
                            problems.push(format!("item {id}: unknown view kind in {}", jsv::stringify(&J::Array(v.clone()))));
                        }
                        if !k.is_empty() {
                            satisfy.push(jobj(vec![("view", J::Array(k))]));
                        }
                    } else if let Some(J::Array(v)) = jsv::get(s, "schedule") {
                        let k = strings(v, &SCHEDULE_KINDS);
                        if k.len() != v.len() {
                            problems.push(format!("item {id}: unknown schedule kind in {}", jsv::stringify(&J::Array(v.clone()))));
                        }
                        if !k.is_empty() {
                            satisfy.push(jobj(vec![("schedule", J::Array(k))]));
                        }
                    } else if let Some(J::Array(v)) = jsv::get(s, "words") {
                        let w: Vec<J> =
                            v.iter().map(|x| js::lower(&clip(Some(x), 40))).filter(|x| !x.is_empty()).take(12).map(|x| jstr(&x)).collect();
                        if !w.is_empty() {
                            satisfy.push(jobj(vec![("words", J::Array(w))]));
                        }
                    } else {
                        problems.push(format!("item {id}: a satisfy entry must have view, schedule or words"));
                    }
                }
            }
            if supplied && !satisfy.is_empty() {
                problems.push(format!("item {id}: a paper the person supplies cannot also be satisfied by a drawing"));
            }
            if !supplied && satisfy.is_empty() {
                problems.push(format!("item {id}: say what satisfies it (satisfy) or mark it supplied"));
            }
            item.insert("satisfy".into(), J::Array(satisfy));
            items.push(J::Object(item));
        }
    }
    let no_items = items.is_empty();
    pack.insert("items".into(), J::Array(items));
    if no_items && pack.get("subFormat").is_none_or(J::is_null) {
        problems.push("no items".into());
    }
    let pack = if problems.is_empty() { J::Object(pack) } else { J::Null };
    out(pack, problems)
}

/// `isUnverified(pack)`: every pack that no local practitioner has confirmed.
pub fn is_unverified(pack: &J) -> bool {
    jsv::get(pack, "review") != Some(&jstr("practitioner"))
}

/// `modelFacts({ sheets, levels, counts, site })`: what the model has, for the resolving. Each argument is the JSON the JavaScript is given
/// (`None` = not given).
pub fn model_facts(sheets: Option<&J>, levels: Option<&J>, counts: Option<&J>, site: Option<&J>) -> J {
    let mut level_name = Map::new();
    if let Some(J::Array(ls)) = levels {
        for l in ls {
            level_name.insert(sval(jsv::get(l, "guid")), jsv::get(l, "name").cloned().unwrap_or(J::Null));
        }
    }
    let sheet_list: Vec<J> = match sheets {
        Some(J::Array(a)) => a
            .iter()
            .map(|s| {
                let fields = match jsv::get(s, "fields") {
                    Some(f @ J::Object(_)) | Some(f @ J::Array(_)) => f.clone(),
                    _ => J::Object(Map::new()),
                };
                let views: Vec<J> = match jsv::get(s, "views") {
                    Some(J::Array(vs)) => vs
                        .iter()
                        .map(|v| {
                            let ratio = match jsv::get(v, "ratio") {
                                Some(J::Number(n)) if n.as_f64().is_some_and(f64::is_finite) => {
                                    jsv::get(v, "ratio").cloned().unwrap_or(jnum(0.0))
                                }
                                _ => jnum(0.0),
                            };
                            let r = jsv::get(v, "ref");
                            jobj(vec![
                                ("kind", jsv::get(v, "kind").cloned().unwrap_or(J::Null)),
                                ("ref", jstr(&if jsv::truthy(r) { sval(r) } else { String::new() })),
                                ("ratio", ratio),
                            ])
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                jobj(vec![
                    ("id", jsv::get(s, "id").cloned().unwrap_or(J::Null)),
                    ("number", jstr(&clip(jsv::get(s, "number"), 20))),
                    ("title", jstr(&clip(jsv::get(s, "title"), 120))),
                    ("paper", jstr(&clip(jsv::get(s, "paper"), 40))),
                    ("fields", fields),
                    ("views", J::Array(views)),
                ])
            })
            .collect(),
        _ => Vec::new(),
    };
    let int = |v: Option<&J>| jnum(f64::from(jsv::to_int32(jsv::num(v))));
    let c = |k: &str| int(counts.and_then(|c| jsv::get(c, k)));
    jobj(vec![
        ("sheets", J::Array(sheet_list)),
        ("levelName", J::Object(level_name)),
        ("counts", jobj(vec![("doors", c("doors")), ("windows", c("windows")), ("rooms", c("rooms")), ("walls", c("walls"))])),
        (
            "site",
            jobj(vec![
                ("outline", J::Bool(jsv::truthy(site.and_then(|s| jsv::get(s, "outline"))))),
                ("buildingLines", int(site.and_then(|s| jsv::get(s, "buildingLines")))),
                ("servitudes", int(site.and_then(|s| jsv::get(s, "servitudes")))),
            ]),
        ),
    ])
}

/// `sheetLabel(s)`: its number and title, else its id.
fn sheet_label(s: &J) -> String {
    let parts: Vec<String> = [jsv::get(s, "number"), jsv::get(s, "title")].iter().filter(|x| jsv::truthy(**x)).map(|x| sval(*x)).collect();
    let l = parts.join(" ");
    if l.is_empty() { sval(jsv::get(s, "id")) } else { l }
}

/// `wordRe(w)`: the word between non-letters, any case.
pub fn word_re(w: &str) -> Option<Regex> {
    Regex::new(&format!("(?i)(^|(?-i:[^A-Za-z0-9])){}((?-i:[^A-Za-z0-9])|$)", regex::escape(w))).ok()
}

/// `sheetWhy(sheet, item)`: why a sheet satisfies an item ('' when it does not): a view of the right kind, a schedule on it, or its title.
pub fn sheet_why(sheet: &J, item: &J) -> String {
    let views: &[J] = match jsv::get(sheet, "views") {
        Some(J::Array(a)) => a,
        _ => &[],
    };
    let list = |c: &J, k: &str| -> Vec<J> {
        match jsv::get(c, k) {
            Some(J::Array(a)) => a.clone(),
            _ => Vec::new(),
        }
    };
    if let Some(J::Array(sat)) = jsv::get(item, "satisfy") {
        for c in sat {
            if jsv::get(c, "view").is_some() {
                let kinds = list(c, "view");
                if let Some(v) = views
                    .iter()
                    .find(|x| kinds.iter().any(|k| Some(k) == jsv::get(x, "kind")) && jsv::get(x, "kind") != Some(&jstr("schedule")))
                {
                    return format!("view:{}", sval(jsv::get(v, "kind")));
                }
            }
            if jsv::get(c, "schedule").is_some() {
                let kinds = list(c, "schedule");
                if let Some(v) = views
                    .iter()
                    .find(|x| jsv::get(x, "kind") == Some(&jstr("schedule")) && kinds.iter().any(|k| Some(k) == jsv::get(x, "ref")))
                {
                    return format!("schedule:{}", sval(jsv::get(v, "ref")));
                }
            }
            if jsv::get(c, "words").is_some() {
                let title = sval(jsv::get(sheet, "title"));
                if list(c, "words").iter().any(|w| word_re(&sval(Some(w))).is_some_and(|r| r.is_match(&title))) {
                    return "title".into();
                }
            }
        }
    }
    String::new()
}

fn entries_of(v: Option<&J>) -> Vec<(String, J)> {
    match v {
        Some(J::Object(m)) => jsv::js_keys(m).into_iter().filter_map(|k| m.get(k).map(|x| (k.clone(), x.clone()))).collect(),
        Some(J::Array(a)) => a.iter().enumerate().map(|(i, x)| (i.to_string(), x.clone())).collect(),
        _ => Vec::new(),
    }
}
/// `/^sheet-\d{1,6}$/`.
fn is_sheet_id(s: &str) -> bool {
    s.strip_prefix("sheet-").is_some_and(|r| (1..=6).contains(&r.len()) && r.bytes().all(|c| c.is_ascii_digit()))
}

/// `cleanState(o, pack)`: the person's choices `{ links, supplied, na }`, known items only.
pub fn clean_state(o: Option<&J>, pack: Option<&J>) -> J {
    let known: Vec<String> = match pack.and_then(|p| jsv::get(p, "items")) {
        Some(J::Array(a)) => a.iter().map(|i| sval(jsv::get(i, "id"))).collect(),
        _ => Vec::new(),
    };
    let mut links = Map::new();
    for (k, v) in entries_of(o.and_then(|x| jsv::get(x, "links"))).into_iter().take(300) {
        if known.contains(&k) && is_sheet_id(&sval(Some(&v))) {
            links.insert(k, jstr(&sval(Some(&v))));
        }
    }
    let mut out = Map::new();
    out.insert("links".into(), J::Object(links));
    for key in ["supplied", "na"] {
        let mut m = Map::new();
        for (k, v) in entries_of(o.and_then(|x| jsv::get(x, key))).into_iter().take(300) {
            if known.contains(&k) && v == J::Bool(true) {
                m.insert(k, J::Bool(true));
            }
        }
        out.insert(key.into(), J::Object(m));
    }
    J::Object(out)
}

/// `resolveChecklist(pack, facts, state)`: each item of the pack with where it stands: `status` linked / supplied / missing / na, `how` auto /
/// manual, the sheets it is `by`, and a `hint`.
pub fn resolve_checklist(pack: &J, facts: &J, state: Option<&J>) -> Vec<J> {
    let st = clean_state(state, Some(pack));
    let sheets: &[J] = match jsv::get(facts, "sheets") {
        Some(J::Array(a)) => a,
        _ => &[],
    };
    let items: &[J] = match jsv::get(pack, "items") {
        Some(J::Array(a)) => a,
        _ => &[],
    };
    let mut rows = Vec::new();
    for item in items {
        let id = sval(jsv::get(item, "id"));
        let when = jsv::get(item, "when");
        let supplied_item = jsv::truthy(jsv::get(item, "supplied"));
        let link = jsv::get_o(jsv::get(&st, "links"), &id).cloned();
        let manual = link.as_ref().and_then(|l| sheets.iter().find(|s| jsv::get(s, "id") == Some(l)));
        let mut status = "missing";
        let mut how = "";
        let mut by: Vec<J> = Vec::new();
        let mut hint = String::new();
        let na = jsv::get_o(jsv::get(&st, "na"), &id) == Some(&J::Bool(true));
        let supplied = jsv::get_o(jsv::get(&st, "supplied"), &id) == Some(&J::Bool(true));
        if na && when == Some(&jstr("if-applicable")) {
            status = "na";
            how = "manual";
        } else if let Some(m) = manual {
            status = "linked";
            how = "manual";
            by = vec![jobj(vec![
                ("kind", jstr("sheet")),
                ("id", jsv::get(m, "id").cloned().unwrap_or(J::Null)),
                ("label", jstr(&sheet_label(m))),
                ("why", jstr("chosen")),
            ])];
        } else if supplied {
            status = "supplied";
            how = "manual";
        } else if !supplied_item {
            let found: Vec<J> = sheets
                .iter()
                .filter_map(|s| {
                    let why = sheet_why(s, item);
                    if why.is_empty() {
                        return None;
                    }
                    Some(jobj(vec![
                        ("kind", jstr("sheet")),
                        ("id", jsv::get(s, "id").cloned().unwrap_or(J::Null)),
                        ("label", jstr(&sheet_label(s))),
                        ("why", jstr(&why)),
                    ]))
                })
                .collect();
            if !found.is_empty() {
                status = "linked";
                how = "auto";
                by = found;
            }
        }
        let counts = jsv::get(facts, "counts");
        let site = jsv::get(facts, "site");
        if link.is_some() && manual.is_none() && status == "missing" {
            hint = "gone".into(); // the sheet it was linked to is not in the model any more
        } else if status == "missing" && !supplied_item {
            let sat: &[J] = match jsv::get(item, "satisfy") {
                Some(J::Array(a)) => a,
                _ => &[],
            };
            let sk = sat
                .iter()
                .flat_map(|c| match jsv::get(c, "schedule") {
                    Some(J::Array(a)) => a.clone(),
                    _ => Vec::new(),
                })
                .find(|k| jsv::num(jsv::get_o(counts, &sval(Some(k)))) > 0.0);
            if let Some(k) = sk {
                let k = sval(Some(&k));
                hint = format!("schedule:{}:{}", k, sval(jsv::get_o(counts, &k)));
            } else if jsv::truthy(jsv::get(item, "site")) && jsv::truthy(jsv::get_o(site, "outline")) {
                hint = format!("site:{}:{}", sval(jsv::get_o(site, "buildingLines")), sval(jsv::get_o(site, "servitudes")));
            }
        }
        let scale = jsv::get(item, "scale");
        rows.push(jobj(vec![
            ("id", jstr(&id)),
            ("title", jsv::get(item, "title").cloned().unwrap_or(J::Null)),
            ("detail", jsv::get(item, "detail").cloned().unwrap_or(J::Null)),
            ("clause", jsv::get(item, "clause").cloned().unwrap_or(J::Null)),
            ("when", when.cloned().unwrap_or(J::Null)),
            ("supplied", jsv::get(item, "supplied").cloned().unwrap_or(J::Null)),
            ("scale", if jsv::truthy(scale) { scale.cloned().unwrap_or(J::Null) } else { J::Null }),
            ("satisfy", jsv::get(item, "satisfy").cloned().unwrap_or(J::Null)),
            ("source", jsv::get(item, "source").cloned().unwrap_or(J::Null)),
            ("status", jstr(status)),
            ("how", jstr(how)),
            ("by", J::Array(by)),
            ("hint", jstr(&hint)),
        ]));
    }
    rows
}

/// `summary(rows)`: `{ linked, supplied, missing, na, total }`.
pub fn summary(rows: &[J]) -> J {
    let count = |s: &str| rows.iter().filter(|r| jsv::get(r, "status") == Some(&jstr(s))).count() as f64;
    jobj(vec![
        ("linked", jnum(count("linked"))),
        ("supplied", jnum(count("supplied"))),
        ("missing", jnum(count("missing"))),
        ("na", jnum(count("na"))),
        ("total", jnum(rows.len() as f64)),
    ])
}

// ---------------------------------------------------------------- out

/// `esc(s)`: one line of at most 500 characters, `|` as `/`.
fn esc(v: Option<&J>) -> String {
    clip(v, 500).replace('|', "/")
}
fn esc_s(s: &str) -> String {
    esc(Some(&jstr(s)))
}

/// `byText(row, t)`: what satisfies a row, in words.
pub fn by_text(row: &J, t: T) -> String {
    match jsv::get(row, "status").and_then(J::as_str) {
        Some("linked") => match jsv::get(row, "by") {
            Some(J::Array(b)) => b.iter().map(|x| sval(jsv::get(x, "label"))).collect::<Vec<_>>().join("; "),
            _ => String::new(),
        },
        Some("supplied") => t("permit.cl.st.supplied", None),
        Some("na") => t("permit.cl.st.na", None),
        _ => String::new(),
    }
}

/// `hintText(row, t)`: the hint of a missing row, in words.
pub fn hint_text(row: &J, t: T) -> String {
    let hint = if jsv::truthy(jsv::get(row, "hint")) { sval(jsv::get(row, "hint")) } else { String::new() };
    let mut it = hint.split(':');
    let k = it.next().unwrap_or("");
    let a = it.next();
    let b = it.next();
    let n = |x: Option<&str>| match x {
        Some(s) => jnum(js::str_num(s)),
        None => jnum(f64::NAN),
    };
    match k {
        "gone" => t("permit.cl.hint.gone", None),
        "schedule" => {
            let kind = t(&format!("permit.cl.sched.{}", a.map_or("undefined".to_string(), String::from)), None);
            t("permit.cl.hint.schedule", Some(&jobj(vec![("kind", jstr(&kind)), ("n", n(b))])))
        }
        "site" => t("permit.cl.hint.site", Some(&jobj(vec![("lines", n(a)), ("serv", n(b))]))),
        _ => String::new(),
    }
}

/// `checklistMarkdown(pack, rows, t)`: the section for the package's cover.
pub fn checklist_markdown(pack: &J, rows: &[J], t: T) -> String {
    let n = summary(rows);
    let mut l: Vec<String> = Vec::new();
    let g = |k: &str| jsv::get(pack, k);
    l.push(format!("## {}", t("permit.cl.h", Some(&jobj(vec![("name", jstr(&esc(g("name"))))])))));
    l.push(String::new());
    if jsv::truthy(g("authority")) {
        let sub = if jsv::truthy(g("submission")) { format!(" {}.", esc(g("submission"))) } else { String::new() };
        l.push(format!("{}{}", t("permit.cl.authority", Some(&jobj(vec![("authority", jstr(&esc(g("authority"))))]))), sub));
        l.push(String::new());
    }
    let key = if g("review") == Some(&jstr("generic")) {
        "permit.cl.generic"
    } else if is_unverified(pack) {
        "permit.cl.unverified"
    } else {
        "permit.cl.verified"
    };
    l.push(format!("**{}**", t(key, Some(&jobj(vec![("by", jstr(&esc(g("reviewedBy"))))])))));
    l.push(String::new());
    l.push(t("permit.cl.sum", Some(&n)));
    l.push(String::new());
    let head: Vec<String> =
        ["permit.cl.col.item", "permit.cl.col.clause", "permit.cl.col.status", "permit.cl.col.by"].iter().map(|k| t(k, None)).collect();
    l.push(format!("| {} |", head.join(" | ")));
    l.push("|---|---|---|---|".into());
    for r in rows {
        let title = format!(
            "{}{}",
            sval(jsv::get(r, "title")),
            if jsv::get(r, "when") == Some(&jstr("if-applicable")) { format!(" ({})", t("permit.cl.ifapp", None)) } else { String::new() }
        );
        let by = by_text(r, t);
        let by = if by.is_empty() { hint_text(r, t) } else { by };
        let cells = [title, sval(jsv::get(r, "clause")), t(&format!("permit.cl.status.{}", sval(jsv::get(r, "status"))), None), by];
        l.push(format!("| {} |", cells.iter().map(|c| esc_s(c)).collect::<Vec<_>>().join(" | ")));
    }
    l.push(String::new());
    let miss: Vec<&J> = rows.iter().filter(|r| jsv::get(r, "status") == Some(&jstr("missing"))).collect();
    if !miss.is_empty() {
        l.push(format!("### {}", t("permit.cl.missing.h", None)));
        l.push(String::new());
        for r in &miss {
            let clause = if jsv::truthy(jsv::get(r, "clause")) { format!(" [{}]", esc(jsv::get(r, "clause"))) } else { String::new() };
            let by = if jsv::truthy(jsv::get(r, "supplied")) { format!(" ({})", t("permit.cl.byperson", None)) } else { String::new() };
            l.push(format!("- {}{}{}", esc(jsv::get(r, "title")), clause, by));
        }
        l.push(String::new());
        l.push(t("permit.cl.missing.note", None));
        l.push(String::new());
    }
    if let Some(J::Array(srcs)) = g("sources") {
        if !srcs.is_empty() {
            l.push(format!("### {}", t("permit.cl.sources", None)));
            l.push(String::new());
            for s in srcs {
                let date = t("permit.cl.fetched", Some(&jobj(vec![("date", jsv::get(s, "fetched").cloned().unwrap_or(J::Null))])));
                l.push(format!("- {}: {} ({})", esc(jsv::get(s, "title")), sval(jsv::get(s, "url")), date));
            }
            l.push(String::new());
        }
    }
    l.join("\n")
}

/// `csvCell` of util.js: a leading `'` for formula-looking text, quoted when it holds a quote, comma or line break.
pub fn csv_cell(s: &str) -> String {
    let mut s = s.to_string();
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        s.insert(0, '\'');
    }
    if s.contains(['"', ',', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}

/// `checklistCsv(pack, rows, t)`.
pub fn checklist_csv(pack: &J, rows: &[J], t: T) -> String {
    let head = [
        "authority list",
        "item",
        "clause",
        "when",
        "status",
        "satisfied by",
        "note",
        "source",
        "date fetched",
        "verified by a local practitioner",
    ];
    let mut lines: Vec<Vec<String>> = vec![head.iter().map(|s| (*s).to_string()).collect()];
    let sources: &[J] = match jsv::get(pack, "sources") {
        Some(J::Array(a)) => a,
        _ => &[],
    };
    for r in rows {
        let src = jsv::get(r, "source")
            .map(|x| jsv::num(Some(x)))
            .and_then(|x| if x >= 0.0 && x == x.trunc() { sources.get(x as usize) } else { None });
        let pick = |k: &str| -> String {
            src.and_then(|s| jsv::get(s, k)).filter(|v| jsv::truthy(Some(*v))).map(|v| sval(Some(v))).unwrap_or_default()
        };
        let satisfied = if jsv::get(r, "status") == Some(&jstr("linked")) {
            match jsv::get(r, "by") {
                Some(J::Array(b)) => b.iter().map(|x| sval(jsv::get(x, "label"))).collect::<Vec<_>>().join("; "),
                _ => String::new(),
            }
        } else {
            String::new()
        };
        lines.push(vec![
            sval(jsv::get(pack, "name")),
            sval(jsv::get(r, "title")),
            sval(jsv::get(r, "clause")),
            sval(jsv::get(r, "when")),
            sval(jsv::get(r, "status")),
            satisfied,
            hint_text(r, t),
            pick("url"),
            pick("fetched"),
            (if is_unverified(pack) { "no" } else { "yes" }).to_string(),
        ]);
    }
    let mut out = lines.iter().map(|r| r.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\r\n");
    out.push_str("\r\n");
    out
}

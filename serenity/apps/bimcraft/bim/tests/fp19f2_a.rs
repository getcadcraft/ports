// Oracle test for ifc_4d, family_recipe and cost5d: the expected values come from the JavaScript
// (node tests/fp19f2_a_oracle.mjs tests/data/fp19f2_a_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
// The oracle writes two files (_a_ and _b_: the versions and the settings); both are run here.
mod fp19f_common;
use std::collections::HashMap;

use cc_bim::carbon::Part;
use cc_bim::cost5d::{self as c5, CTask, CostItem, Estimate, Fixed, PriceRow};
use cc_bim::family_recipe as fr;
use cc_bim::ifc_4d::{self as d4, Task};
use cc_bim::jsv::{get, jnum, jobj, jstr, num, sval};
use serde_json::{Map, Value as J, json};

fn throws() -> J {
    json!({ "$throws": true })
}
fn arr(v: Option<&J>) -> Vec<J> {
    v.and_then(J::as_array).cloned().unwrap_or_default()
}
fn nopt(v: Option<&J>) -> Option<f64> {
    match v {
        None | Some(J::Null) => None,
        other => Some(num(other)),
    }
}
fn iv(v: Option<&J>) -> i64 {
    num(v) as i64
}
fn jopt(x: Option<f64>) -> J {
    x.map_or(J::Null, jnum)
}
fn jsvec(v: &[String]) -> J {
    J::from(v.to_vec())
}

// ---- decoders
fn task_of(v: &J) -> Task {
    let rows = arr(get(v, "rows"))
        .iter()
        .map(|r| d4::TaskRow { field: sval(get(r, "field")), value: sval(get(r, "value")), line: iv(get(r, "line")) as usize })
        .collect();
    Task {
        name: sval(get(v, "name")),
        start: iv(get(v, "start")),
        finish: iv(get(v, "finish")),
        stage: sval(get(v, "stage")),
        package: sval(get(v, "package")),
        rows,
        needs: None,
        keys: arr(get(v, "keys")).iter().map(|k| iv(Some(k))).collect(),
        unmatched: vec![],
    }
}
fn tasks_of(v: Option<&J>) -> Vec<Task> {
    arr(v).iter().map(task_of).collect()
}
fn rows_of(v: Option<&J>) -> Vec<PriceRow> {
    arr(v).iter().filter_map(|r| c5::clean_price_row(r).0).collect()
}
fn part_of(p: &J) -> Part {
    Part {
        material: sval(get(p, "material")),
        volume: nopt(get(p, "volume")),
        area: nopt(get(p, "area")),
        length: nopt(get(p, "length")),
        count: nopt(get(p, "count")),
        mass: nopt(get(p, "mass")),
    }
}
fn items_of(v: Option<&J>) -> Vec<CostItem> {
    arr(v)
        .iter()
        .map(|it| CostItem {
            id: iv(get(it, "id")),
            guid: sval(get(it, "guid")),
            name: sval(get(it, "name")),
            cls: sval(get(it, "cls")),
            storey: sval(get(it, "storey")),
            parts: arr(get(it, "parts")).iter().map(part_of).collect(),
            recipe: get(it, "recipe").filter(|r| !r.is_null()).and_then(|r| fr::clean_recipe(r).0),
        })
        .collect()
}
fn fixed_of(v: Option<&J>) -> Vec<Fixed> {
    arr(v)
        .iter()
        .map(|f| Fixed {
            id: sval(get(f, "id")),
            name: sval(get(f, "name")),
            amount: num(get(f, "amount")),
            guids: arr(get(f, "guids")).iter().map(|g| sval(Some(g))).collect(),
        })
        .collect()
}
fn ctask_of(v: &J) -> CTask {
    CTask {
        name: sval(get(v, "name")),
        start: iv(get(v, "start")),
        finish: iv(get(v, "finish")),
        cents: num(get(v, "cents")),
        days: get(v, "days").map(|d| arr(Some(d)).iter().map(|x| (iv(get(x, "day")), num(get(x, "cents")))).collect()),
        ..CTask::default()
    }
}
struct Opts {
    key_base: i64,
    profile: String,
    per: String,
    time: Vec<J>,
    fixed: Vec<Fixed>,
}
fn opts_of(v: Option<&J>) -> Opts {
    let o = v.cloned().unwrap_or(J::Null);
    Opts {
        key_base: iv(get(&o, "keyBase")),
        profile: get(&o, "profile").and_then(J::as_str).unwrap_or("even").to_string(),
        per: get(&o, "per").and_then(J::as_str).unwrap_or("week").to_string(),
        time: arr(get(&o, "time")),
        fixed: fixed_of(get(&o, "fixed")),
    }
}
fn calc(a: &[J]) -> c5::Cost5d {
    let o = opts_of(a.get(3));
    c5::calc_cost5d(&items_of(a.first()), &rows_of(a.get(1)), &tasks_of(a.get(2)), o.key_base, &o.profile, &o.per, &o.time, &o.fixed)
}

// ---- encoders
fn task_json(t: &Task) -> J {
    let mut m = Map::new();
    m.insert("name".into(), jstr(&t.name));
    m.insert("start".into(), jnum(t.start as f64));
    m.insert("finish".into(), jnum(t.finish as f64));
    m.insert("stage".into(), jstr(&t.stage));
    m.insert("package".into(), jstr(&t.package));
    m.insert(
        "rows".into(),
        J::Array(
            t.rows
                .iter()
                .map(|r| jobj(vec![("field", jstr(&r.field)), ("value", jstr(&r.value)), ("line", jnum(r.line as f64))]))
                .collect(),
        ),
    );
    if let Some(n) = &t.needs {
        m.insert("needs".into(), J::Array(n.iter().map(|x| jobj(vec![("name", jstr(&x.name)), ("n", jnum(x.n))])).collect()));
    }
    J::Object(m)
}
fn matched_json(t: &Task) -> J {
    let mut j = task_json(t);
    if let J::Object(m) = &mut j {
        m.insert("keys".into(), J::Array(t.keys.iter().map(|k| jnum(*k as f64)).collect()));
        m.insert(
            "unmatched".into(),
            J::Array(
                t.unmatched
                    .iter()
                    .map(|u| {
                        jobj(vec![
                            ("field", jstr(&u.row.field)),
                            ("value", jstr(&u.row.value)),
                            ("line", jnum(u.row.line as f64)),
                            ("unknownField", J::Bool(u.unknown_field)),
                        ])
                    })
                    .collect(),
            ),
        );
    }
    j
}
fn pairs_status(m: &cc_bim::js::OMap<i64, &'static str>) -> J {
    J::Array(m.iter().map(|(k, v)| json!([jnum(*k as f64), v])).collect())
}
fn byid_json(m: &cc_bim::js::OMap<i64, f64>) -> J {
    J::Array(m.iter().map(|(k, v)| json!([jnum(*k as f64), jnum(*v)])).collect())
}
fn line_json(l: &c5::CostLine) -> J {
    let mut m = Map::new();
    m.insert("id".into(), jnum(l.id as f64));
    m.insert("guid".into(), jstr(&l.guid));
    m.insert("name".into(), jstr(&l.name));
    m.insert("cls".into(), jstr(&l.cls));
    m.insert("storey".into(), jstr(&l.storey));
    m.insert("price".into(), jstr(&l.price));
    m.insert("qty".into(), jopt(l.qty));
    if let Some(w) = l.waste {
        m.insert("waste".into(), jnum(w));
    }
    if let Some(b) = l.bought {
        m.insert("bought".into(), jnum(b));
    }
    if let Some(c) = &l.chapter {
        m.insert("chapter".into(), jstr(c));
    }
    m.insert("unit".into(), jstr(&l.unit));
    m.insert("mat".into(), jnum(l.mat));
    m.insert("lab".into(), jnum(l.lab));
    m.insert("cost".into(), jnum(l.cost));
    if l.recipe {
        m.insert("recipe".into(), J::Bool(true));
    }
    if let Some(n) = l.n {
        m.insert("n".into(), jnum(n as f64));
    }
    if l.fixed {
        m.insert("fixed".into(), J::Bool(true));
    }
    J::Object(m)
}
fn unpriced_json(u: &c5::Unpriced) -> J {
    let mut m = Map::new();
    m.insert("id".into(), jnum(u.id as f64));
    m.insert("guid".into(), jstr(&u.guid));
    m.insert("name".into(), jstr(&u.name));
    m.insert("cls".into(), jstr(&u.cls));
    m.insert("material".into(), jstr(&u.material));
    m.insert("why".into(), jstr(&u.why));
    if let Some(n) = &u.need {
        m.insert("need".into(), jstr(n));
    }
    if u.recipe {
        m.insert("recipe".into(), J::Bool(true));
    }
    J::Object(m)
}
fn ctask_json(t: &CTask) -> J {
    jobj(vec![
        ("name", jstr(&t.name)),
        ("stage", jstr(&t.stage)),
        ("package", jstr(&t.package)),
        ("start", jnum(t.start as f64)),
        ("finish", jnum(t.finish as f64)),
        ("keys", J::Array(t.keys.iter().map(|k| jnum(*k as f64)).collect())),
        ("cents", jnum(t.cents)),
        ("cost", jnum(t.cost)),
    ])
}
fn flow_json(f: &c5::CashFlow) -> J {
    jobj(vec![
        (
            "points",
            J::Array(
                f.points
                    .iter()
                    .map(|p| {
                        jobj(vec![
                            ("label", jstr(&p.label)),
                            ("from", jnum(p.from as f64)),
                            ("to", jnum(p.to as f64)),
                            ("cost", jnum(p.cost)),
                            ("cum", jnum(p.cum)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("total", jnum(f.total)),
        ("first", jopt(f.first.map(|x| x as f64))),
        ("last", jopt(f.last.map(|x| x as f64))),
    ])
}
fn group_json(g: &c5::GroupCost) -> J {
    jobj(vec![
        ("key", jstr(&g.key)),
        ("kind", jstr(g.kind)),
        ("name", jstr(&g.name)),
        ("stage", jstr(&g.stage)),
        ("start", jnum(g.start as f64)),
        ("finish", jnum(g.finish as f64)),
        ("cost", jnum(g.cost)),
    ])
}
fn time_cost_json(l: &c5::TimeCost) -> J {
    let mut j = l.line.to_json();
    if let J::Object(m) = &mut j {
        m.insert("start".into(), jopt(l.start.map(|x| x as f64)));
        m.insert("finish".into(), jopt(l.finish.map(|x| x as f64)));
        m.insert("duration".into(), jnum(l.duration));
        m.insert("cents".into(), jnum(l.cents));
        m.insert("cost".into(), jnum(l.cost));
        m.insert("missing".into(), jsvec(&l.missing));
        m.insert("problem".into(), jstr(&l.problem));
        m.insert("days".into(), J::Array(l.days.iter().map(|(d, c)| jobj(vec![("day", jnum(*d as f64)), ("cents", jnum(*c))])).collect()));
    }
    j
}
fn month_json(m: &c5::MonthRow) -> J {
    jobj(vec![("month", jstr(&m.month)), ("model", jnum(m.model)), ("time", jnum(m.time)), ("cost", jnum(m.cost)), ("cum", jnum(m.cum))])
}
fn calc_json(r: &c5::Cost5d) -> J {
    jobj(vec![
        ("lines", J::Array(r.lines.iter().map(line_json).collect())),
        ("byId", byid_json(&r.by_id)),
        ("unpriced", J::Array(r.unpriced.iter().map(unpriced_json).collect())),
        ("total", jnum(r.total)),
        ("tasks", J::Array(r.tasks.iter().map(ctask_json).collect())),
        ("scheduled", jnum(r.scheduled)),
        ("unscheduled", jnum(r.unscheduled)),
        ("flow", flow_json(&r.flow)),
        ("groups", J::Array(r.groups.iter().map(group_json).collect())),
        ("profile", jstr(&r.profile)),
        ("per", jstr(&r.per)),
        ("timeLines", J::Array(r.time_lines.iter().map(time_cost_json).collect())),
        ("timeTotal", jnum(r.time_total)),
        ("months", J::Array(r.months.iter().map(month_json).collect())),
        ("grand", jnum(r.grand)),
    ])
}
fn est_item_json(i: &c5::EstItem) -> J {
    let mut m = Map::new();
    if i.recipe {
        m.insert("recipe".into(), J::Bool(true));
    }
    m.insert("id".into(), jstr(&i.id));
    m.insert("name".into(), jstr(&i.name));
    m.insert("unit".into(), jstr(&i.unit));
    m.insert("qty".into(), jnum(i.qty));
    m.insert("bought".into(), jnum(i.bought));
    m.insert("waste".into(), jnum(i.waste));
    m.insert("unitPrice".into(), jopt(i.unit_price));
    m.insert("cents".into(), jnum(i.cents));
    m.insert("chapter".into(), jstr(&i.chapter));
    m.insert("cost".into(), jnum(i.cost));
    if i.time {
        m.insert("time".into(), J::Bool(true));
    }
    J::Object(m)
}
fn node_json(n: &c5::EstNode) -> J {
    jobj(vec![
        ("key", jstr(&n.key)),
        ("code", jstr(&n.code)),
        ("title", jstr(&n.title)),
        ("level", jnum(n.level as f64)),
        ("items", J::Array(n.items.iter().map(est_item_json).collect())),
        ("children", J::Array(n.children.iter().map(node_json).collect())),
        ("cents", jnum(n.cents)),
        ("cost", jnum(n.cost)),
        ("share", jnum(n.share)),
    ])
}
fn est_json(e: &Estimate, flat: bool) -> J {
    let mut v = vec![
        ("tree", J::Array(e.tree.iter().map(node_json).collect())),
        ("none", node_json(&e.none)),
        ("cents", jnum(e.cents)),
        ("total", jnum(e.total)),
    ];
    if flat {
        v.push(("flat", J::Array(e.flat.iter().map(est_item_json).collect())));
    }
    jobj(v)
}
fn cells_json(c: &[c5::Cell]) -> J {
    J::Array(
        c.iter()
            .map(|x| match x {
                c5::Cell::S(s) => jstr(s),
                c5::Cell::N(n) => jnum(*n),
            })
            .collect(),
    )
}
fn version_json(v: &Option<c5::Version>) -> J {
    v.as_ref().map_or(J::Null, c5::Version::to_json)
}
fn vs_json(v: &c5::MonthsVs) -> J {
    match v {
        c5::MonthsVs::Refused { from, to } => jobj(vec![("refused", jstr("currency")), ("from", jstr(from)), ("to", jstr(to))]),
        c5::MonthsVs::Rows { rows, undated, total } => {
            let t = |x: &c5::Triple| jobj(vec![("cost", jnum(x.cost)), ("ref", jnum(x.reference)), ("diff", jnum(x.diff))]);
            jobj(vec![
                (
                    "rows",
                    J::Array(
                        rows.iter()
                            .map(|r| {
                                jobj(vec![
                                    ("month", jstr(&r.month)),
                                    ("cost", jnum(r.cost)),
                                    ("ref", jnum(r.reference)),
                                    ("diff", jnum(r.diff)),
                                ])
                            })
                            .collect(),
                    ),
                ),
                ("undated", t(undated)),
                ("total", t(total)),
            ])
        }
    }
}
fn price_read_json(r: &c5::PriceRead) -> J {
    let mut v = vec![
        ("rows", J::Array(r.rows.iter().map(PriceRow::to_json).collect())),
        ("errors", J::Array(r.errors.iter().map(|e| jobj(vec![("index", jnum(e.index as f64)), ("code", jstr(&e.code))])).collect())),
    ];
    if let Some(c) = &r.currency {
        v.push(("currency", jstr(c)));
    }
    jobj(v)
}
fn recipe_json(r: &Option<fr::Recipe>) -> J {
    r.as_ref().map_or(J::Null, fr::Recipe::to_json)
}
fn marks_of(v: Option<&J>) -> Vec<(i64, d4::Mark)> {
    arr(v)
        .iter()
        .filter_map(|p| {
            let a = p.as_array()?;
            let m = a.get(1)?;
            if m.is_null() {
                return None;
            }
            Some((iv(a.first()), d4::Mark { state: sval(get(m, "state")), on: iv(get(m, "on")) }))
        })
        .collect()
}
fn index_of(v: Option<&J>) -> d4::PropIndex {
    let o = v.cloned().unwrap_or(J::Null);
    let mut ix = d4::PropIndex { key_base: iv(get(&o, "keyBase")), ..d4::PropIndex::default() };
    ix.fields = arr(get(&o, "fields"))
        .iter()
        .map(|f| d4::IxField { id: sval(get(f, "id")), group: sval(get(f, "group")), label: sval(get(f, "label")) })
        .collect();
    if let Some(J::Object(m)) = get(&o, "values") {
        for (k, list) in m {
            let vals = list
                .as_array()
                .map(|l| {
                    l.iter()
                        .map(|p| {
                            let a = p.as_array().cloned().unwrap_or_default();
                            let v = match a.get(1) {
                                Some(J::Number(n)) => cc_bim::js::PV::Num(n.as_f64().unwrap_or(f64::NAN)),
                                other => cc_bim::js::PV::s(&sval(other)),
                            };
                            (iv(a.first()), v)
                        })
                        .collect()
                })
                .unwrap_or_default();
            ix.values.insert(k.clone(), vals);
        }
    }
    ix
}
fn baseline_of(v: Option<&J>) -> Vec<(String, i64, i64)> {
    arr(v.and_then(|b| get(b, "tasks"))).iter().map(|t| (sval(get(t, "name")), iv(get(t, "start")), iv(get(t, "finish")))).collect()
}
fn compare_rows(marks: &[(i64, d4::Mark)], tasks: &[Task], day: i64, vols: Option<&J>) -> (Vec<d4::CompareRow>, d4::CompareTotals) {
    let rec = d4::recorded_at(marks, day);
    let volumes: Option<HashMap<i64, f64>> = vols
        .filter(|v| !v.is_null())
        .map(|v| arr(Some(v)).iter().filter_map(|p| p.as_array().map(|a| (iv(a.first()), num(a.get(1))))).collect());
    d4::compare(&rec, tasks, day, volumes.as_ref())
}
fn day_arg(v: Option<&J>) -> f64 {
    num(v)
}
fn words_of(v: Option<&J>) -> (c5::Words<'static>, bool) {
    let o = v.cloned().unwrap_or(J::Null);
    let mut w = c5::Words::default();
    if let Some(h) = get(&o, "head") {
        w.head = arr(Some(h)).iter().map(|x| sval(Some(x))).collect();
    }
    for (k, slot) in [("none", &mut w.none), ("sub", &mut w.sub), ("total", &mut w.total), ("byRecipe", &mut w.by_recipe)] {
        if let Some(x) = get(&o, k) {
            *slot = sval(Some(x));
        }
    }
    if let Some(h) = get(&o, "extraHead") {
        w.extra_head = arr(Some(h)).iter().map(|x| sval(Some(x))).collect();
    }
    let extra = get(&o, "extra").is_some();
    (w, extra)
}
fn extra_cells(it: &c5::EstItem) -> Vec<c5::Cell> {
    vec![c5::Cell::S(it.id.to_uppercase()), c5::Cell::S(cc_bim::js::num_str(it.cents))]
}

fn run(name: &str, a: &[J]) -> Option<J> {
    let a0 = a.first();
    Some(match name {
        // ---- ifc-4d
        "parseDay" => match a0 {
            Some(J::String(s)) => d4::parse_day(s).map_or(J::Null, |d| jnum(d as f64)),
            _ => J::Null,
        },
        "dayText" => match a0 {
            Some(J::Null) | None => d4::day_text(0.0).map_or_else(throws, |s| jstr(&s)),
            Some(x) => d4::day_text(num(Some(x))).map_or_else(throws, |s| jstr(&s)),
        },
        "csvRows" => J::Array(
            d4::csv_rows(&sval(a0)).iter().map(|r| jobj(vec![("cells", jsvec(&r.cells)), ("line", jnum(r.line as f64))])).collect(),
        ),
        "csvRowsBig" => {
            let n = iv(a0);
            let mut t = String::from("a,b\n");
            t.push_str(&(0..n).map(|i| format!("{i},x")).collect::<Vec<_>>().join("\n"));
            let r = d4::csv_rows(&t);
            let row =
                |x: Option<&d4::CsvLine>| x.map_or(J::Null, |r| jobj(vec![("cells", jsvec(&r.cells)), ("line", jnum(r.line as f64))]));
            jobj(vec![("n", jnum(r.len() as f64)), ("last", row(r.last())), ("first", row(r.first()))])
        }
        "parseTasks" => {
            let p = d4::parse_tasks(&sval(a0));
            let errs = p
                .errors
                .iter()
                .map(|e| {
                    let mut m = Map::new();
                    m.insert("line".into(), jnum(e.line as f64));
                    m.insert("message".into(), jstr(&e.message));
                    if let Some(t) = &e.task {
                        m.insert("task".into(), jstr(t));
                    }
                    if let Some(t) = &e.text {
                        m.insert("text".into(), jstr(t));
                    }
                    if !e.missing.is_empty() {
                        m.insert("missing".into(), jsvec(&e.missing));
                    }
                    J::Object(m)
                })
                .collect();
            jobj(vec![("tasks", J::Array(p.tasks.iter().map(task_json).collect())), ("errors", J::Array(errs))])
        }
        "parseNeeds" => {
            let n = d4::parse_needs(&match a0 {
                Some(J::String(s)) => s.clone(),
                Some(J::Null) | None => String::new(),
                other => sval(other),
            });
            jobj(vec![
                ("needs", J::Array(n.needs.iter().map(|x| jobj(vec![("name", jstr(&x.name)), ("n", jnum(x.n))])).collect())),
                ("bad", jsvec(&n.bad)),
            ])
        }
        "needsText" => {
            let needs: Vec<d4::Need> = arr(a0).iter().map(|x| d4::Need { name: sval(get(x, "name")), n: num(get(x, "n")) }).collect();
            jstr(&d4::needs_text(&needs))
        }
        "fieldId" => d4::field_id(&index_of(a0), &sval(a.get(1))).map_or(J::Null, |s| jstr(&s)),
        "matchTasks" => J::Array(d4::match_tasks(&index_of(a0), &tasks_of(a.get(1))).iter().map(matched_json).collect()),
        "statusAt" => pairs_status(&d4::status_at(&tasks_of(a0), iv(a.get(1)))),
        "span" => d4::span(&tasks_of(a0)).map_or(J::Null, |(f, l)| jobj(vec![("first", jnum(f as f64)), ("last", jnum(l as f64))])),
        "templateCsv" => {
            let st: Vec<String> = arr(a0).iter().map(|x| sval(Some(x))).collect();
            jstr(&d4::template_csv(&st, iv(a.get(1))))
        }
        "groupsOf" => J::Array(
            d4::groups_of(&tasks_of(a0))
                .iter()
                .map(|g| {
                    jobj(vec![
                        ("key", jstr(&g.key)),
                        ("kind", jstr(g.kind)),
                        ("name", jstr(&g.name)),
                        ("stage", jstr(&g.stage)),
                        ("start", jnum(g.start as f64)),
                        ("finish", jnum(g.finish as f64)),
                        ("tasks", jnum(g.tasks as f64)),
                    ])
                })
                .collect(),
        ),
        "inGroup" => {
            let t = tasks_of(a0);
            let key = match a.get(1) {
                Some(J::String(s)) => s.clone(),
                _ => String::new(),
            };
            J::Array(d4::in_group(&t, &key).iter().map(|x| jstr(&x.name)).collect())
        }
        "groupKeys" => J::Array(d4::group_keys(&tasks_of(a0)).iter().map(|k| jnum(*k as f64)).collect()),
        "groupState" => {
            let (d, n, t) = d4::group_state(&tasks_of(a0), iv(a.get(1)));
            jobj(vec![("done", jnum(d as f64)), ("now", jnum(n as f64)), ("todo", jnum(t as f64))])
        }
        "recordedAt" => pairs_status(&d4::recorded_at(&marks_of(a0), iv(a.get(1)))),
        "compare" => {
            let (rows, t) = compare_rows(&marks_of(a0), &tasks_of(a.get(1)), iv(a.get(2)), a.get(3));
            jobj(vec![
                (
                    "rows",
                    J::Array(
                        rows.iter()
                            .map(|r| {
                                jobj(vec![
                                    ("name", jstr(&r.name)),
                                    ("start", jnum(r.start as f64)),
                                    ("finish", jnum(r.finish as f64)),
                                    ("n", jnum(r.n as f64)),
                                    ("done", jnum(r.done as f64)),
                                    ("behind", jnum(r.behind as f64)),
                                    ("ahead", jnum(r.ahead as f64)),
                                    ("flag", jstr(r.flag)),
                                    ("days", jnum(r.days as f64)),
                                ])
                            })
                            .collect(),
                    ),
                ),
                (
                    "totals",
                    jobj(vec![
                        ("elements", jnum(t.elements as f64)),
                        ("outside", jnum(t.outside as f64)),
                        ("done", jnum(t.done as f64)),
                        ("behind", jnum(t.behind as f64)),
                        ("ahead", jnum(t.ahead as f64)),
                        ("behindTasks", jnum(t.behind_tasks as f64)),
                        ("aheadTasks", jnum(t.ahead_tasks as f64)),
                        ("pctCount", jopt(t.pct_count)),
                        ("pctVolume", jopt(t.pct_volume)),
                    ]),
                ),
            ])
        }
        "baselineOf" => {
            let b = d4::baseline_of(&tasks_of(a0));
            jobj(vec![
                ("date", jnum(iv(a.get(1)) as f64)),
                (
                    "tasks",
                    J::Array(
                        b.iter()
                            .map(|t| jobj(vec![("name", jstr(&t.0)), ("start", jnum(t.1 as f64)), ("finish", jnum(t.2 as f64))]))
                            .collect(),
                    ),
                ),
            ])
        }
        "shiftOf" => d4::shift_of(&task_of(a0.unwrap_or(&J::Null)), &baseline_of(a.get(1)))
            .map_or(J::Null, |(s, f)| jobj(vec![("start", jnum(s as f64)), ("finish", jnum(f as f64))])),
        "siteCsv" => {
            let t = tasks_of(a0);
            let rows = if a.get(2).is_some_and(J::is_null) { vec![] } else { compare_rows(&marks_of(a.get(2)), &t, iv(a.get(3)), None).0 };
            jstr(&d4::site_csv(&t, &baseline_of(a.get(1)), &rows))
        }
        // ---- family-recipe
        "fold" => jstr(&fr::fold(&sval(a0))),
        "cleanRecipe" => {
            let (r, e) = fr::clean_recipe(a0.unwrap_or(&J::Null));
            jobj(vec![("recipe", recipe_json(&r)), ("errors", jsvec(&e))])
        }
        "findRow" => {
            let rows = rows_of(a0);
            let r = a.get(1).cloned().unwrap_or(J::Null);
            let rr = fr::RowRef { article: sval(get(&r, "article")), text: sval(get(&r, "text")) };
            fr::find_row(&rows, &rr).map_or(J::Null, PriceRow::to_json)
        }
        "recipeStatus" => {
            let rec = a0.filter(|r| !r.is_null()).and_then(|r| fr::clean_recipe(r).0);
            let (s, m) = fr::recipe_status(rec.as_ref(), &rows_of(a.get(1)));
            jobj(vec![("status", jstr(s)), ("missing", jsvec(&m))])
        }
        "priceElement" => {
            let it = items_of(Some(&J::Array(vec![a0.cloned().unwrap_or(J::Null)])));
            let Some(item) = it.first() else { return Some(J::Null) };
            let Some(rec) = &item.recipe else { return Some(J::Null) };
            let (lines, misses) = fr::price_element(&item.parts, rec, &rows_of(a.get(1)));
            jobj(vec![
                (
                    "lines",
                    J::Array(
                        lines
                            .iter()
                            .map(|l| {
                                jobj(vec![
                                    ("row", l.row.to_json()),
                                    ("qty", jnum(l.qty)),
                                    ("mat", jnum(l.mat)),
                                    ("lab", jnum(l.lab)),
                                    ("n", jnum(l.n as f64)),
                                ])
                            })
                            .collect(),
                    ),
                ),
                (
                    "misses",
                    J::Array(
                        misses
                            .iter()
                            .map(|m| {
                                let mut v = vec![("label", jstr(&m.label)), ("why", jstr(m.why))];
                                if let Some(n) = m.need {
                                    v.push(("need", jstr(n)));
                                }
                                jobj(v)
                            })
                            .collect(),
                    ),
                ),
            ])
        }
        // ---- cost5d: the price table
        "cleanPriceRow" => {
            let (r, e) = c5::clean_price_row(a0.unwrap_or(&J::Null));
            jobj(vec![("row", r.map_or(J::Null, |r| r.to_json())), ("errors", jsvec(&e))])
        }
        "cleanCurrency" => jstr(&c5::clean_currency(a0)),
        "priceJson" => jstr(&c5::price_json(&arr(a0), &sval(a.get(1)))),
        "readPriceJson" => price_read_json(&c5::read_price_json(&sval(a0))),
        "priceCsv" => jstr(&c5::price_csv(&rows_of(a0))),
        "readPriceCsv" => {
            let r = c5::read_price_csv(&sval(a0));
            jobj(vec![
                ("rows", J::Array(r.rows.iter().map(PriceRow::to_json).collect())),
                ("errors", J::Array(r.errors.iter().map(|e| jobj(vec![("line", jnum(e.line as f64)), ("code", jstr(&e.code))])).collect())),
            ])
        }
        "fromTakeoff" => {
            let r = c5::from_takeoff(a0.unwrap_or(&J::Null));
            jobj(vec![
                ("rows", J::Array(r.rows.iter().map(PriceRow::to_json).collect())),
                ("skipped", J::Array(r.skipped.iter().map(|(n, c)| jobj(vec![("name", jstr(n)), ("code", jstr(c))])).collect())),
            ])
        }
        "priceItems" => {
            let r = c5::price_items(&items_of(a0), &rows_of(a.get(1)));
            jobj(vec![
                ("lines", J::Array(r.lines.iter().map(line_json).collect())),
                ("byId", byid_json(&r.by_id)),
                ("unpriced", J::Array(r.unpriced.iter().map(unpriced_json).collect())),
                ("total", jnum(r.total)),
            ])
        }
        "chapterParts" => {
            let c = c5::chapter_parts(&sval(a0));
            jobj(vec![("code", jstr(&c.code)), ("title", jstr(&c.title)), ("levels", jsvec(&c.levels))])
        }
        "codeParents" => jsvec(&c5::code_parents(&sval(a0), &sval(a.get(1)))),
        "cleanTimeLine" => {
            let (r, e) = c5::clean_time_line(a0.unwrap_or(&J::Null));
            jobj(vec![("row", r.map_or(J::Null, |r| r.to_json())), ("errors", jsvec(&e))])
        }
        "timeSpan" => {
            let line = c5::clean_time_line(a0.unwrap_or(&J::Null)).0?;
            c5::time_span(&line, &tasks_of(a.get(1))).map_or(J::Null, |s| {
                jobj(vec![("start", jnum(s.start as f64)), ("finish", jnum(s.finish as f64)), ("missing", jsvec(&s.missing))])
            })
        }
        "duration" => jnum(c5::duration(iv(a0), iv(a.get(1)), &sval(a.get(2)))),
        "priceTime" => J::Array(c5::price_time(&arr(a0), &tasks_of(a.get(1))).iter().map(time_cost_json).collect()),
        "priceFixed" => {
            let r = c5::price_fixed(&items_of(a0), &fixed_of(a.get(1)));
            jobj(vec![
                ("lines", J::Array(r.lines.iter().map(line_json).collect())),
                ("byId", byid_json(&r.by_id)),
                ("loose", jnum(r.loose)),
                ("total", jnum(r.total)),
            ])
        }
        "taskCosts" => {
            let by_key = by_key_of(a.get(1));
            let r = c5::task_costs(&tasks_of(a0), &by_key);
            jobj(vec![
                ("tasks", J::Array(r.tasks.iter().map(ctask_json).collect())),
                ("scheduled", jnum(r.scheduled)),
                ("unscheduled", jnum(r.unscheduled)),
            ])
        }
        "spread" => J::Array(
            c5::spread(&ctask_of(a0.unwrap_or(&J::Null)), &sval(a.get(1)))
                .iter()
                .map(|(d, c)| jobj(vec![("day", jnum(*d as f64)), ("cents", jnum(*c))]))
                .collect(),
        ),
        "cashFlow" => {
            let tasks = cash_tasks(a);
            flow_json(&c5::cash_flow(&tasks, &sval(a.get(2)), &sval(a.get(3))))
        }
        "byGroup" => {
            let t: Vec<Task> = tasks_of(a0)
                .into_iter()
                .map(|mut t| {
                    t.keys = t.keys.iter().map(|k| k + 1000).collect();
                    t
                })
                .collect();
            let tc = c5::task_costs(&t, &by_key_of(a.get(1)));
            J::Array(c5::by_group(&tc.tasks).iter().map(group_json).collect())
        }
        "valueAt" => {
            let tasks: Vec<CTask> = arr(a0).iter().map(ctask_of).collect();
            let progress = a.get(3).filter(|p| !p.is_null());
            let r = c5::value_at(&tasks, iv(a.get(1)), &sval(a.get(2)), progress);
            let mut v = vec![
                ("planned", jnum(r.planned)),
                ("built", jnum(r.built)),
                ("running", jnum(r.running)),
                ("remaining", jnum(r.remaining)),
            ];
            if let Some(e) = r.earned {
                v.push(("earned", jnum(e)));
            }
            jobj(v)
        }
        "calcCost5d" => calc_json(&calc(a)),
        "estimate" => {
            let res = calc(a);
            let rows = rows_of(a.get(1));
            est_json(&c5::estimate(&c5::EstSource { lines: &res.lines, time_lines: &res.time_lines }, &rows), true)
        }
        "estimateByCode" | "estimateByCodeNoParents" => {
            let res = calc(a);
            let rows = rows_of(a.get(1));
            let codes: HashMap<i64, (String, String)> = arr(a.get(4))
                .iter()
                .filter_map(|p| {
                    let x = p.as_array()?;
                    let e = x.get(1)?;
                    Some((iv(x.first()), (sval(get(e, "code")), sval(get(e, "title")))))
                })
                .collect();
            let parents: Box<dyn Fn(&str) -> Vec<String>> = if name == "estimateByCodeNoParents" {
                Box::new(|_| vec![])
            } else {
                Box::new(|c: &str| {
                    let mut v = c5::code_parents("uniclass", c);
                    v.extend(c5::code_parents("uniformat", c));
                    v.extend(c5::code_parents("omniclass", c));
                    v
                })
            };
            est_json(
                &c5::estimate_by_code(&c5::EstSource { lines: &res.lines, time_lines: &res.time_lines }, &codes, &*parents, &rows),
                false,
            )
        }
        "priceCodes" => {
            let res = calc(a);
            let codes: Vec<(i64, J)> =
                arr(a.get(4)).iter().filter_map(|p| p.as_array().map(|x| (iv(x.first()), x.get(1).cloned().unwrap_or(J::Null)))).collect();
            let m_a: HashMap<i64, String> = codes.iter().map(|(k, v)| (*k, sval(get(v, "code")))).collect();
            let m_b: HashMap<i64, String> =
                codes.iter().map(|(k, v)| (*k, if k % 2 != 0 { "X".to_string() } else { sval(get(v, "code")) })).collect();
            let out = c5::price_codes(&res.lines, &[m_a, m_b, HashMap::new()], "~~");
            J::Array(out.iter().map(|(k, v)| json!([k, v])).collect())
        }
        "estimateRows" | "estimateCsv" => {
            let res = calc(a);
            let rows = rows_of(a.get(1));
            let est = c5::estimate(&c5::EstSource { lines: &res.lines, time_lines: &res.time_lines }, &rows);
            let (mut w, extra) = words_of(a.get(4));
            if extra {
                w.extra = Some(&extra_cells);
            }
            if name == "estimateCsv" {
                jstr(&c5::estimate_csv(&est, &w))
            } else {
                let out = c5::estimate_rows(&est, &w);
                let flat_items: Vec<&c5::EstItem> = {
                    fn collect<'a>(n: &'a c5::EstNode, v: &mut Vec<&'a c5::EstItem>) {
                        v.extend(n.items.iter());
                        for c in &n.children {
                            collect(c, v);
                        }
                    }
                    let mut v = Vec::new();
                    for n in &est.tree {
                        collect(n, &mut v);
                    }
                    v.extend(est.none.items.iter());
                    v
                };
                let mut lines = flat_items.into_iter();
                J::Array(
                    out.iter()
                        .map(|r| {
                            let mut v = vec![("kind", jstr(r.kind))];
                            if let Some(l) = r.level {
                                v.push(("level", jnum(l as f64)));
                            }
                            if r.kind == "line" {
                                if let Some(it) = lines.next() {
                                    v.push(("it", est_item_json(it)));
                                }
                            }
                            v.push(("cells", cells_json(&r.cells)));
                            jobj(v)
                        })
                        .collect(),
                )
            }
        }
        "costCsv" => {
            let res = calc(a);
            jstr(&c5::cost_csv(&res, &sval(a.get(4)), None))
        }
        "costTotal" => {
            let o = opts_of(a.get(3));
            let (cost, sch, un, n, _) =
                c5::cost_total(&items_of(a.first()), &rows_of(a.get(1)), &o.time, &o.fixed, &tasks_of(a.get(2)), o.key_base);
            jobj(vec![("cost", jnum(cost)), ("scheduled", jnum(sch)), ("unscheduled", jnum(un)), ("unpriced", jnum(n as f64))])
        }
        // ---- versions
        "makeVersion" => {
            let res = calc(a);
            let vo = a.get(4).cloned().unwrap_or(J::Null);
            let o = opts_of(a.get(3));
            let opts = c5::VersionOpts {
                id: sval(get(&vo, "id")),
                name: sval(get(&vo, "name")),
                date: sval(get(&vo, "date")),
                currency: sval(get(&vo, "currency")),
                profile: o.profile.clone(),
                per: o.per.clone(),
                rows: rows_of(a.get(1)),
                time: o.time.clone(),
            };
            match c5::make_version(&res, &opts) {
                Ok(v) => jobj(vec![("version", v.to_json())]),
                Err(e) => jobj(vec![("errors", jsvec(&[e.to_string()]))]),
            }
        }
        "cleanVersion" => version_json(&c5::clean_version(a0.unwrap_or(&J::Null))),
        "readVersions" => {
            let (l, b) = c5::read_versions(&sval(a0));
            jobj(vec![("list", J::Array(l.iter().map(c5::Version::to_json).collect())), ("baseline", jstr(&b))])
        }
        "versionsJson" => match c5::versions_json(&arr(a0), &sval(a.get(1))) {
            Ok(s) => jstr(&s),
            Err(_) => throws(),
        },
        "versionCumAt" => {
            let v = c5::clean_version(a0.unwrap_or(&J::Null))?;
            jnum(c5::version_cum_at(&v, day_arg(a.get(1))))
        }
        "referenceCurve" => {
            let v = c5::clean_version(a0.unwrap_or(&J::Null))?;
            let res = calc(&a[1..]);
            J::Array(c5::reference_curve(&res.flow.points, &v).iter().map(|x| jnum(*x)).collect())
        }
        "monthsVsVersion" => {
            let v = c5::clean_version(a0.unwrap_or(&J::Null))?;
            vs_json(&c5::months_vs_version(&calc(&a[2..]), &v, &sval(a.get(1))))
        }
        "costCsvVs" => {
            let v = c5::clean_version(a0.unwrap_or(&J::Null))?;
            let res = calc(&a[2..]);
            let vs = c5::months_vs_version(&res, &v, &sval(a.get(1)));
            jstr(&c5::cost_csv(&res, &sval(a.get(1)), Some(&vs)))
        }
        "compareVersions" => {
            let (x, y) = (c5::clean_version(a0.unwrap_or(&J::Null))?, c5::clean_version(a.get(1).unwrap_or(&J::Null))?);
            c5::compare_versions(&x, &y)
        }
        "compareCsv" => {
            let (x, y) = (c5::clean_version(a0.unwrap_or(&J::Null))?, c5::clean_version(a.get(1).unwrap_or(&J::Null))?);
            c5::compare_csv(&c5::compare_versions(&x, &y), &sval(a.get(2)), &sval(a.get(3))).map_or_else(throws, |s| jstr(&s))
        }
        "readCostSettings" | "readCostSettingsNoProject" => {
            let p = if name == "readCostSettings" {
                Some(a0.cloned().unwrap_or_else(|| json!({}))).map(|p| if p.is_null() { json!({}) } else { p })
            } else {
                None
            };
            let s = c5::read_cost_settings(p.as_ref());
            jobj(vec![
                ("rows", J::Array(s.rows.iter().map(PriceRow::to_json).collect())),
                ("time", J::Array(s.time.iter().map(c5::TimeLine::to_json).collect())),
                ("versions", J::Array(s.versions.iter().map(c5::Version::to_json).collect())),
                ("baseline", jstr(&s.baseline)),
                ("hasTime", J::Bool(s.has_time)),
                ("profile", jstr(&s.profile)),
                ("currency", jstr(&s.currency)),
                ("currencyDefaulted", J::Bool(s.currency_defaulted)),
                ("shownIn", jstr(&s.shown_in)),
            ])
        }
        "setCostSettings" => {
            let o = a0.cloned().unwrap_or(J::Null);
            let rows = get(&o, "rows").map(|r| arr(Some(r)));
            let time = get(&o, "time").map(|r| arr(Some(r)));
            let versions = get(&o, "versions").map(|r| arr(Some(r)));
            let profile = get(&o, "profile").map(|p| sval(Some(p)));
            let currency = get(&o, "currency").map(|p| sval(Some(p)));
            match c5::set_cost_settings_rows(
                rows.as_deref(),
                profile.as_deref(),
                currency.as_deref(),
                time.as_deref(),
                versions.as_deref(),
                &sval(get(&o, "baseline")),
            ) {
                Ok(v) => jobj(vec![("ok", J::Array(v.iter().map(|(n, t, x)| json!([n, t, x])).collect()))]),
                Err(k) => jobj(vec![("key", jstr(&k))]),
            }
        }
        _ => return None,
    })
}
fn by_key_of(v: Option<&J>) -> cc_bim::js::OMap<i64, f64> {
    let mut m = cc_bim::js::OMap::new();
    for p in arr(v) {
        if let Some(x) = p.as_array() {
            m.set(iv(x.first()), num(x.get(1)));
        }
    }
    m
}
fn cash_tasks(a: &[J]) -> Vec<CTask> {
    if a.get(1).is_some_and(J::is_null) {
        arr(a.first()).iter().map(ctask_of).collect()
    } else {
        c5::task_costs(&tasks_of(a.first()), &by_key_of(a.get(1))).tasks
    }
}
const DOC_A: &str = include_str!("data/fp19f2_a_oracle.json");
const DOC_B: &str = include_str!("data/fp19f2_b_oracle.json");

fn resolve(doc: &J, v: &J) -> J {
    if let Some(k) = v.get("$fx").and_then(J::as_str) {
        return doc["fixtures"][k].clone();
    }
    if let Some(k) = v.get("$txt").and_then(J::as_str) {
        return doc["texts"][k].clone();
    }
    if let Some(r) = v.get("$rep").and_then(J::as_array) {
        let ch = r.first().and_then(J::as_str).unwrap_or("");
        return J::String(ch.repeat(r.get(1).and_then(J::as_u64).unwrap_or(0) as usize));
    }
    v.clone()
}
fn check(src: &str) -> usize {
    let doc: J = serde_json::from_str(src).expect("the oracle file is JSON");
    let mut bad = Vec::new();
    let mut ran = 0;
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let f = c["fn"].as_str().unwrap_or("");
        let args: Vec<J> = c["args"].as_array().map(|a| a.iter().map(|x| resolve(&doc, x)).collect()).unwrap_or_default();
        match run(f, &args) {
            None => bad.push(format!("case {i}: no Rust function for {f}")),
            Some(got) => {
                ran += 1;
                if let Err(e) = fp19f_common::same(&c["out"], &got, &format!("{f}#{i}")) {
                    let a = serde_json::to_string(&args).unwrap_or_default();
                    bad.push(format!("{e} (args {})", a.chars().take(300).collect::<String>()));
                }
            }
        }
    }
    assert!(ran > 0);
    assert!(
        bad.is_empty(),
        "{} of {} cases differ; first ones:\n{}",
        bad.len(),
        ran,
        bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n")
    );
    ran
}

#[test]
fn fp19f2_a_ifc4d_recipe_price_table_and_costs() {
    assert!(check(DOC_A) > 600);
}
#[test]
fn fp19f2_b_versions_and_settings() {
    assert!(check(DOC_B) > 100);
}

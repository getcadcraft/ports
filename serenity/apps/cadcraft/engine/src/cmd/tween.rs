//! TWEEN (`tween-cmd.js`, CadCraft 0.17.0, DC.131): N curves in between two picked curves. The model is [`crate::tween`].
//!
//! ```text
//! TWEEN (TW)  first curve → second curve → the number of curves in between; options Match (parameter or arc length) and
//!             Refit (fewer control points within a tolerance)
//! ```
//!
//! The new curves are splines on the first curve's layer; both curves stay. The count, matching rule, refit switch and
//! tolerance typed last are the defaults the next time.

use cc_cad::entity::Entity;
use cc_cad::js;
use serde_json::Value;

use crate::engine::{Ctx, Opts, R, Reply};
use crate::input::Def;
use crate::tween::{MAX_COUNT, TweenOpts, tween_objects};

/// TWEEN's memory between runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub count: f64,
    /// 'param' | 'length'
    pub match_: String,
    pub refit: bool,
    pub tol: f64,
}

/// `fmt(x)`: `String(Number(Number(x).toPrecision(4)))`.
fn fmt(x: f64) -> String {
    js::num_to_string(js::str_to_number(&cc_part::js::to_precision(x, 4)))
}

/// `kw(r, d)`: the option or string answered, else the default.
fn kw(r: Reply, d: &str) -> String {
    match r {
        Reply::Opt(k) | Reply::Str(k) if !k.is_empty() => k,
        _ => d.to_string(),
    }
}

/// `pickOne(key, not)`: a curve picked, or None when the question was left.
async fn pick_one(c: &Ctx, key: &str, not: Option<u64>) -> R<Option<Entity>> {
    loop {
        let Reply::Pick { id, .. } = c.entity(c.t(key), Opts::default()).await? else { return Ok(None) };
        let Some(e) = c.doc().get(id).cloned() else { continue };
        if not == Some(id) {
            c.print(&c.t("tween.err.same"));
            continue;
        }
        return Ok(Some(e));
    }
}

/// `TWEEN`.
pub async fn tween(c: Ctx) -> R {
    let Some(a) = pick_one(&c, "tween.first", None).await? else { return Ok(()) };
    let Some(b) = pick_one(&c, "tween.second", a.id).await? else { return Ok(()) };
    let kept = c.st().memo.tween.clone();
    let mut count = kept.as_ref().map_or(3.0, |k| k.count).max(1.0);
    let mut match_ = kept.as_ref().map_or("param".to_string(), |k| k.match_.clone());
    let mut refit = kept.as_ref().is_some_and(|k| k.refit);
    let mut tol = kept.as_ref().map_or(0.0, |k| k.tol);
    if !(tol > 0.0) {
        tol = 0.0;
    }
    loop {
        let on = |m: &str| c.t(&format!("tween.match.{m}"));
        let prompt = c.tv("tween.count", &[("match", on(&match_)), ("refit", c.t(if refit { "opt.yes" } else { "opt.no" }))]);
        let options = vec![c.opt("M", &c.t("tween.match.option")), c.opt("R", &c.t("tween.refit.option"))];
        let v = c.number(prompt, Opts { default: Some(Def::Num(count)), options, ..Opts::default() }).await?;
        match v {
            Reply::Opt(k) if k == "M" => {
                let options = vec![c.opt("P", &c.t("tween.match.param")), c.opt("L", &c.t("tween.match.length"))];
                let default = Def::Str(if match_ == "length" { "L" } else { "P" }.into());
                let r = c.keyword(c.t("tween.match.ask"), Opts { options, default: Some(default), ..Opts::default() }).await?;
                match_ = if kw(r, "P") == "L" { "length".into() } else { "param".into() };
            }
            Reply::Opt(k) if k == "R" => {
                let options = vec![c.opt("Y", &c.t("opt.yes")), c.opt("N", &c.t("opt.no"))];
                let default = Def::Str(if refit { "Y" } else { "N" }.into());
                let r = c.keyword(c.t("tween.refit.ask"), Opts { options, default: Some(default), ..Opts::default() }).await?;
                refit = kw(r, "N") == "Y";
                if refit {
                    let x = c
                        .distance(
                            c.t("tween.refit.tol"),
                            Opts { default: Some(Def::Num(if tol > 0.0 { tol } else { 0.01 })), ..Opts::default() },
                        )
                        .await?;
                    if let Reply::Num(x) = x
                        && x > 0.0
                    {
                        tol = x;
                    }
                }
            }
            Reply::Num(n) => {
                if n.fract() != 0.0 || !(1.0..=MAX_COUNT as f64).contains(&n) {
                    c.print(&c.tv("tween.err.count", &[("max", MAX_COUNT.to_string())]));
                    continue;
                }
                count = n;
                break;
            }
            _ => break,
        }
    }
    c.st().memo.tween = Some(Kept { count, match_: match_.clone(), refit, tol });
    let opts = TweenOpts { match_: match_.clone(), refit, tol: if tol > 0.0 { tol } else { 0.0 }, align: true };
    let r = match tween_objects(&a, &b, count, &opts) {
        Ok(r) => r,
        Err(code) => {
            let msg = match code {
                "nurbs.err.tween_count" => c.tv("tween.err.count", &[("max", MAX_COUNT.to_string())]),
                "type" => c.t("tween.err.type"),
                "degree" => c.t("tween.err.degree"),
                other => c.tv("tween.err.other", &[("code", other.to_string())]),
            };
            c.print(&msg);
            return Ok(());
        }
    };
    let src = a.to_obj();
    let n = r.splines.len();
    c.change("TWEEN", |d| {
        for s in &r.splines {
            let mut o = s.clone();
            o.insert("layer".into(), src.get("layer").cloned().unwrap_or(Value::Null));
            o.insert("color".into(), src.get("color").filter(|v| !v.is_null()).cloned().unwrap_or(Value::Null));
            if let Some(lt) = src.get("lt").filter(|v| js::truthy(Some(v))) {
                o.insert("lt".into(), lt.clone());
            }
            if let Some(lw) = src.get("lw") {
                o.insert("lw".into(), lw.clone());
            }
            d.add(Entity::from_value(&Value::Object(o)))?;
        }
        Ok(())
    })?;
    let mut msg = c.tv("tween.made", &[("n", n.to_string()), ("how", c.t(&format!("tween.how.{}", r.match_)))]);
    if r.reversed {
        msg.push(' ');
        msg.push_str(&c.t("tween.turned"));
    }
    if r.deviation > 0.0 {
        msg.push(' ');
        msg.push_str(&c.tv("tween.dev", &[("d", fmt(r.deviation))]));
    }
    c.print(&msg);
    Ok(())
}

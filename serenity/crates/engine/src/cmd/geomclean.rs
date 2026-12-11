//! CLEANUP (`geomclean-cmd.js`, CadCraft 0.14.0, MW.25): find ends that almost meet and lines that are almost level,
//! plumb, parallel or square, over [`cc_cad_geom::geomclean`].
//!
//! ```text
//! CLEANUP   Gap / Angle / Kinds, then List (Enter) or Fixall
//! ```
//!
//! The settings last for the session. Looking changes nothing; Fixall makes every finding's default repair in one undo
//! step. With the window the reference opens it instead ([`crate::Host::geom_clean`]); the window itself, where each
//! finding is shown and its repair chosen, is the interface's.

use cc_cad::js;
use cc_cad_geom::geomclean as model;
use cc_cad_geom::geomclean::{KINDS, Kind, MAX_ANGLE};

use crate::engine::{Ctx, Opts, R, Reply};
use crate::input::{Def, Opt};

/// CLEANUP's settings for the session (`engine.geomClean`): a typed gap and angle (`None`: the drawing's own), and the
/// kinds looked for, in the order they were switched on.
#[derive(Clone, Debug, PartialEq)]
pub struct CleanupMemo {
    pub gap: Option<f64>,
    pub angle: Option<f64>,
    pub kinds: Vec<Kind>,
}

impl Default for CleanupMemo {
    fn default() -> Self {
        CleanupMemo { gap: None, angle: None, kinds: KINDS.to_vec() }
    }
}

/// The answer a prompt gave as text (Enter where it answers nothing: empty).
fn answer(r: &Reply) -> String {
    match r {
        Reply::Opt(k) | Reply::Str(k) => k.clone(),
        _ => String::new(),
    }
}

/// `String(Number(Number(n).toPrecision(6)))`
fn num(n: f64) -> String {
    if !n.is_finite() {
        return js::num_to_string(n);
    }
    js::num_to_string(js::str_to_number(&js::to_exponential(n, 5)))
}

/// The two letters a kind is switched by (`x.slice(0, 2).toUpperCase()`).
fn kind_key(k: Kind) -> String {
    k.key().chars().take(2).collect::<String>().to_uppercase()
}

fn kind_word(c: &Ctx, k: Kind) -> String {
    c.t(&format!("geomclean.kind.{}", k.key()))
}

/// `countsByKind(findings)`, as the line's list: each kind found with its count, in the reference's order.
pub fn counts_by_kind(findings: &[model::Finding]) -> Vec<(Kind, usize)> {
    KINDS.into_iter().map(|k| (k, findings.iter().filter(|f| f.kind == k).count())).filter(|(_, n)| *n > 0).collect()
}

/// `CLEANUP`: the settings, then the list of findings (Enter) or every default repair (Fixall).
pub async fn cleanup(c: Ctx) -> R {
    if c.sh().host.borrow_mut().geom_clean() {
        return Ok(());
    }
    let mut s = c.st().memo.cleanup.clone().unwrap_or_default();
    c.st().memo.cleanup = Some(s.clone());
    let fix = loop {
        let d = model::default_tolerances(&c.doc());
        let kinds = s.kinds.iter().map(|k| kind_word(&c, *k)).collect::<Vec<_>>().join(", ");
        let vars = [("gap", num(s.gap.unwrap_or(d.gap))), ("angle", num(s.angle.unwrap_or(d.angle))), ("kinds", kinds)];
        c.print(&c.tv("geomclean.now", &vars));
        let options = vec![
            c.opt("G", &c.t("geomclean.opt.gap")),
            c.opt("A", &c.t("opt.angle")),
            c.opt("K", &c.t("geomclean.opt.kinds")),
            c.opt("F", &c.t("geomclean.opt.fixall")),
        ];
        let key = answer(&c.keyword(c.t("geomclean.prompt"), Opts { options, none: true, ..Opts::default() }).await?).to_uppercase();
        match key.as_str() {
            "" => break false,
            "F" => break true,
            "G" | "A" => {
                let is_gap = key == "G";
                let default = if is_gap { s.gap.unwrap_or(d.gap) } else { s.angle.unwrap_or(d.angle) };
                let prompt = c.t(if is_gap { "geomclean.gap" } else { "geomclean.angle" });
                let v = match c.number(prompt, Opts { default: Some(Def::Num(default)), ..Opts::default() }).await? {
                    Reply::Num(n) | Reply::Typed(n) => n,
                    _ => default,
                };
                if v.is_finite() && v > 0.0 && (is_gap || v <= MAX_ANGLE) {
                    if is_gap {
                        s.gap = Some(v);
                    } else {
                        s.angle = Some(v);
                    }
                } else {
                    c.print(&c.tv("geomclean.bad", &[("max", js::num_to_string(MAX_ANGLE))]));
                }
            }
            "K" => {
                let mut options: Vec<Opt> = KINDS.iter().map(|k| c.opt(&kind_key(*k), k.key())).collect();
                options.push(c.opt("A", "All"));
                let p = answer(&c.keyword(c.t("geomclean.kinds.prompt"), Opts { options, none: true, ..Opts::default() }).await?)
                    .to_uppercase();
                if p == "A" {
                    s.kinds = KINDS.to_vec();
                } else if let Some(kind) = KINDS.into_iter().find(|k| kind_key(*k) == p) {
                    // off when it is on, on (last) when it is off; with none left on, all are
                    match s.kinds.iter().position(|k| *k == kind) {
                        Some(at) => {
                            s.kinds.remove(at);
                        }
                        None => s.kinds.push(kind),
                    }
                    if s.kinds.is_empty() {
                        s.kinds = KINDS.to_vec();
                    }
                }
            }
            _ => {}
        }
        c.st().memo.cleanup = Some(s.clone());
    };
    let ucs_ang = crate::ucs::active_ucs(&c.doc()).map_or(0.0, |u| u.ang);
    let opts = model::ScanOpts { gap: s.gap, angle: s.angle, kinds: s.kinds.clone(), ucs_ang };
    let scan = model::scan_geometry(&c.doc(), None, &opts);
    if scan.findings.is_empty() {
        c.print(&c.tv("geomclean.none", &[("looked", scan.looked.to_string())]));
    } else {
        let list =
            counts_by_kind(&scan.findings).into_iter().map(|(k, n)| format!("{n} {}", kind_word(&c, k))).collect::<Vec<_>>().join(", ");
        c.print(&c.tv("geomclean.found", &[("n", scan.findings.len().to_string()), ("list", list)]));
    }
    let nc = scan.not_checked;
    let mut skipped: Vec<String> = Vec::new();
    for (n, key) in [
        (nc.splines.saturating_add(nc.ellipses), "geomclean.nc.curves"),
        (nc.blocks, "geomclean.nc.blocks"),
        (nc.linked, "geomclean.nc.linked"),
    ] {
        if n > 0 {
            skipped.push(c.tv(key, &[("n", n.to_string())]));
        }
    }
    if !skipped.is_empty() {
        c.print(&c.tv("geomclean.nc", &[("list", skipped.join(", "))]));
    }
    let locked = scan.findings.iter().filter(|f| f.locked).count();
    if locked > 0 {
        c.print(&c.tv("geomclean.locked", &[("n", locked.to_string())]));
    }
    if fix && !scan.findings.is_empty() {
        let plan = model::plan_geom_clean(&c.doc(), &scan.findings, &[], Some(scan.gap), ucs_ang);
        let n = c.change("CLEANUP", |d| model::apply_geom_clean(d, &plan, "CLEANUP"))?;
        let vars = [("n", plan.fixed.len().to_string()), ("left", plan.skipped.len().to_string()), ("changed", n.to_string())];
        c.print(&c.tv("geomclean.fixed", &vars));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `String(Number(Number(n).toPrecision(6)))`, measured under node.
    #[test]
    fn a_setting_is_shown_to_six_significant_digits() {
        assert_eq!(num(0.5603590634584232), "0.560359");
        assert_eq!(num(0.05), "0.05");
        assert_eq!(num(0.5), "0.5");
        assert_eq!(num(10.0), "10");
        assert_eq!(num(1.6204782474319115), "1.62048");
        assert_eq!(num(1234567.0), "1234570");
        assert_eq!(num(1e-7), "1e-7");
        assert_eq!(num(2.5e21), "2.5e+21");
        assert_eq!(num(0.000002), "0.000002");
    }

    #[test]
    fn a_kind_is_switched_by_its_first_two_letters() {
        assert_eq!(KINDS.map(kind_key), ["GA", "SH", "OV", "LE", "PL", "PA", "SQ"]);
    }
}

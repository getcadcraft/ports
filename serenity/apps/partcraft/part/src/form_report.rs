//! form-brep.js (0.17.0) `describeReport`: the plain text of the Form-to-solid conversion report.

use crate::i18n::{F, t};
use crate::js;

/// `describeReport(r)`: what is exact and what is approximate. `approx` of 0 (or not a number) is the all-exact sentence.
pub fn describe_report(patches: f64, level: f64, exact: f64, approx: f64, irregular: f64, deg: f64) -> String {
    if approx == 0.0 || approx.is_nan() {
        return t("form.report.exact", &[("patches", F::N(patches)), ("level", F::N(level))]);
    }
    // `+r.deg.toFixed(2)`
    let d = js::str_num(&js::to_fixed(deg, 2));
    t(
        "form.report.approx",
        &[
            ("patches", F::N(patches)),
            ("level", F::N(level)),
            ("exact", F::N(exact)),
            ("approx", F::N(approx)),
            ("n", F::N(irregular)),
            ("deg", F::N(d)),
        ],
    )
}

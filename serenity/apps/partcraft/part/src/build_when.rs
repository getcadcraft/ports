//! build-when.js (0.14 MW.227, 0.17.0): a feature that is built only when a condition holds. `feature.buildWhen` is an expression of
//! the part's parameters; when it comes to 0 the rebuild treats the feature as suppressed; an expression that cannot be worked out
//! builds the feature and the rebuild says why.

use crate::expr;
use crate::jv;
use crate::params;
use crate::params_part::params_of;
use serde_json::Value;

/// One feature's condition: `off` (it came to 0) and the `error` that stopped it being worked out.
#[derive(Clone, Debug, PartialEq)]
pub struct CondState {
    pub id: Value,
    pub off: bool,
    pub error: Option<String>,
}

/// `conditionStates(part)`: only features with a condition, keyed by id (a later feature with the same id replaces the state, keeping the place).
pub fn condition_states(part: &Value) -> Vec<CondState> {
    let list: Vec<&Value> = jv::arr(part.get("features")).iter().filter(|f| jv::truthy(f.get("buildWhen"))).collect();
    let mut out: Vec<CondState> = Vec::new();
    if list.is_empty() {
        return out;
    }
    let values =
        if jv::truthy(part.get("params")) { params::evaluate_vars(&params_of(part), None).values } else { crate::omap::OMap::new() };
    for f in list {
        let src = crate::js::string_of(f.get("buildWhen"));
        let (mut off, mut error) = (false, None);
        match expr::parse(&src, None) {
            Err(e) => error = Some(e.message),
            Ok(r) => match expr::evaluate(&r.ast, &values) {
                Ok(v) => off = v == 0.0,
                Err(e) => error = Some(e.message),
            },
        }
        let st = CondState { id: f.get("id").cloned().unwrap_or(Value::Null), off, error };
        match out.iter_mut().find(|s| jv::strict_eq(Some(&s.id), Some(&st.id))) {
            Some(slot) => *slot = st,
            None => out.push(st),
        }
    }
    out
}
/// `whenOff(part)`: the ids of the features not built because of their condition.
pub fn when_off(part: &Value) -> Vec<Value> {
    condition_states(part).into_iter().filter(|s| s.off).map(|s| s.id).collect()
}

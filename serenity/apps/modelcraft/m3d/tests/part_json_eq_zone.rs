//! `def_json_eq` is `JSON.stringify(defToJSON(a)) === JSON.stringify(defToJSON(b))` (0.17.0 model.js): `defToJSON` writes
//! `zone: true` and the placement's `ifc` data, so two snapshots that differ only there are different (an undo of
//! "make this a protected zone" must see the change).
use cc_m3d::def::{Def, DefJson, IfcData, Inst};
use cc_m3d::part::def_json_eq;
use cc_m3d::vec::IDENT;

fn def_with(i: Inst) -> DefJson {
    let mut d = Def::new("d1", "group", "A");
    d.insts.set(1.0, i);
    DefJson::of(&d)
}

#[test]
fn a_zone_flag_or_ifc_data_is_a_difference() {
    let base = Inst::new("x".into(), IDENT);
    let mut z = base.clone();
    z.zone = true;
    let mut f = base.clone();
    f.ifc = Some(IfcData::default());
    assert!(def_json_eq(&def_with(base.clone()), &def_with(base.clone())));
    assert!(!def_json_eq(&def_with(base.clone()), &def_with(z)));
    assert!(!def_json_eq(&def_with(base), &def_with(f)));
}

//! `faceReader` of ifc-prism.js (0.17.0) against the JS run under Node on 16 bodies (a box, a plate with a hole, a bound with no loop, bad points, 4100 and 4101
//! faces, polygonal face sets with and without PnIndex, with voids, with bad indices, a solid that is not a body, a line that is not there).
//! Oracle: `DC_APP=<DetailCraft 0.17.0 app folder> node tests/oracle_js/o_face_reader.mjs tests/data/face_reader_oracle.json`

use cc_io_ifc::face_reader::read_faces;
use cc_io_ifc::js_json::{J, parse};
use cc_io_ifc::model::IfcFile;

fn arr(j: &J) -> &[J] {
    match j {
        J::Arr(a) => a,
        _ => &[],
    }
}
fn num(j: &J) -> f64 {
    match j {
        J::Num(n) => *n,
        _ => f64::NAN,
    }
}

#[test]
fn bodies_read_as_the_importer_reads_them() {
    let o = parse(include_str!("data/face_reader_oracle.json")).expect("oracle");
    let o = arr(&o);
    assert_eq!(o.len(), 16);
    let (mut some, mut none) = (0, 0);
    for c in o {
        let text = match c.get("step") {
            Some(J::Str(s)) => s.as_str(),
            _ => "",
        };
        let name = match c.get("name") {
            Some(J::Str(s)) => s.as_str(),
            _ => "",
        };
        let step = format!("ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{text}ENDSEC;\nEND-ISO-10303-21;\n");
        let file = IfcFile::open(step.as_bytes()).expect("step");
        let got = read_faces(&file, c.get("id").map_or(0.0, num));
        if let Some(n) = c.get("count") {
            let want = if let J::Num(n) = n { Some(*n) } else { None };
            assert_eq!(got.as_ref().map(|f| f.len() as f64), want, "{name}");
        } else if matches!(c.get("faces"), Some(J::Null) | None) {
            assert!(got.is_none(), "{name}: node turns it down");
        } else {
            let want = arr(c.get("faces").expect("faces"));
            let got = got.unwrap_or_else(|| panic!("{name}: node reads it"));
            assert_eq!(got.len(), want.len(), "{name}");
            for (g, w) in got.iter().zip(want) {
                assert_eq!(g.len(), arr(w).len(), "{name}: loops");
                for (gl, wl) in g.iter().zip(arr(w)) {
                    assert_eq!(gl.len(), arr(wl).len(), "{name}: points");
                    for (gp, wp) in gl.iter().zip(arr(wl)) {
                        for (k, gv) in gp.iter().enumerate() {
                            assert!((gv - arr(wp).get(k).map_or(f64::NAN, num)).abs() < 1e-9, "{name}");
                        }
                    }
                }
            }
        }
        if got_some(c) { some += 1 } else { none += 1 }
    }
    assert_eq!((some, none), (7, 9));
}

fn got_some(c: &J) -> bool {
    match c.get("count") {
        Some(n) => !matches!(n, J::Null),
        None => !matches!(c.get("faces"), Some(J::Null) | None),
    }
}

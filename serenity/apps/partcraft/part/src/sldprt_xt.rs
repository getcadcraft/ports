//! sldprt/xt.js (0.12 ORS4.17): a reader for Parasolid XT transmit files in the neutral binary form. From the published "Parasolid XT
//! Format Reference" and the bytes of real files. A neutral binary stream is `PS\0\0`, the modeller version, the schema name, the user
//! field size, then nodes in any order and a terminator; everything is big endian. A node is its type, (the first time a type appears)
//! how its fields differ from the base schema 13006, (for variable-length types) a length, its index and its fields. Pointers are node
//! indices.
//!
//! [`read_transmit`] gives the model the shape [`crate::sldprt_shape::Xt`] expects: `nodes` keyed by node number, each node a JSON
//! object `{ type, name, i, <field>: value }` (a pointer is the target's index, 0 = none; an unset double is `null`). The error is an
//! [`XtError`] carrying the JS's code and params (words are the app's).

use crate::js;
use crate::jv;
use crate::sldprt_shape::Xt;
use serde_json::{Map, Value, json};

/// `MAX_NODES`.
pub const MAX_NODES: usize = 2_000_000;
const MAX_FIELDS: usize = 200;
const MAX_NEW_TYPES: usize = 300;

/// `XtError`: the code (`ccsw.err.*`) and its params.
#[derive(Debug, Clone, PartialEq)]
pub struct XtError {
    /// The catalog key of the refusal.
    pub code: &'static str,
    /// Its variables (a JSON object).
    pub params: Value,
}
fn xt_err(code: &'static str, params: Value) -> XtError {
    XtError { code, params }
}

// ---- base schema 13006: the fields of each node type in file order. "name:t" a scalar of type t, "name:tN" N values, "name:t*" the
// variable-length field (always last). Types: u byte, c char, l logical, n short, w unicode short, d int, p pointer, f double,
// i interval, v vector, b box, h intersection point.
const BASE: &[(u16, &str, &str)] = &[
    (
        10,
        "ASSEMBLY",
        "highest_node_id:d attributes_groups:p attribute_chains:p list:p surface:p curve:p point:p key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p type:u sub_instance:p",
    ),
    (
        11,
        "INSTANCE",
        "node_id:d attributes_groups:p type:u part:p transform:p assembly:p next_in_part:p prev_in_part:p next_of_part:p prev_of_part:p",
    ),
    (
        12,
        "BODY",
        "highest_node_id:d attributes_groups:p attribute_chains:p surface:p curve:p point:p key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p body_type:u nom_geom_state:u shell:p boundary_surface:p boundary_curve:p boundary_point:p region:p edge:p vertex:p",
    ),
    (13, "SHELL", "node_id:d attributes_groups:p body:p next:p face:p edge:p vertex:p region:p front_face:p"),
    (
        14,
        "FACE",
        "node_id:d attributes_groups:p tolerance:f next:p previous:p loop:p shell:p surface:p sense:c next_on_surface:p previous_on_surface:p next_front:p previous_front:p front_shell:p",
    ),
    (15, "LOOP", "node_id:d attributes_groups:p fin:p face:p next:p"),
    (16, "EDGE", "node_id:d attributes_groups:p tolerance:f fin:p previous:p next:p curve:p next_on_curve:p previous_on_curve:p owner:p"),
    (17, "FIN", "attributes_groups:p loop:p forward:p backward:p vertex:p other:p edge:p curve:p next_at_vx:p sense:c"),
    (18, "VERTEX", "node_id:d attributes_groups:p fin:p previous:p next:p point:p tolerance:f owner:p"),
    (19, "REGION", "node_id:d attributes_groups:p body:p next:p previous:p shell:p type:c"),
    (29, "POINT", "node_id:d attributes_groups:p owner:p next:p previous:p pvec:v"),
    (30, "LINE", "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v direction:v"),
    (31, "CIRCLE", "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c centre:v normal:v x_axis:v radius:f"),
    (
        32,
        "ELLIPSE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c centre:v normal:v x_axis:v major_radius:f minor_radius:f",
    ),
    (
        38,
        "INTERSECTION",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c surface:p2 chart:p start:p end:p",
    ),
    (40, "CHART", "base_parameter:f base_scale:f chart_count:d chordal_error:f angular_error:f parameter_error:f2 hvec:h*"),
    (41, "LIMIT", "type:c hvec:h*"),
    (45, "BSPLINE_VERTICES", "vertices:f*"),
    (50, "PLANE", "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v normal:v x_axis:v"),
    (51, "CYLINDER", "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v axis:v radius:f x_axis:v"),
    (
        52,
        "CONE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v axis:v radius:f sin_half_angle:f cos_half_angle:f x_axis:v",
    ),
    (53, "SPHERE", "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c centre:v radius:f axis:v x_axis:v"),
    (
        54,
        "TORUS",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c centre:v axis:v major_radius:f minor_radius:f x_axis:v",
    ),
    (
        56,
        "BLENDED_EDGE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c blend_type:c surface:p2 spine:p range:f2 thumb_weight:f2 boundary:p2 start:p end:p",
    ),
    (59, "BLEND_BOUND", "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c boundary:n blend:p"),
    (
        60,
        "OFFSET_SURF",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c check:c true_offset:l surface:p offset:f scale:f",
    ),
    (67, "SWEPT_SURF", "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c section:p sweep:v scale:f"),
    (
        68,
        "SPUN_SURF",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c profile:p base:v axis:v start:v end:v start_param:f end_param:f x_axis:v scale:f",
    ),
    (
        70,
        "LIST",
        "node_id:d owner:p next:p previous:p list_type:d list_length:d block_length:d size_of_entry:d list_block:p finger_block:p finger_index:d notransmit:l",
    ),
    (74, "POINTER_LIS_BLOCK", "n_entries:d next_block:p entries:p*"),
    (79, "ATT_DEF_ID", "string:c*"),
    (80, "ATTRIB_DEF", "next:p identifier:p type_id:d actions:u8 field_names:p legal_owners:l14 fields:u*"),
    (81, "ATTRIBUTE", "node_id:d definition:p owner:p next:p previous:p next_of_type:p previous_of_type:p fields:p*"),
    (82, "INT_VALUES", "values:d*"),
    (83, "REAL_VALUES", "values:f*"),
    (84, "CHAR_VALUES", "values:c*"),
    (85, "POINT_VALUES", "values:v*"),
    (86, "VECTOR_VALUES", "values:v*"),
    (87, "AXIS_VALUES", "values:v*"),
    (88, "TAG_VALUES", "values:d*"),
    (89, "DIRECTION_VALUES", "values:v*"),
    (90, "GROUP", "node_id:d attributes_groups:p owner:p next:p previous:p type:u first_member:p"),
    (91, "MEMBER_OF_GROUP", "dummy_node_id:d owning_group:p owner:p next:p previous:p next_member:p previous_member:p"),
    (98, "UNICODE_VALUES", "values:w*"),
    (99, "FIELD_NAMES", "names:p*"),
    (100, "TRANSFORM", "node_id:d owner:p next:p previous:p rotation_matrix:f9 translation_vector:v scale:f flag:d perspective_vector:v"),
    (101, "WORLD", "assembly:p attribute:p body:p transform:p surface:p curve:p point:p alive:l attrib_def:p highest_id:d current_id:d"),
    (102, "KEY", "string:c*"),
    (124, "B_SURFACE", "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c nurbs:p data:p"),
    (
        125,
        "SURFACE_DATA",
        "original_uint:i original_vint:i extended_uint:i extended_vint:i self_int:u original_u_start:c original_u_end:c original_v_start:c original_v_end:c extended_u_start:c extended_u_end:c extended_v_start:c extended_v_end:c analytic_form_type:c swept_form_type:c spun_form_type:c blend_form_type:c analytic_form:p swept_form:p spun_form:p blend_form:p",
    ),
    (
        126,
        "NURBS_SURF",
        "u_periodic:l v_periodic:l u_degree:n v_degree:n n_u_vertices:d n_v_vertices:d u_knot_type:u v_knot_type:u n_u_knots:d n_v_knots:d rational:l u_closed:l v_closed:l surface_form:u vertex_dim:n bspline_vertices:p u_knot_mult:p v_knot_mult:p u_knots:p v_knots:p",
    ),
    (127, "KNOT_MULT", "mult:n*"),
    (128, "KNOT_SET", "knots:f*"),
    (
        133,
        "TRIMMED_CURVE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c basis_curve:p point_1:v point_2:v parm_1:f parm_2:f",
    ),
    (134, "B_CURVE", "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c nurbs:p data:p"),
    (135, "CURVE_DATA", "self_int:u analytic_form:p"),
    (
        136,
        "NURBS_CURVE",
        "degree:n n_vertices:d vertex_dim:n n_knots:d knot_type:u periodic:l closed:l rational:l curve_form:u bspline_vertices:p knot_mult:p knots:p",
    ),
    (
        137,
        "SP_CURVE",
        "node_id:d attributes_groups:p owner:p next:p previous:p geometric_owner:p sense:c surface:p b_curve:p original:p tolerance_to_original:f",
    ),
    (141, "GEOMETRIC_OWNER", "owner:p next:p previous:p shared_geometry:p"),
    (163, "HELIX_SU_FORM", "axis_pt:v axis_dir:v hand:c turns:i pitch:f gap:f tol:f"),
    (184, "HELIX_CU_FORM", "axis_pt:v axis_dir:v point:v hand:c turns:i pitch:f tol:f"),
];

/// A field of a node type as this file lays it out.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// Field name.
    pub name: String,
    /// Type letter (or, for a field the file describes itself, whatever the file wrote).
    pub ty: String,
    /// 0 a scalar, 1 variable length, else a fixed count.
    pub n: usize,
    /// Transmitted.
    pub xmt: bool,
}
/// A node type's layout in a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// The type's name.
    pub name: String,
    /// Its fields.
    pub fields: Vec<Field>,
    /// Any field of variable length.
    pub variable: bool,
}
/// What [`read_transmit`] answers.
#[derive(Debug, Clone, Default)]
pub struct Transmit {
    /// The modeller version.
    pub version: String,
    /// The schema name.
    pub schema: String,
    /// The nodes by number.
    pub xt: Xt,
    /// Count of nodes by type name.
    pub counts: Map<String, Value>,
    /// The layouts by node type, in order of first appearance.
    pub layouts: Vec<(u16, Layout)>,
    /// Where the terminator ended.
    pub end: usize,
}

/// `parseField(s)`.
pub fn parse_field(s: &str) -> Field {
    let (name, t) = s.split_once(':').unwrap_or((s, ""));
    let mut ch = t.chars();
    let ty = ch.next().map(String::from).unwrap_or_default();
    let rest: String = ch.collect();
    let n = if rest.is_empty() {
        0
    } else if rest.starts_with('*') {
        1
    } else {
        // `Number(t.slice(1))`
        let v = js::str_num(&rest);
        if v.is_finite() && v >= 0.0 { usize::try_from(v as u64).unwrap_or(usize::MAX) } else { usize::MAX }
    };
    Field { name: name.to_string(), ty, n, xmt: true }
}
/// `baseFields(type)`: the base schema's fields of a node type, or `None` when it has none.
pub fn base_fields(ty: u16) -> Option<Vec<Field>> {
    BASE.iter().find(|r| r.0 == ty).map(|r| r.2.split(' ').map(parse_field).collect())
}
fn base_name(ty: u16) -> Option<&'static str> {
    BASE.iter().find(|r| r.0 == ty).map(|r| r.1)
}

enum Sz {
    Known(usize),
    /// A name Object.prototype owns: the JS `SIZE[type]` finds a function there.
    Proto,
    No,
}
fn size_of(ty: &str) -> Sz {
    match ty {
        "u" | "c" | "l" => Sz::Known(1),
        "n" | "w" | "p" => Sz::Known(2),
        "d" => Sz::Known(4),
        "f" => Sz::Known(8),
        "i" => Sz::Known(16),
        "v" | "h" => Sz::Known(24),
        "b" => Sz::Known(48),
        "constructor"
        | "toString"
        | "valueOf"
        | "hasOwnProperty"
        | "isPrototypeOf"
        | "propertyIsEnumerable"
        | "toLocaleString"
        | "__proto__"
        | "__defineGetter__"
        | "__defineSetter__"
        | "__lookupGetter__"
        | "__lookupSetter__" => Sz::Proto,
        _ => Sz::No,
    }
}

struct Cursor<'a> {
    b: &'a [u8],
    o: usize,
}
impl Cursor<'_> {
    fn need(&self, n: usize) -> Result<(), XtError> {
        if self.o.checked_add(n).is_none_or(|e| e > self.b.len()) {
            return Err(xt_err("ccsw.err.xt_short", json!({"at": self.o})));
        }
        Ok(())
    }
    fn take(&mut self, n: usize) -> Result<&[u8], XtError> {
        self.need(n)?;
        let s = &self.b[self.o..self.o + n];
        self.o += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, XtError> {
        Ok(self.take(1)?[0])
    }
    fn i16(&mut self) -> Result<i16, XtError> {
        let s = self.take(2)?;
        Ok(i16::from_be_bytes([s[0], s[1]]))
    }
    fn u16(&mut self) -> Result<u16, XtError> {
        let s = self.take(2)?;
        Ok(u16::from_be_bytes([s[0], s[1]]))
    }
    fn i32(&mut self) -> Result<i32, XtError> {
        let s = self.take(4)?;
        Ok(i32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
    /// A double; `None` is the format's "no value".
    fn f64(&mut self) -> Result<Option<f64>, XtError> {
        let s = self.take(8)?;
        let x = f64::from_be_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]);
        if x == -3.14158e13 {
            return Ok(None);
        }
        if !x.is_finite() {
            return Err(xt_err("ccsw.err.xt_number", json!({"at": self.o - 8})));
        }
        Ok(Some(x))
    }
    /// Small indices in one short, large ones in two.
    fn ptr(&mut self) -> Result<i64, XtError> {
        let mut r = i64::from(self.i16()?);
        let mut q = 0i64;
        if r < 0 {
            q = i64::from(self.i16()?);
            r = -r;
        }
        let i = q * 32767 + r - 1;
        if i < 0 {
            return Err(xt_err("ccsw.err.xt_pointer", json!({"at": self.o})));
        }
        Ok(i)
    }
    fn str(&mut self, n: i64) -> Result<String, XtError> {
        let n = usize::try_from(n).map_err(|_| xt_err("ccsw.err.xt_short", json!({"at": self.o})))?;
        Ok(self.take(n)?.iter().map(|b| char::from(*b)).collect())
    }
    fn short(&mut self) -> Result<String, XtError> {
        let n = self.u8()?;
        self.str(i64::from(n))
    }
}

fn dbl(x: Option<f64>) -> Value {
    x.map_or(Value::Null, jv::num)
}
fn value(c: &mut Cursor, ty: &str) -> Result<Value, XtError> {
    Ok(match ty {
        "u" => json!(c.u8()?),
        "c" => Value::String(char::from(c.u8()?).to_string()),
        "l" => Value::Bool(c.u8()? != 0),
        "n" => json!(c.i16()?),
        "w" => json!(c.u16()?),
        "d" => json!(c.i32()?),
        "p" => json!(c.ptr()?),
        "f" => dbl(c.f64()?),
        "v" | "h" => {
            let (x, y, z) = (c.f64()?, c.f64()?, c.f64()?);
            if x.is_none() { Value::Null } else { json!([dbl(x), dbl(y), dbl(z)]) }
        }
        "i" => {
            let (a, b) = (c.f64()?, c.f64()?);
            json!([dbl(a), dbl(b)])
        }
        "b" => {
            let mut v = Vec::with_capacity(6);
            for _ in 0..6 {
                v.push(dbl(c.f64()?));
            }
            Value::Array(v)
        }
        _ => return Err(xt_err("ccsw.err.xt_type", json!({"type": ty}))),
    })
}

/// One field description as the file spells it (for inserted fields and for node types the base schema lacks).
fn read_field(c: &mut Cursor) -> Result<Field, XtError> {
    let name = c.short()?;
    let cls = c.u16()?;
    let n = c.ptr()?;
    let ty = if cls != 0 { "p".to_string() } else { c.short()? };
    let xmt = if n == 1 { c.u8()? != 0 } else { true };
    if matches!(size_of(&ty), Sz::No) || n > 100_000 {
        return Err(xt_err("ccsw.err.xt_schema", json!({"field": name, "type": ty})));
    }
    Ok(Field { name, ty, n: usize::try_from(n).unwrap_or(usize::MAX), xmt })
}

/// The fields of a type as this file lays them out (read where the type first appears).
fn read_layout(c: &mut Cursor, ty: u16) -> Result<(String, Vec<Field>), XtError> {
    let Some(base) = base_fields(ty) else {
        // a node type newer than the base schema: its whole description follows
        let count = usize::from(c.u8()?);
        let name = c.short()?;
        c.short()?;
        if count > MAX_FIELDS {
            return Err(xt_err("ccsw.err.xt_schema", json!({"type": ty})));
        }
        let mut fields = Vec::new();
        for _ in 0..count {
            fields.push(read_field(c)?);
        }
        return Ok((name, fields.into_iter().filter(|f| f.xmt).collect()));
    };
    let name = base_name(ty).unwrap_or("").to_string();
    let flag = c.u8()?;
    if flag == 255 {
        return Ok((name, base));
    }
    let mut fields: Vec<Field> = Vec::new();
    let mut at = 0usize;
    let mut steps = 0usize;
    loop {
        if steps > 2 * MAX_FIELDS {
            return Err(xt_err("ccsw.err.xt_schema", json!({"type": ty})));
        }
        steps += 1;
        let op = char::from(c.u8()?);
        match op {
            'Z' => break,
            'C' | 'D' => {
                let Some(b) = base.get(at) else { return Err(xt_err("ccsw.err.xt_schema", json!({"type": ty}))) };
                if op == 'C' {
                    fields.push(b.clone());
                }
                at += 1;
            }
            'I' | 'A' => {
                let f = read_field(c)?;
                if f.xmt {
                    fields.push(f);
                }
            }
            _ => return Err(xt_err("ccsw.err.xt_schema", json!({"type": ty}))),
        }
    }
    if fields.len() != usize::from(flag) {
        return Err(xt_err("ccsw.err.xt_schema", json!({"type": ty, "expected": flag, "got": fields.len()})));
    }
    Ok((name, fields))
}

fn schema_ok(s: &str) -> bool {
    // /^SCH_\d+_\d+(_\d+)?$/
    let Some(rest) = s.strip_prefix("SCH_") else { return false };
    let parts: Vec<&str> = rest.split('_').collect();
    (parts.len() == 2 || parts.len() == 3) && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// `readTransmit(bytes)`.
pub fn read_transmit(bytes: &[u8]) -> Result<Transmit, XtError> {
    let mut c = Cursor { b: bytes, o: 0 };
    if c.str(4)? != "PS\0\0" {
        return Err(xt_err("ccsw.err.xt_not_binary", json!({})));
    }
    let n = i64::from(c.u16()?);
    let version = c.str(n)?;
    let n = i64::from(c.i32()?);
    let schema = c.str(n)?;
    if !schema_ok(&schema) {
        return Err(xt_err("ccsw.err.xt_schema", json!({"schema": schema.chars().take(60).collect::<String>()})));
    }
    let parts: Vec<&str> = schema.split('_').collect();
    let embedded = parts.len() == 4;
    if embedded && parts[3] != "13006" {
        return Err(xt_err("ccsw.err.xt_base", json!({"base": parts[3]})));
    }
    if !embedded {
        return Err(xt_err("ccsw.err.xt_base", json!({"base": parts.get(2).copied().unwrap_or("")})));
    }
    c.u16()?;
    let user_size = c.i32()?;
    if !(0..=16).contains(&user_size) {
        return Err(xt_err("ccsw.err.xt_schema", json!({"userSize": user_size})));
    }
    let mut layouts: Vec<(u16, Layout)> = Vec::new();
    let mut nodes = Map::new();
    let mut counts = Map::new();
    let mut new_types = 0usize;
    loop {
        let ty = c.u16()?;
        if ty == 1 {
            c.ptr()?;
            break;
        }
        let at = match layouts.iter().position(|l| l.0 == ty) {
            Some(i) => i,
            None => {
                new_types += 1;
                if new_types > MAX_NEW_TYPES {
                    return Err(xt_err("ccsw.err.xt_schema", json!({"type": ty})));
                }
                let (name, fields) = match read_layout(&mut c, ty) {
                    Ok(l) => l,
                    Err(mut e) => {
                        if let Some(o) = e.params.as_object_mut() {
                            o.insert("nodeType".into(), json!(ty));
                        }
                        return Err(e);
                    }
                };
                let variable = fields.iter().any(|f| f.n == 1);
                layouts.push((ty, Layout { name, fields, variable }));
                layouts.len() - 1
            }
        };
        let layout = layouts[at].1.clone();
        let mut length = 0usize;
        if layout.variable {
            let l = c.i32()?;
            match usize::try_from(l) {
                Ok(v) if v <= bytes.len() => length = v,
                _ => return Err(xt_err("ccsw.err.xt_length", json!({"type": ty, "length": l}))),
            }
        }
        let i = c.ptr()?;
        let mut node = Map::new();
        node.insert("type".into(), json!(ty));
        node.insert("name".into(), json!(layout.name));
        node.insert("i".into(), json!(i));
        for f in &layout.fields {
            if f.n == 0 {
                node.insert(f.name.clone(), value(&mut c, &f.ty)?);
            } else {
                let n = if f.n == 1 { length } else { f.n };
                if let Sz::Known(s) = size_of(&f.ty) {
                    c.need(n.saturating_mul(s))?;
                }
                let mut a: Vec<Value> = Vec::new();
                for _ in 0..n {
                    a.push(value(&mut c, &f.ty)?);
                }
                let v = if f.ty == "c" { Value::String(a.iter().filter_map(Value::as_str).collect()) } else { Value::Array(a) };
                node.insert(f.name.clone(), v);
            }
        }
        for _ in 0..user_size {
            c.i32()?;
        }
        nodes.insert(i.to_string(), Value::Object(node));
        let cnt = counts.get(&layout.name).and_then(Value::as_u64).unwrap_or(0) + 1;
        counts.insert(layout.name.clone(), json!(cnt));
        if nodes.len() > MAX_NODES {
            return Err(xt_err("ccsw.err.too_big", json!({})));
        }
    }
    Ok(Transmit { version, schema, xt: Xt { nodes }, counts, layouts, end: c.o })
}

/// The base schema table as the file reader holds it: node type, name, field spec.
pub fn base_table() -> &'static [(u16, &'static str, &'static str)] {
    BASE
}

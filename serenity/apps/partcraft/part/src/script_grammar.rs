//! script-grammar.js (0.17.0) — the PartCraft script language (.pcscript) written down for text generators: `script_grammar()` gives the
//! GBNF text of the line shapes, the JSON Schema of the statements and the version; `grammar_files()` the two downloads;
//! `script_from_json(obj)` script text from an answer held to the schema. PartCraft holds no model and calls none.
//!
//! The number settings an equation may drive come from PARAM_FIELDS in the JS (every module's `registerParamField`). The Rust
//! parameter table (`params_part::FIELDS`) is a smaller, older one, so [`NUMBER_FIELDS`] holds the 0.17.0 key names per feature type
//! as the JS registers them (run under node with every registering module loaded); `tests/script_grammar_oracle.rs` compares
//! the whole grammar and schema text with the JS. When `params_part` carries the 0.17 table, `number_fields` reads it instead.

use crate::expect::EXPECT_KINDS;
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::pcscript::SCRIPT_VERSION;
use serde_json::Value;

/// Feature types, each a statement `<type> <name>`.
pub const GRAMMAR_FEATURES: [&str; 94] = [
    "sketch",
    "extrude",
    "revolve",
    "hole",
    "lpattern",
    "cpattern",
    "mirror",
    "fillet",
    "chamfer",
    "shell",
    "import",
    "addonfeature",
    "plane",
    "axis",
    "point",
    "sweep",
    "pipe",
    "loft",
    "draft",
    "form",
    "formfill",
    "patch",
    "surfloft",
    "stitch",
    "thicken",
    "offsetsurf",
    "extendsurf",
    "trimsurf",
    "gordon",
    "combine",
    "offsetbody",
    "slidepocket",
    "movebody",
    "scalebody",
    "pathpattern",
    "split",
    "separate",
    "removebody",
    "envelope",
    "cells",
    "boundaryfill",
    "web",
    "panels",
    "weld",
    "sheetbase",
    "sheetloft",
    "sheetflange",
    "sheetcontour",
    "sheetroll",
    "sheetmiter",
    "sheethem",
    "sheetjog",
    "sheetbend",
    "sheetcorner",
    "sheetseam",
    "sheetjoin",
    "sheetrip",
    "sheetform",
    "sheetgusset",
    "sheetconvert",
    "sheetflatcut",
    "sheetprojcut",
    "rib",
    "thread",
    "helix",
    "coil",
    "defeature",
    "reblend",
    "cornerrelief",
    "shape",
    "dome",
    "scaleface",
    "moveface",
    "splitface",
    "offsetface",
    "mergefaces",
    "resizehole",
    "plainthread",
    "deform",
    "boxlid",
    "cutter",
    "hardware",
    "cellgrid",
    "kerfbend",
    "lipgroove",
    "tabslot",
    "gear",
    "knurl",
    "edgeprofile",
    "emboss",
    "qrcode",
    "braille",
    "member",
    "generated",
];
/// Statements that are not features.
pub const GRAMMAR_TOP: [&str; 15] = [
    "pcscript",
    "kernel",
    "part",
    "param",
    "expect",
    "rollback",
    "drawing",
    "study",
    "material",
    "configs",
    "rules",
    "props",
    "component",
    "use",
    "end",
];
pub const GRAMMAR_ENTITIES: [&str; 7] = ["point", "line", "circle", "arc", "spline", "ellipse", "conic"];
pub const GRAMMAR_SKETCH_WORDS: [&str; 4] = ["on", "seq", "text", "pattern"];
/// Relations that join geometry (no value) and dimensions (an optional value).
pub const GRAMMAR_RELATIONS: [&str; 15] = [
    "coincident",
    "collinear",
    "horizontal",
    "vertical",
    "parallel",
    "perpendicular",
    "tangent",
    "curvature",
    "equal",
    "concentric",
    "midpoint",
    "fix",
    "symmetric",
    "offsetlink",
    "eminor",
];
pub const GRAMMAR_DIMENSIONS: [&str; 10] =
    ["distance", "hdistance", "vdistance", "radius", "diameter", "arclength", "angle", "offset", "major", "minor"];
/// The words a chain may start with (script-chain.js `CHAIN_SHAPES`).
pub const CHAIN_SHAPES: [&str; 11] =
    ["box", "cube", "cylinder", "cone", "sphere", "torus", "tube", "pyramid", "wedge", "ellipsoid", "prism"];

const BRACKET_DEPTH: usize = 4;

/// Features that cannot be opened without a sketch: they name it first.
fn needs_sketch(ty: &str) -> bool {
    matches!(ty, "extrude" | "revolve" | "hole")
}
fn is_seeded(ty: &str) -> bool {
    matches!(ty, "lpattern" | "cpattern" | "mirror")
}

pub const NUMBER_FIELDS: [(&str, &[&str]); 68] = [
    ("extrude", &["depth", "depth2", "offset", "startOffset", "taper", "taper2", "twist"]),
    ("revolve", &["angle", "startOffset"]),
    (
        "hole",
        &[
            "cboreD",
            "cboreDepth",
            "cornerU",
            "cornerV",
            "csinkD",
            "d",
            "depth",
            "farD",
            "farDepth",
            "gap",
            "nutAF",
            "nutDepth",
            "nutSink",
            "roofTip",
            "roundUpTo",
            "startOffset",
            "taper",
            "threadDepth",
            "turn",
        ],
    ),
    (
        "lpattern",
        &[
            "count",
            "count2",
            "countBack",
            "countBack2",
            "gap",
            "gap2",
            "layerSpacing",
            "layers",
            "length",
            "length2",
            "spacing",
            "spacing2",
        ],
    ),
    ("cpattern", &["angle", "count", "layerSpacing", "layers", "ringSpacing", "rings"]),
    ("fillet", &["d2", "r", "r2", "rho", "w", "weight"]),
    ("chamfer", &["angle", "d", "d2", "d3"]),
    ("shell", &["t"]),
    ("import", &["layerBoard", "layerCu", "layerMask"]),
    ("plane", &["angle", "d"]),
    ("sweep", &["scale", "taper", "twist"]),
    ("pipe", &["bend", "d", "wall"]),
    ("draft", &["angle", "angle2"]),
    ("combine", &["gap"]),
    ("offsetbody", &["d"]),
    ("slidepocket", &["gap"]),
    ("movebody", &["angle", "dx", "dy", "dz", "gap", "ox", "oy", "oz", "rx", "ry", "rz"]),
    ("scalebody", &["s", "sx", "sy", "sz"]),
    ("pathpattern", &["count", "d"]),
    ("split", &["clearance", "connD", "connL", "depth", "offset", "perFace", "pieces", "wall"]),
    ("envelope", &["margin"]),
    ("web", &["t"]),
    ("panels", &["t"]),
    (
        "weld",
        &[
            "alongD",
            "alongTurn",
            "flareFill",
            "gap",
            "height",
            "leg",
            "pitch",
            "plugDepth",
            "projDiameter",
            "projInto",
            "projLength",
            "projRing",
            "projTurn",
            "projWidth",
            "seamInset",
            "seamInto",
            "seamWidth",
            "spotCount",
            "spotDiameter",
            "spotInset",
            "spotPitch",
            "stitchLength",
            "stitchPitch",
            "studDiameter",
            "studLength",
            "tackLength",
            "width",
        ],
    ),
    ("sheetbase", &["depth", "k", "r", "t"]),
    ("sheetloft", &["k", "r", "t", "tol"]),
    ("sheetflange", &["angle", "length", "ownBa", "ownK", "reliefWidth", "upOffset"]),
    ("sheetroll", &["angle", "gap", "k", "r", "radius", "reliefWidth", "t", "unrollL", "unrollR"]),
    ("sheetmiter", &["angle", "gap", "length"]),
    ("sheethem", &["angle", "gap", "length", "r"]),
    ("sheetjog", &["angle", "offset"]),
    ("sheetbend", &["angle", "bumpCount", "bumpRadius", "bumpStep"]),
    ("sheetcorner", &["gap"]),
    ("sheetseam", &["gap", "size"]),
    ("sheetjoin", &["r"]),
    ("sheetrip", &["gap"]),
    (
        "sheetform",
        &[
            "across", "angle", "count", "depth", "diameter", "from", "height", "lean", "length", "offset", "spacing", "tabWidth", "top",
            "width",
        ],
    ),
    ("sheetgusset", &["count", "from", "reach", "spacing", "width"]),
    ("sheetconvert", &["bendR", "k", "r"]),
    ("rib", &["t"]),
    ("thread", &["clearance", "length"]),
    ("helix", &["angle", "height", "pitch", "radius", "taper", "turns"]),
    ("coil", &["angle", "blendTurns", "closedTurns", "height", "pitch", "radius", "taper", "turns", "wire"]),
    ("defeature", &["limit"]),
    ("reblend", &["size"]),
    ("cornerrelief", &["clearance", "dia"]),
    (
        "shape",
        &[
            "across",
            "angle",
            "bar",
            "bore",
            "boreSides",
            "corner",
            "diameter",
            "diameter2",
            "footFlare",
            "footFlareHeight",
            "height",
            "length",
            "radius",
            "sides",
            "start",
            "sweep",
            "top",
            "topFlare",
            "topFlareHeight",
            "topLength",
            "topWidth",
            "tubeStart",
            "tubeSweep",
            "wall",
            "width",
        ],
    ),
    ("dome", &["crown", "height"]),
    ("scaleface", &["factor", "factor2", "inner"]),
    ("moveface", &["angle", "distance", "vx", "vy", "vz", "x", "y", "z"]),
    ("offsetface", &["distance"]),
    ("resizehole", &["diameter", "moveU", "moveV"]),
    ("plainthread", &["len", "r"]),
    ("deform", &["amount", "fineness", "hi", "lo", "radius"]),
    (
        "boxlid",
        &[
            "allow",
            "angle",
            "bead",
            "clearance",
            "cord",
            "depth",
            "divider",
            "doorGap",
            "fill",
            "floor",
            "gap",
            "gasketH",
            "gasketPlay",
            "groove",
            "grooveD",
            "grooveW",
            "height",
            "labelDepth",
            "labelL",
            "labelW",
            "latchAllow",
            "latchCatch",
            "latchLength",
            "latchThick",
            "latchWidth",
            "length",
            "lugD",
            "lugH",
            "lugW",
            "magnetD",
            "magnetFit",
            "magnetT",
            "magnetTurn",
            "mountD",
            "mountDepth",
            "mountH",
            "mountHoleD",
            "pitch",
            "postD",
            "postDepth",
            "postHoleD",
            "radius",
            "ringWall",
            "skirtWall",
            "squeeze",
            "stackDepth",
            "stackGap",
            "tetherLen",
            "tetherT",
            "tetherW",
            "thick",
            "threadDepth",
            "wall",
            "width",
        ],
    ),
    ("cutter", &["edge", "edgeHeight", "height", "rim", "rimThick", "wall"]),
    (
        "hardware",
        &[
            "adACol",
            "adADia",
            "adALen",
            "adARad",
            "adASides",
            "adAWid",
            "adBCol",
            "adBDia",
            "adBLen",
            "adBRad",
            "adBSides",
            "adBWid",
            "adOffX",
            "adOffY",
            "adTurn",
            "air",
            "allow",
            "angle",
            "arm",
            "armAt",
            "ball",
            "balls",
            "bar",
            "base",
            "baseD",
            "baseT",
            "bed",
            "bedD",
            "bedW",
            "beltPitch",
            "beltT",
            "beltTeeth",
            "bend",
            "bevel",
            "bevelW",
            "boardT",
            "bore",
            "boreDepth",
            "boreTurn",
            "bossD",
            "bottom",
            "boxD",
            "boxFlat",
            "cable",
            "catchH",
            "cboreD",
            "cboreDepth",
            "cell",
            "cellWall",
            "centreDist",
            "chamfer",
            "clearance",
            "collarD",
            "collarH",
            "columns",
            "corner",
            "cornerU",
            "cornerV",
            "count",
            "cover",
            "coverLayers",
            "coverT",
            "cupDepth",
            "cupW",
            "curveR",
            "depth",
            "drFloor",
            "drWall",
            "draft",
            "earLen",
            "edgeS",
            "endLen",
            "entry",
            "fanPitch",
            "fillet",
            "first",
            "flange",
            "flangeT",
            "flankR",
            "flat",
            "fluteD",
            "flutes",
            "fold",
            "frameD",
            "frameW",
            "frontT",
            "gap",
            "gripD",
            "gripLen",
            "gripW",
            "grooveBottomW",
            "grooveDepth",
            "guard",
            "gussetSize",
            "gussetT",
            "headD",
            "headroom",
            "height",
            "hole",
            "holeD",
            "holeEdge",
            "holes",
            "holesA",
            "holesB",
            "hook",
            "hubLen",
            "hubOd",
            "keyD",
            "keyS",
            "knobD",
            "knuckle",
            "knuckles",
            "labelH",
            "labelT",
            "labelW",
            "layer",
            "lead",
            "legA",
            "legB",
            "legL",
            "legT",
            "length",
            "links",
            "lip",
            "lipD",
            "lipT",
            "lipW",
            "lobes",
            "lockCatch",
            "lockT",
            "magnetD",
            "magnetH",
            "margin",
            "mateBore",
            "mateTeeth",
            "metalGap",
            "mouth",
            "neckD",
            "notch",
            "notchD",
            "notchW",
            "nozzle",
            "od",
            "openD",
            "opening",
            "overhang",
            "overlap",
            "pegD",
            "pegLen",
            "pegTilt",
            "pieceLen",
            "pin",
            "pipe",
            "pipe2",
            "pitch",
            "pitchOffset",
            "plateH",
            "play",
            "pocket",
            "pocketTurn",
            "pointH",
            "pointW",
            "proud",
            "pullClear",
            "pullLen",
            "pullZ",
            "radius",
            "railW",
            "reach",
            "ret",
            "rib",
            "ribAngle",
            "ribH",
            "ribL",
            "ribT",
            "ribs",
            "ridge",
            "rim",
            "root",
            "ropeD",
            "rows",
            "run",
            "screwSpacing",
            "seam",
            "seatD",
            "seatFit",
            "seatW",
            "setD",
            "setH",
            "sink",
            "size",
            "skin",
            "skirt",
            "skirtH",
            "slot",
            "slotDepth",
            "slotH",
            "slotPitch",
            "slotW",
            "snap",
            "spArms",
            "spBends",
            "spBore",
            "spCamber",
            "spCurve",
            "spEnd",
            "spEye",
            "spGap",
            "spHole",
            "spHub",
            "spLength",
            "spMinGap",
            "spOuter",
            "spPitch",
            "spRing",
            "spSpan",
            "spStrip",
            "spTab",
            "spTabW",
            "spTurns",
            "spacing",
            "spacingUp",
            "splineRoot",
            "splines",
            "standoff",
            "standoffT",
            "strip",
            "stripW",
            "stud",
            "studH",
            "tagD",
            "tagT",
            "teeth",
            "thick",
            "tieT",
            "tieW",
            "tip",
            "tipH",
            "tipR",
            "tongue",
            "tongueT",
            "tongueW",
            "toothAngle",
            "toothFit",
            "toothH",
            "toothR",
            "toothW",
            "topT",
            "trDiv",
            "trFloor",
            "trHigh",
            "trL",
            "trNotchW",
            "trRest",
            "trW",
            "travel",
            "turnL",
            "vAngle",
            "vTop",
            "wall",
            "wellD",
            "wellH",
            "width",
            "wireD",
        ],
    ),
    ("cellgrid", &["angle", "depth", "margin", "pitch", "round", "rowPitch", "size", "slotLength", "wall"]),
    ("kerfbend", &["bendAngle", "gap", "kerf", "length", "radius", "rowSpacing", "skin", "slotKerf", "slotLength", "start"]),
    ("lipgroove", &["chamfer", "gap", "height", "taper", "width"]),
    ("tabslot", &["count", "gap", "length", "margin", "relief", "spacing"]),
    (
        "gear",
        &[
            "angle",
            "backlash",
            "base",
            "bore",
            "bore2",
            "boreClear",
            "boreTurn",
            "clearance",
            "crest",
            "depth",
            "flat",
            "helix",
            "inner",
            "mate",
            "module",
            "offset",
            "outer",
            "pressure",
            "rake",
            "rim",
            "roll",
            "rootR",
            "rootflat",
            "shaft",
            "spiral",
            "splineRoot",
            "splines",
            "starts",
            "teeth",
            "throat",
            "tipLand",
            "tooth",
            "width",
            "wormDia",
        ],
    ),
    ("knurl", &["chamfer", "depth", "helix", "pitch"]),
    ("edgeprofile", &["depth"]),
    ("emboss", &["angle", "depth", "shift"]),
    ("qrcode", &["angle", "depth", "size"]),
    ("braille", &["angle", "cellSpacing", "dotDia", "dotHeight", "dotSpacing", "lineSpacing", "margin", "plateHeight"]),
    (
        "member",
        &["holeD", "holeEdge", "jointMargin", "jointRadius", "jointReach", "jointT", "plateH", "plateOver", "plateT", "plateW", "rotate"],
    ),
];

/// `numberFields(type)`: the number settings an equation may drive, sorted.
pub fn number_fields(ty: &str) -> Vec<&'static str> {
    NUMBER_FIELDS.iter().find(|(t, _)| *t == ty).map_or_else(Vec::new, |(_, k)| k.to_vec())
}

fn q(s: &str) -> String {
    jv::stringify(&Value::String(s.to_string()))
}
fn alt(list: &[&str]) -> String {
    list.iter().map(|s| q(s)).collect::<Vec<_>>().join(" | ")
}
fn rule(out: &mut Vec<String>, name: &str, body: &str) {
    out.push(format!("{name} ::= {body}"));
}

// ================================================================= the grammar text

/// `gbnfText()`.
pub fn gbnf_text() -> String {
    let mut out: Vec<String> = Vec::new();
    out.push(format!(
        "# PartCraft script (pcscript {}): a grammar for a model runner that holds its output to a grammar.",
        js::num_str(SCRIPT_VERSION)
    ));
    out.push("# It holds the shape of each line: statement words, names, settings indented two spaces, and expressions".into());
    out.push(format!(
        "# with their brackets matched (nested {BRACKET_DEPTH} deep at most). An extrude, revolve or hole names its sketch first."
    ));
    out.push("# It does NOT check meaning: whether a named sketch, feature, point or parameter exists; whether a relation".into());
    out.push("# fits its geometry; the setting names and values a feature takes; a setting that is missing, given twice or".into());
    out.push("# left without its number; number ranges; function names and arguments; repeated names. PartCraft reports".into());
    out.push("# those when it opens the script.".into());
    out.push(String::new());
    let mut statements: Vec<String> = [
        "st-part",
        "st-param",
        "st-expect",
        "st-rollback",
        "st-drawing",
        "st-study",
        "st-material",
        "st-configs",
        "st-rules",
        "st-props",
        "st-component",
        "st-use",
        "st-library",
        "st-chain",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    statements.extend(GRAMMAR_FEATURES.iter().map(|k| format!("ft-{k}")));
    rule(&mut out, "root", "filler st-pcscript? st-kernel? statement+");
    rule(&mut out, "statement", &statements.join(" | "));
    out.push(String::new());
    rule(&mut out, "st-pcscript", &format!("\"pcscript\" sp \"{}\" eol", js::num_str(SCRIPT_VERSION)));
    rule(&mut out, "st-kernel", r#""kernel" sp ("exact" | "mesh") eol"#);
    rule(&mut out, "st-part", r#""part" (sp name)? eol (ind part-set eol)*"#);
    rule(&mut out, "part-set", r#""resolution" sp [0-9]+ | "units" sp "mm" | "print-clearance" sp number"#);
    rule(&mut out, "st-param", r#""param" sp pname ws "=" ws expr eol (ind "note" sp note eol)*"#);
    rule(&mut out, "st-expect", r#""expect" sp expect-kind ws expect-test eol (ind expect-set eol)*"#);
    rule(
        &mut out,
        "expect-kind",
        &EXPECT_KINDS
            .iter()
            .map(|k| if k.contains(' ') { k.split(' ').map(q).collect::<Vec<_>>().join(" sp ") } else { q(k) })
            .collect::<Vec<_>>()
            .join(" | "),
    );
    rule(
        &mut out,
        "expect-test",
        r#"("<=" | ">=" | "<" | ">") ws expr | "=" ws expr (sp "within" sp number)? | "between" sp expr ws "," ws expr"#,
    );
    rule(&mut out, "expect-set", r#""note" sp note | "id" sp [A-Za-z0-9_-]+"#);
    rule(&mut out, "st-rollback", r#""rollback" sp name eol"#);
    rule(&mut out, "st-drawing", r#""drawing" sp "json" sp jvalue eol"#);
    rule(&mut out, "st-material", r#""material" sp "json" sp jvalue eol"#);
    rule(&mut out, "st-configs", r#""configs" sp "json" sp jvalue eol"#);
    rule(&mut out, "st-rules", r#""rules" sp "json" sp jvalue eol"#);
    rule(&mut out, "st-props", r#""props" sp "json" sp jvalue eol"#);
    rule(&mut out, "st-study", r#""study" sp [a-z] [a-z0-9-]* sp "json" sp jvalue eol"#);
    rule(
        &mut out,
        "st-component",
        r#""component" sp cname (ws "(" ws (cinput (ws "," ws cinput)*)? ws ")")? eol (st-use | cfeature)+ st-end"#,
    );
    rule(&mut out, "st-end", r#""end" eol"#);
    rule(
        &mut out,
        "cinput",
        r#"pname ws "=" ws ("yes" | "no" | number (sp "in" sp number ws ".." ws number)? | cword sp "in" sp cword (ws "|" ws cword)+)"#,
    );
    rule(&mut out, "cword", r#"[A-Za-z0-9_]+"#);
    rule(&mut out, "cfeature", &GRAMMAR_FEATURES.iter().map(|k| format!("ft-{k}")).collect::<Vec<_>>().join(" | "));
    rule(
        &mut out,
        "st-use",
        r#""use" sp cname (ws "(" ws (carg (ws "," ws carg)*)? ws ")")? (ws "at" ws "(" ws vec3 ws ")")? (ws "turned" ws "(" ws vec3 ws ")")? (sp "as" sp cname)? eol (ind set-id eol)?"#,
    );
    rule(&mut out, "carg", r#"pname ws "=" ws ("yes" | "no" | expr)"#);
    rule(&mut out, "cname", r#"[A-Za-z] [A-Za-z0-9_-]*"#);
    rule(&mut out, "st-library", r#""import" sp "\"" [^"\x00-\x1F]+ ".pcscript\"" eol"#);
    out.push(String::new());
    rule(&mut out, "st-chain", r#"chain-shape (ws "|" ws chain-step)* eol"#);
    rule(&mut out, "chain-shape", &format!("({}) (chain-sep chain-size)+ (sp qstring)?", alt(&CHAIN_SHAPES)));
    rule(&mut out, "chain-sep", r#"sp | ws "," ws"#);
    rule(
        &mut out,
        "chain-step",
        r#"chain-place | "hole" sp chain-size (sp number sp number)? (sp qstring)? | ("round" | "fillet" | "bevel" | "chamfer") sp chain-size (sp chain-pick)* (sp qstring)? | "shell" sp chain-size (sp "open" (sp chain-pick)+)? (sp "out")? (sp qstring)? | ("cut" | "add" | "common") ws "(" ws chain-shape (ws "|" ws (chain-place | chain-repeat))* ws ")" (sp qstring)? | "mirror" sp [xyz] (sp qstring)? | chain-repeat (sp qstring)?"#,
    );
    rule(&mut out, "chain-place", r#""move" sp number sp number sp number | ("turn" | "scale") sp number"#);
    rule(&mut out, "chain-repeat", r#""row" sp chain-size sp chain-size (sp [xyz])? | "ring" sp chain-size (sp chain-size)?"#);
    rule(&mut out, "chain-size", r##"[^ \t|()"#,\x00-\x1F]+ | "(" ws expr ws ")""##);
    rule(&mut out, "chain-pick", r##"[^ \t|"#\x00-\x1F]+"##);
    out.push(String::new());
    for ty in GRAMMAR_FEATURES {
        if ty == "sketch" {
            rule(&mut out, "ft-sketch", "\"sketch\" sp name eol (ind (set-id | set-suppressed | sk-item) eol)*");
            continue;
        }
        let mut sets: Vec<String> = ["set-plain", "set-edge", "set-face"].iter().map(|s| s.to_string()).collect();
        if ["fillet", "chamfer", "shell"].contains(&ty) {
            sets.push("set-where".into());
        }
        let nums = number_fields(ty);
        if !nums.is_empty() {
            sets.insert(0, format!("num-{ty}"));
        }
        if is_seeded(ty) {
            sets.push("set-seeds".into());
        }
        if ty == "lpattern" {
            sets.push("set-dir".into());
        }
        if ty == "cpattern" || ty == "revolve" {
            sets.push("set-axis".into());
        }
        if ty == "mirror" {
            sets.push("set-mirror-plane".into());
        }
        let body = format!("(ind fs-{ty} eol)*");
        let first = if needs_sketch(ty) { "(ind (set-id | set-suppressed) eol)* ind \"sketch\" sp name eol " } else { "" };
        rule(&mut out, &format!("ft-{ty}"), &format!("\"{ty}\" sp name eol {first}{body}"));
        rule(&mut out, &format!("fs-{ty}"), &sets.join(" | "));
        if !nums.is_empty() {
            rule(&mut out, &format!("num-{ty}"), &format!("({}) sp \"=\" ws expr", alt(&nums)));
        }
    }
    out.push(String::new());
    rule(&mut out, "set-plain", r#"key (sp value)?"#);
    rule(&mut out, "key", r#"[A-Za-z] [A-Za-z0-9-]*"#);
    rule(&mut out, "value", r#"qstring | word | number | "json" sp jvalue"#);
    rule(&mut out, "set-id", r#""id" sp "f" [0-9]+"#);
    rule(&mut out, "set-suppressed", r#""suppressed" (sp ("yes" | "no" | "true" | "false"))?"#);
    rule(&mut out, "set-edge", r#""edge" sp facename sp facename (ws at-mod)?"#);
    rule(&mut out, "set-where", r#"("edges" | "faces") sp "where" (sp [^ \t#\x00-\x1F]+)+"#);
    rule(&mut out, "set-face", r#""face" sp facename ws at-mod"#);
    rule(&mut out, "at-mod", r#""[" ws "at" sp vec3 ws "]""#);
    rule(&mut out, "set-seeds", r#""seeds" sp name (list-sep name)+"#);
    rule(&mut out, "list-sep", r#"ws "," ws | sp"#);
    rule(&mut out, "set-dir", r#""dir" sp dir-form"#);
    rule(&mut out, "set-axis", r#""axis" sp dir-form"#);
    rule(&mut out, "dir-form", r#""line" sp name sp ident | "axis-of" sp name | "ref" sp name | "fixed" sp vec3 sp "dir" sp vec3"#);
    rule(&mut out, "set-mirror-plane", r#""plane" sp plane-form"#);
    rule(
        &mut out,
        "plane-form",
        r#""face" sp "named" sp facename | "face" sp name sp ("start" | "end" | "side" sp ident) | "plane" sp name | "fixed" sp vec3 sp "normal" sp vec3"#,
    );
    out.push(String::new());
    let mut items: Vec<String> = ["sk-on", "sk-seq", "sk-text", "sk-pattern"].iter().map(|s| s.to_string()).collect();
    items.extend(GRAMMAR_ENTITIES.iter().map(|k| format!("ent-{k}")));
    items.push("sk-relation".into());
    rule(&mut out, "sk-item", &items.join(" | "));
    rule(&mut out, "sk-on", r#""on" sp ("front" | "top" | "right" | plane-form | "json" sp jvalue)"#);
    rule(&mut out, "sk-seq", r#""seq" sp [0-9]+"#);
    rule(&mut out, "sk-text", r#""text" sp ident sp qstring sp ident sp expr sp vec2 text-mods?"#);
    rule(&mut out, "text-mods", r#"ws "[" [^\n\]]* "]""#);
    rule(&mut out, "sk-pattern", r#""pattern" sp ident sp ("linear" | "circular" | "curve") sp expr sp [^\n\[]+ text-mods?"#);
    rule(&mut out, "ent-point", r#""point" sp ident sp vec2 plain-mods?"#);
    rule(&mut out, "ent-line", r#""line" sp ident sp ident sp ident plain-mods?"#);
    rule(&mut out, "ent-circle", r#""circle" sp ident sp ident sp expr plain-mods?"#);
    rule(&mut out, "ent-arc", r#""arc" sp ident sp ident sp ident sp ident plain-mods?"#);
    rule(&mut out, "ent-spline", r#""spline" sp ident sp ("fit" | "control") (sp ident)+ spline-mods?"#);
    rule(&mut out, "ent-ellipse", r#""ellipse" sp ident sp ident sp ident sp expr ellipse-mods?"#);
    rule(&mut out, "ent-conic", r#""conic" sp ident sp ident sp ident sp ident sp expr plain-mods?"#);
    rule(&mut out, "plain-mods", r#"ws "[" ws "construction" ws "]""#);
    rule(&mut out, "spline-mods", r#"ws "[" ws spline-mod (ws ";" ws spline-mod)* ws "]""#);
    rule(
        &mut out,
        "spline-mod",
        r#""construction" | "closed" | "degree" sp expr | "weights" sp exprlist | ("a0" | "a1") sp expr | "knots" sp exprlist"#,
    );
    rule(&mut out, "ellipse-mods", r#"ws "[" ws ellipse-mod (ws ";" ws ellipse-mod)* ws "]""#);
    rule(&mut out, "ellipse-mod", r#""construction" | "arc" sp ident sp ident"#);
    let all_rel: Vec<String> = GRAMMAR_RELATIONS.iter().chain(GRAMMAR_DIMENSIONS.iter()).map(|k| format!("rel-{k}")).collect();
    rule(&mut out, "sk-relation", &format!("(label sp)? ({})", all_rel.join(" | ")));
    rule(&mut out, "label", r#"ident ":""#);
    for k in GRAMMAR_RELATIONS {
        let body = match k {
            "offsetlink" => format!("\"{k}\" refs ws \"[\" ws (rel-mod ws \";\" ws)* \"of\" sp ident (ws \";\" ws rel-mod)* ws \"]\""),
            "fix" => format!("\"{k}\" refs (ws \"[\" ws fix-mod (ws \";\" ws fix-mod)* ws \"]\")?"),
            "coincident" => format!("\"{k}\" refs (ws \"[\" ws along-mod (ws \";\" ws along-mod)* ws \"]\")?"),
            _ => format!("\"{k}\" refs rel-mods?"),
        };
        rule(&mut out, &format!("rel-{k}"), &body);
    }
    for k in GRAMMAR_DIMENSIONS {
        rule(&mut out, &format!("rel-{k}"), &format!("\"{k}\" refs (sp number | sp \"=\" ws expr)? dim-mods?"));
    }
    rule(&mut out, "refs", r#"(sp ident)+"#);
    rule(&mut out, "rel-mods", r#"ws "[" ws rel-mod (ws ";" ws rel-mod)* ws "]""#);
    rule(
        &mut out,
        "rel-mod",
        r#""side" sp ("1" | "+1" | "-1" | "none") | "ext" | "int" | "kind" sp "none" | "label" sp vec2 | "at" sp vec2"#,
    );
    rule(&mut out, "fix-mod", r#"rel-mod | "value" sp exprlist"#);
    rule(&mut out, "along-mod", r#"rel-mod | "along" sp expr"#);
    rule(&mut out, "dim-mods", r#"ws "[" ws dim-mod (ws ";" ws dim-mod)* ws "]""#);
    rule(&mut out, "dim-mod", r#"rel-mod | "driven" | ("plus" | "minus" | "upper" | "lower" | "decimals") sp expr"#);
    out.push(String::new());
    rule(&mut out, "ind", r#""  ""#);
    rule(&mut out, "sp", r#"[ \t]+"#);
    rule(&mut out, "ws", r#"[ \t]*"#);
    rule(&mut out, "eol", r#"([ \t]+ comment?)? nl filler"#);
    rule(&mut out, "filler", r#"([ \t]* comment? nl)*"#);
    rule(&mut out, "comment", r##""#" [^\x00-\x08\x0A-\x1F\x7F]*"##);
    rule(&mut out, "nl", r#""\r"? "\n""#);
    rule(&mut out, "name", r#"qstring | [A-Za-z_] [A-Za-z0-9_-]*"#);
    rule(&mut out, "pname", r#"[A-Za-z_] [A-Za-z0-9_]*"#);
    rule(&mut out, "ident", r#"[A-Za-z] [A-Za-z0-9_:-]*"#);
    rule(&mut out, "word", r#"[A-Za-z0-9_.:@~+-] [A-Za-z0-9_.:@~#+-]*"#);
    rule(&mut out, "facename", r##"[^ \t"#=,\[\]\x00-\x1F\x7F] [^ \t"=,\[\]\x00-\x1F\x7F]*"##);
    rule(&mut out, "note", r#"qstring | note-first (sp note-word)*"#);
    rule(&mut out, "note-first", r##"[^ \t"#\x00-\x1F\x7F] [^ \t\x00-\x1F\x7F]*"##);
    rule(&mut out, "note-word", r#"[^ \t#\x00-\x1F\x7F] [^ \t\x00-\x1F\x7F]*"#);
    rule(&mut out, "qstring", r#""\"" schar* "\"""#);
    rule(&mut out, "schar", r#"[^"\\\x00-\x1F\x7F] | "\\" (["\\/bfnrt] | "u" hex hex hex hex)"#);
    rule(&mut out, "hex", r#"[0-9a-fA-F]"#);
    rule(&mut out, "number", r#"[+-]? unsigned"#);
    rule(&mut out, "unsigned", r#"([0-9]+ ("." [0-9]*)? | "." [0-9]+) ([eE] [+-]? [0-9]+)? unit?"#);
    rule(&mut out, "unit", r#""mm" | "cm" | "m" | "in" | "ft" | "deg" | "rad" | " "? ("°" | "'" | "\"")"#);
    rule(&mut out, "vec2", r#"expr ws "," ws expr"#);
    rule(&mut out, "vec3", r#"expr ws "," ws expr ws "," ws expr"#);
    rule(&mut out, "exprlist", r#"expr (ws "," ws expr)*"#);
    rule(&mut out, "expr", r#"e4"#);
    for d in (0..=BRACKET_DEPTH).rev() {
        rule(&mut out, &format!("e{d}"), &format!("t{d} (ws op ws t{d})*"));
        rule(&mut out, &format!("t{d}"), &format!("(sign ws)* p{d}"));
        let body = if d > 0 {
            let dm = d - 1;
            format!("unsigned | pname (ws \"(\" ws e{dm} (ws \",\" ws e{dm})* ws \")\")? | \"(\" ws e{dm} ws \")\"")
        } else {
            "unsigned | pname".to_string()
        };
        rule(&mut out, &format!("p{d}"), &body);
    }
    rule(&mut out, "sign", r#""+" | "-" | "−" | "–""#);
    rule(
        &mut out,
        "op",
        r#""+" | "-" | "*" | "/" | "%" | "^" | "<=" | ">=" | "==" | "!=" | "<" | ">" | "−" | "–" | "×" | "·" | "÷" | "≤" | "≥" | "≠""#,
    );
    rule(&mut out, "jvalue", r#"jobject | jarray | qstring | jnumber | "true" | "false" | "null""#);
    rule(&mut out, "jobject", r#""{" ws (qstring ws ":" ws jvalue ws ("," ws qstring ws ":" ws jvalue ws)*)? "}""#);
    rule(&mut out, "jarray", r#""[" ws (jvalue ws ("," ws jvalue ws)*)? "]""#);
    rule(&mut out, "jnumber", r#""-"? ("0" | [1-9] [0-9]*) ("." [0-9]+)? ([eE] [+-]? [0-9]+)?"#);
    out.join("\n") + "\n"
}

// ================================================================= the JSON Schema

const EXPR_PATTERN: &str = "^[A-Za-z0-9_.+*/%^<>=!(), '\"°−–×·÷≤≥≠-]+$";
const IDENT_PATTERN: &str = "^[A-Za-z][A-Za-z0-9_:-]{0,40}$";
const NAME_PATTERN: &str = "^[^\\u0000-\\u001f\\u007f]{1,60}$";
const KEY_PATTERN: &str = "^[A-Za-z][A-Za-z0-9-]{0,40}$";

fn obj_of(pairs: Vec<(&str, Value)>) -> Value {
    jv::obj(pairs)
}
/// `{ ...a, ...b }`: keys of `b` replace those of `a` in place, new keys go last.
fn spread(mut a: Value, b: Vec<(&str, Value)>) -> Value {
    for (k, v) in b {
        jv::set(&mut a, k, v);
    }
    a
}
fn strv(pattern: &str) -> Value {
    obj_of(vec![("type", "string".into()), ("pattern", pattern.into())])
}
fn objv(properties: Vec<(&str, Value)>, required: &[&str], extra: Vec<(&str, Value)>) -> Value {
    spread(
        obj_of(vec![
            ("type", "object".into()),
            ("properties", obj_of(properties)),
            ("required", jv::strs(required)),
            ("additionalProperties", Value::Bool(false)),
        ]),
        extra,
    )
}
fn refv(name: &str) -> Value {
    obj_of(vec![("$ref", format!("#/$defs/{name}").into())])
}
fn strs(list: &[&str]) -> Value {
    jv::strs(list)
}
fn typ(t: &str) -> Value {
    obj_of(vec![("type", t.into())])
}
fn konst(v: Value) -> Value {
    obj_of(vec![("const", v)])
}
fn any_of(list: Vec<Value>) -> Value {
    obj_of(vec![("anyOf", Value::Array(list))])
}
fn enum_of(list: Vec<Value>) -> Value {
    obj_of(vec![("enum", Value::Array(list))])
}
fn int_range(min: f64, max: f64) -> Value {
    obj_of(vec![("type", "integer".into()), ("minimum", jv::num(min)), ("maximum", jv::num(max))])
}
fn num_range(min: f64, max: f64) -> Value {
    obj_of(vec![("type", "number".into()), ("minimum", jv::num(min)), ("maximum", jv::num(max))])
}
fn num_min(min: f64) -> Value {
    obj_of(vec![("type", "number".into()), ("minimum", jv::num(min))])
}

fn statement(kind: &str, name: Option<Value>, settings: Option<Value>, required: &[&str]) -> Value {
    let mut props = vec![("kind", konst(kind.into()))];
    if let Some(n) = name {
        props.push(("name", n));
    }
    if let Some(s) = settings {
        props.push(("settings", s));
    }
    objv(props, required, vec![])
}

/// The schema as a JSON value (`schemaObject()`).
pub fn schema_object() -> Value {
    let mut defs: Vec<(String, Value)> = Vec::new();
    let mut def = |k: &str, v: Value| defs.push((k.to_string(), v));
    def("name", strv(NAME_PATTERN));
    def("ident", strv(IDENT_PATTERN));
    def("expr", strv(EXPR_PATTERN));
    def("number_or_expr", any_of(vec![typ("number"), refv("expr")]));
    def("linked", objv(vec![("expr", refv("expr"))], &["expr"], vec![]));
    def(
        "vec3",
        obj_of(vec![("type", "array".into()), ("items", refv("number_or_expr")), ("minItems", jv::num(3.0)), ("maxItems", jv::num(3.0))]),
    );
    def(
        "edge",
        objv(
            vec![
                (
                    "faces",
                    obj_of(vec![
                        ("type", "array".into()),
                        ("items", strv("^[^\\s\"=,\\[\\]]+$")),
                        ("minItems", jv::num(2.0)),
                        ("maxItems", jv::num(2.0)),
                    ]),
                ),
                ("at", refv("vec3")),
            ],
            &["faces"],
            vec![],
        ),
    );
    def("face", objv(vec![("name", strv("^[^\\s\"=,\\[\\]]+$")), ("at", refv("vec3"))], &["name"], vec![]));
    def("plain_value", obj_of(vec![("type", strs(&["number", "boolean", "null", "string", "object", "array"]))]));
    def("kernel", statement("kernel", Some(obj_of(vec![("enum", strs(&["exact", "mesh"]))])), None, &["kind", "name"]));
    def(
        "part",
        statement(
            "part",
            Some(refv("name")),
            Some(objv(
                vec![("resolution", int_range(8.0, 512.0)), ("units", konst("mm".into())), ("printClearance", num_range(0.0, 2.0))],
                &[],
                vec![],
            )),
            &["kind"],
        ),
    );
    def(
        "param",
        statement(
            "param",
            Some(strv("^[A-Za-z_][A-Za-z0-9_]{0,39}$")),
            Some(objv(vec![("value", refv("number_or_expr")), ("note", typ("string"))], &["value"], vec![])),
            &["kind", "name", "settings"],
        ),
    );
    def(
        "expect",
        statement(
            "expect",
            Some(obj_of(vec![("enum", jv::strs(&EXPECT_KINDS))])),
            Some(objv(
                vec![
                    ("op", obj_of(vec![("enum", strs(&["<", "<=", ">", ">=", "=", "between"]))])),
                    ("value", refv("number_or_expr")),
                    ("value2", refv("number_or_expr")),
                    ("tol", num_min(0.0)),
                    ("note", typ("string")),
                    ("id", strv("^[A-Za-z0-9_-]{1,24}$")),
                ],
                &["op", "value"],
                vec![],
            )),
            &["kind", "name", "settings"],
        ),
    );
    def("rollback", statement("rollback", Some(refv("name")), None, &["kind", "name"]));
    def("drawing", statement("drawing", None, Some(typ("object")), &["kind", "settings"]));
    def("material", statement("material", None, Some(typ("object")), &["kind", "settings"]));
    def("configs", statement("configs", None, Some(typ("object")), &["kind", "settings"]));
    def("rules", statement("rules", None, Some(typ("array")), &["kind", "settings"]));
    def("props", statement("props", None, Some(typ("object")), &["kind", "settings"]));
    def("study", statement("study", Some(strv("^[a-z][a-z0-9-]{0,30}$")), Some(typ("object")), &["kind", "name", "settings"]));

    let at = |ty: &str, props: Vec<(&str, Value)>, required: &[&str]| {
        let mut p = vec![("type", konst(ty.into())), ("id", refv("ident")), ("construction", typ("boolean"))];
        p.extend(props);
        let mut req = vec!["type", "id"];
        req.extend_from_slice(required);
        // a repeated key keeps its first place, as in an object spread
        let mut o = Value::Object(serde_json::Map::new());
        for (k, v) in p {
            jv::set(&mut o, k, v);
        }
        objv_from(o, &req)
    };
    let ids = |n: f64| obj_of(vec![("type", "array".into()), ("items", refv("ident")), ("minItems", jv::num(n))]);
    def("geometry_point", at("point", vec![("x", refv("number_or_expr")), ("y", refv("number_or_expr"))], &["x", "y"]));
    def("geometry_line", at("line", vec![("p1", refv("ident")), ("p2", refv("ident"))], &["p1", "p2"]));
    def("geometry_circle", at("circle", vec![("center", refv("ident")), ("radius", refv("number_or_expr"))], &["center", "radius"]));
    def(
        "geometry_arc",
        at("arc", vec![("center", refv("ident")), ("start", refv("ident")), ("end", refv("ident"))], &["center", "start", "end"]),
    );
    def(
        "geometry_spline",
        at(
            "spline",
            vec![("mode", obj_of(vec![("enum", strs(&["fit", "control"]))])), ("points", ids(2.0)), ("closed", typ("boolean"))],
            &["mode", "points"],
        ),
    );
    def(
        "geometry_ellipse",
        at(
            "ellipse",
            vec![("center", refv("ident")), ("major", refv("ident")), ("radius", refv("number_or_expr"))],
            &["center", "major", "radius"],
        ),
    );
    def(
        "geometry_conic",
        at(
            "conic",
            vec![("start", refv("ident")), ("apex", refv("ident")), ("end", refv("ident")), ("rho", refv("number_or_expr"))],
            &["start", "apex", "end", "rho"],
        ),
    );
    let common = || vec![("refs", ids(1.0)), ("label", refv("ident")), ("side", enum_of(vec![jv::num(1.0), jv::num(-1.0)]))];
    let rel_types: Vec<&str> = GRAMMAR_RELATIONS.iter().copied().filter(|k| *k != "offsetlink").collect();
    let mut p = vec![("type", obj_of(vec![("enum", strs(&rel_types))]))];
    p.extend(common());
    def("relation", objv(p, &["type", "refs"], vec![]));
    let mut p = vec![("type", konst("offsetlink".into()))];
    p.extend(common());
    p.push(("of", refv("ident")));
    def("relation_offsetlink", objv(p, &["type", "refs", "of"], vec![]));
    let mut p = vec![("type", obj_of(vec![("enum", strs(&GRAMMAR_DIMENSIONS))]))];
    p.extend(common());
    p.extend(vec![
        ("value", num_min(0.0)),
        ("expr", refv("expr")),
        ("driven", typ("boolean")),
        ("plus", typ("number")),
        ("minus", typ("number")),
        ("upper", typ("number")),
        ("lower", typ("number")),
        ("decimals", int_range(0.0, 4.0)),
    ]);
    def("dimension", objv(p, &["type", "refs"], vec![]));

    let base = || vec![("id", strv("^f[0-9]{1,16}$")), ("suppressed", typ("boolean"))];
    let mut p = base();
    p.push(("on", obj_of(vec![("type", "string".into()), ("pattern", "^(front|top|right|(face|plane|fixed) .+)$".into())])));
    p.push((
        "geometry",
        obj_of(vec![
            ("type", "array".into()),
            ("items", any_of(GRAMMAR_ENTITIES.iter().map(|k| refv(&format!("geometry_{k}"))).collect())),
        ]),
    ));
    p.push((
        "relations",
        obj_of(vec![("type", "array".into()), ("items", any_of(vec![refv("relation"), refv("relation_offsetlink"), refv("dimension")]))]),
    ));
    def("feature_sketch", statement("sketch", Some(refv("name")), Some(objv(p, &[], vec![])), &["kind", "name"]));

    for ty in GRAMMAR_FEATURES {
        if ty == "sketch" {
            continue;
        }
        let mut props = Value::Object(serde_json::Map::new());
        for (k, v) in base() {
            jv::set(&mut props, k, v);
        }
        jv::set(&mut props, "edge", obj_of(vec![("type", "array".into()), ("items", refv("edge"))]));
        jv::set(&mut props, "face", obj_of(vec![("type", "array".into()), ("items", refv("face"))]));
        for k in number_fields(ty) {
            jv::set(&mut props, k, any_of(vec![typ("number"), typ("null"), refv("linked")]));
        }
        if needs_sketch(ty) {
            jv::set(&mut props, "sketch", refv("name"));
        }
        if is_seeded(ty) {
            jv::set(
                &mut props,
                "seeds",
                any_of(vec![
                    konst("body".into()),
                    obj_of(vec![("type", "array".into()), ("items", refv("name")), ("minItems", jv::num(1.0))]),
                ]),
            );
        }
        let settings = obj_of(vec![
            ("type", "object".into()),
            ("properties", props),
            ("required", if needs_sketch(ty) { strs(&["sketch"]) } else { strs(&[]) }),
            ("propertyNames", obj_of(vec![("pattern", KEY_PATTERN.into())])),
            ("additionalProperties", refv("plain_value")),
        ]);
        let required: &[&str] = if needs_sketch(ty) { &["kind", "name", "settings"] } else { &["kind", "name"] };
        def(&format!("feature_{ty}"), statement(ty, Some(refv("name")), Some(settings), required));
    }

    let mut kinds: Vec<String> =
        ["kernel", "part", "param", "expect", "rollback", "drawing", "material", "configs", "rules", "props", "study"]
            .iter()
            .map(|s| s.to_string())
            .collect();
    kinds.extend(GRAMMAR_FEATURES.iter().map(|k| format!("feature_{k}")));
    let mut defs_obj = serde_json::Map::new();
    for (k, v) in defs {
        defs_obj.insert(k, v);
    }
    obj_of(vec![
        ("$schema", "https://json-schema.org/draft/2020-12/schema".into()),
        ("title", format!("PartCraft script (pcscript {})", js::num_str(SCRIPT_VERSION)).into()),
        ("description", "The statements of a part script as objects, in order. It checks the shape only: it does not check that named sketches, features, points or parameters exist, that a relation fits its geometry, or that brackets in an expression match. PartCraft turns an answer held to this schema into a script and reports those when it opens it.".into()),
        ("type", "object".into()),
        (
            "properties",
            obj_of(vec![
                ("pcscript", konst(jv::num(SCRIPT_VERSION))),
                ("statements", obj_of(vec![("type", "array".into()), ("minItems", jv::num(1.0)), ("items", any_of(kinds.iter().map(|k| refv(k)).collect()))])),
            ]),
        ),
        ("required", strs(&["statements"])),
        ("additionalProperties", Value::Bool(false)),
        ("$defs", Value::Object(defs_obj)),
    ])
}

fn objv_from(properties: Value, required: &[&str]) -> Value {
    obj_of(vec![
        ("type", "object".into()),
        ("properties", properties),
        ("required", jv::strs(required)),
        ("additionalProperties", Value::Bool(false)),
    ])
}

/// `{ gbnf, schema, version }`.
pub struct ScriptGrammar {
    pub gbnf: String,
    pub schema: Value,
    pub version: f64,
}

pub fn script_grammar() -> ScriptGrammar {
    ScriptGrammar { gbnf: gbnf_text(), schema: schema_object(), version: SCRIPT_VERSION }
}

/// A downloadable grammar file.
#[derive(Debug, Clone, PartialEq)]
pub struct GrammarFile {
    pub name: &'static str,
    pub text: String,
    pub media: &'static str,
}

pub fn grammar_files() -> Vec<GrammarFile> {
    let g = script_grammar();
    vec![
        GrammarFile { name: "pcscript.gbnf", text: g.gbnf, media: "text/plain" },
        GrammarFile { name: "pcscript.schema.json", text: jv::stringify_pretty(&g.schema, 2) + "\n", media: "application/schema+json" },
    ]
}

// ================================================================= an answer held to the schema → a script
// The object is untrusted (a model wrote it): every word that reaches the script is checked or quoted, so a value can
// never start a new line, a comment or a [ ] part of its own.

const MAX_STATEMENTS: usize = 20000;
const RESERVED: [&str; 7] = ["yes", "no", "true", "false", "none", "null", "json"];

fn alnum(c: char) -> bool {
    c.is_ascii_alphanumeric()
}
fn re_ident(s: &str) -> bool {
    let n = s.chars().count();
    let mut it = s.chars();
    it.next().is_some_and(|c| c.is_ascii_alphabetic()) && n <= 41 && it.all(|c| alnum(c) || c == '_' || c == ':' || c == '-')
}
fn re_key(s: &str) -> bool {
    let n = s.chars().count();
    let mut it = s.chars();
    it.next().is_some_and(|c| c.is_ascii_alphabetic()) && n <= 41 && it.all(|c| alnum(c) || c == '-')
}
fn re_bare(s: &str) -> bool {
    let mut it = s.chars();
    it.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && it.all(|c| alnum(c) || c == '_' || c == '-')
}
fn re_word(s: &str) -> bool {
    let mut it = s.chars();
    it.next().is_some_and(|c| alnum(c) || "_.:@~+-".contains(c)) && it.all(|c| alnum(c) || "_.:@~#+-".contains(c))
}
fn re_expr(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| alnum(c) || "_.+*/%^<>=!(), '\"°−–×·÷≤≥≠-".contains(c))
}
fn re_face_name(s: &str) -> bool {
    let mut it = s.chars();
    it.next().is_some_and(|c| !(js::is_ws(c) || "\"=,[]#".contains(c))) && it.all(|c| !(js::is_ws(c) || "\"=,[]".contains(c)))
}
fn re_form(s: &str) -> bool {
    if matches!(s, "front" | "top" | "right" | "x" | "y" | "z" | "first") {
        return true;
    }
    match s.split_once(' ') {
        Some((kw, rest)) => {
            matches!(kw, "face" | "plane" | "line" | "axis-of" | "ref" | "fixed")
                && !rest.is_empty()
                && rest.chars().all(|c| !(c <= '\u{1f}' || c == '\u{7f}' || "#[]".contains(c)))
        }
        None => false,
    }
}
fn re_f_id(s: &str) -> bool {
    s.len() >= 2 && s.starts_with('f') && s.len() <= 17 && s[1..].chars().all(|c| c.is_ascii_digit())
}
fn re_expect_id(s: &str) -> bool {
    (1..=24).contains(&s.chars().count()) && s.chars().all(|c| alnum(c) || c == '_' || c == '-')
}
fn re_study(s: &str) -> bool {
    let n = s.chars().count();
    let mut it = s.chars();
    it.next().is_some_and(|c| c.is_ascii_lowercase()) && n <= 31 && it.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}
fn re_param(s: &str) -> bool {
    let n = s.chars().count();
    let mut it = s.chars();
    it.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && n <= 40 && it.all(|c| alnum(c) || c == '_')
}

fn json_text(v: &Value) -> String {
    jv::stringify(v).replace('\u{7f}', "\\u007f")
}
fn quoted(s: &str) -> String {
    jv::stringify(&Value::String(s.replace('\u{7f}', "")))
}
fn is_plain(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Object(_)))
}

/// `String(v)` of a document value (a non-finite number spells as JS does).
fn jstr(v: Option<&Value>) -> String {
    match jv::as_num(v) {
        Some(x) => js::num_str(x),
        None => js::string_of(v),
    }
}

struct Writer {
    out: Vec<String>,
    at: usize,
}

type Res<T> = Result<T, String>;

impl Writer {
    fn bad(&self, what: &str) -> String {
        t("xch.grammar.bad", &[("n", F::from(self.at + 1)), ("what", F::from(js::slice16(what, 40)))])
    }
    fn bad_v(&self, v: Option<&Value>) -> String {
        self.bad(&jstr(v))
    }
    fn name(&self, s: Option<&Value>) -> Res<String> {
        match jv::as_str(s) {
            Some(x) if !x.is_empty() => Ok(if re_bare(x) && !RESERVED.contains(&x) { x.to_string() } else { quoted(x) }),
            _ => Err(self.bad("name")),
        }
    }
    fn ident(&self, s: Option<&Value>) -> Res<String> {
        match jv::as_str(s) {
            Some(x) if re_ident(x) => Ok(x.to_string()),
            _ => Err(self.bad_v(s)),
        }
    }
    fn expr(&self, v: Option<&Value>) -> Res<String> {
        if let Some(x) = jv::as_num(v) {
            if x.is_finite() {
                return Ok(js::num_str(x));
            }
            return Err(self.bad_v(v));
        }
        match jv::as_str(v) {
            Some(s) if !js::trim(s).is_empty() && re_expr(s) => Ok(js::trim(s).to_string()),
            _ => Err(self.bad_v(v)),
        }
    }
    fn note(&self, v: Option<&Value>) -> String {
        quoted(&js::slice16(&jstr(v), 200))
    }
    fn vec(&self, a: Option<&Value>) -> Res<String> {
        let Some(list) = jv::as_arr(a) else { return Err(self.bad("at")) };
        let mut parts = Vec::new();
        for x in list {
            parts.push(self.expr(Some(x))?);
        }
        Ok(parts.join(", "))
    }
    fn face_name(&self, s: Option<&Value>) -> Res<String> {
        match jv::as_str(s) {
            Some(x) if re_face_name(x) => Ok(x.to_string()),
            _ => Err(self.bad_v(s)),
        }
    }
    fn plain_value(&self, v: Option<&Value>) -> Res<String> {
        if let Some(x) = jv::as_num(v) {
            return if x.is_finite() { Ok(js::num_str(x)) } else { Err(self.bad_v(v)) };
        }
        match v {
            Some(Value::Bool(true)) => Ok("yes".into()),
            Some(Value::Bool(false)) => Ok("no".into()),
            Some(Value::Null) => Ok("none".into()),
            Some(Value::String(s)) => {
                Ok(if re_word(s) && !RESERVED.contains(&s.as_str()) && !js::str_num(s).is_finite() && !s.starts_with('-') {
                    s.clone()
                } else {
                    quoted(s)
                })
            }
            Some(x @ (Value::Object(_) | Value::Array(_))) => Ok(format!("json {}", json_text(x))),
            _ => Err(self.bad_v(v)),
        }
    }
    fn form_value(&self, v: Option<&Value>) -> Res<String> {
        if let Some(s) = jv::as_str(v) {
            if re_form(s) || re_ident(s) {
                return Ok(s.to_string());
            }
        }
        self.plain_value(v)
    }
    /// `RegExp.test(v)` on a value that is not necessarily a string (it is read as `String(v)`).
    fn test_text(&self, v: Option<&Value>, re: fn(&str) -> bool) -> Option<String> {
        let s = jstr(v);
        if re(&s) { Some(s) } else { None }
    }

    fn sketch_lines(&mut self, s: &Value) -> Res<()> {
        if let Some(on) = s.get("on") {
            match on.as_str() {
                Some(x) if re_form(x) => self.out.push(format!("  on {x}")),
                _ => return Err(self.bad_v(Some(on))),
            }
        }
        let geo: &[Value] = jv::arr(s.get("geometry"));
        let is_point = |g: &&Value| g.get("type").and_then(Value::as_str) == Some("point");
        let ordered: Vec<&Value> = geo.iter().filter(is_point).chain(geo.iter().filter(|g| !is_point(g))).collect();
        for e in ordered {
            let ty = e.get("type");
            if !is_plain(Some(e)) || !jv::as_str(ty).is_some_and(|x| GRAMMAR_ENTITIES.contains(&x)) {
                return Err(self.bad_v(ty));
            }
            let kind = jv::as_str(ty).unwrap_or("");
            let mut mods: Vec<String> = if jv::truthy(e.get("construction")) { vec!["construction".into()] } else { vec![] };
            let mut parts = vec![kind.to_string(), self.ident(e.get("id"))?];
            match kind {
                "point" => parts.push(format!("{}, {}", self.expr(e.get("x"))?, self.expr(e.get("y"))?)),
                "line" => {
                    parts.push(self.ident(e.get("p1"))?);
                    parts.push(self.ident(e.get("p2"))?);
                }
                "circle" => {
                    parts.push(self.ident(e.get("center"))?);
                    parts.push(self.expr(e.get("radius"))?);
                }
                "arc" => {
                    for k in ["center", "start", "end"] {
                        parts.push(self.ident(e.get(k))?);
                    }
                }
                "spline" => {
                    let mode = jv::as_str(e.get("mode")).filter(|m| *m == "fit" || *m == "control");
                    let (Some(mode), Some(points)) = (mode, jv::as_arr(e.get("points"))) else { return Err(self.bad("spline")) };
                    parts.push(mode.to_string());
                    for p in points {
                        parts.push(self.ident(Some(p))?);
                    }
                    if jv::truthy(e.get("closed")) {
                        mods.push("closed".into());
                    }
                }
                "ellipse" => {
                    parts.push(self.ident(e.get("center"))?);
                    parts.push(self.ident(e.get("major"))?);
                    parts.push(self.expr(e.get("radius"))?);
                }
                _ => {
                    for k in ["start", "apex", "end"] {
                        parts.push(self.ident(e.get(k))?);
                    }
                    parts.push(self.expr(e.get("rho"))?);
                }
            }
            let tail = if mods.is_empty() { String::new() } else { format!(" [{}]", mods.join("; ")) };
            self.out.push(format!("  {}{tail}", parts.join(" ")));
        }
        for c in jv::arr(s.get("relations")) {
            let ty = c.get("type");
            let tyname = jv::as_str(ty);
            let dim = tyname.is_some_and(|x| GRAMMAR_DIMENSIONS.contains(&x));
            let refs = jv::as_arr(c.get("refs"));
            if !is_plain(Some(c)) || (!dim && !tyname.is_some_and(|x| GRAMMAR_RELATIONS.contains(&x))) || refs.is_none_or(|r| r.is_empty())
            {
                return Err(self.bad_v(ty));
            }
            let label = match c.get("label") {
                Some(l) => format!("{}: ", self.ident(Some(l))?),
                None => String::new(),
            };
            let mut ids = Vec::new();
            for r in refs.unwrap_or(&Vec::new()) {
                ids.push(self.ident(Some(r))?);
            }
            let mut line = format!("{label}{} {}", tyname.unwrap_or(""), ids.join(" "));
            if dim && c.get("expr").is_some() {
                let e = jstr(c.get("expr"));
                line.push_str(&format!(" = {}", self.expr(Some(&Value::String(e)))?));
            } else if dim && c.get("value").is_some() {
                match jv::as_num(c.get("value")).filter(|x| x.is_finite()) {
                    Some(x) => line.push_str(&format!(" {}", js::num_str(x))),
                    None => return Err(self.bad_v(c.get("value"))),
                }
            }
            let mut mods: Vec<String> = Vec::new();
            if let Some(side) = jv::as_num(c.get("side")).filter(|x| *x == 1.0 || *x == -1.0) {
                mods.push(format!("side {}", js::num_str(side)));
            }
            if tyname == Some("offsetlink") {
                mods.push(format!("of {}", self.ident(c.get("of"))?));
            }
            if dim && jv::truthy(c.get("driven")) {
                mods.push("driven".into());
            }
            if dim {
                for k in ["plus", "minus", "upper", "lower", "decimals"] {
                    if let Some(v) = c.get(k) {
                        match jv::as_num(Some(v)).filter(|x| x.is_finite()) {
                            Some(x) => mods.push(format!("{k} {}", js::num_str(x))),
                            None => return Err(self.bad_v(Some(v))),
                        }
                    }
                }
            }
            let tail = if mods.is_empty() { String::new() } else { format!(" [{}]", mods.join("; ")) };
            self.out.push(format!("  {line}{tail}"));
        }
        Ok(())
    }

    fn feature_lines(&mut self, ty: &str, s: &Value) -> Res<()> {
        if let Some(id) = s.get("id") {
            match self.test_text(Some(id), re_f_id) {
                Some(t) => self.out.push(format!("  id {t}")),
                None => return Err(self.bad_v(Some(id))),
            }
        }
        if s.get("suppressed") == Some(&Value::Bool(true)) {
            self.out.push("  suppressed".into());
        }
        if ty == "sketch" {
            return self.sketch_lines(s);
        }
        if needs_sketch(ty) {
            let n = self.name(s.get("sketch"))?;
            self.out.push(format!("  sketch {n}"));
        }
        let nums = number_fields(ty);
        let Some(entries) = s.as_object() else { return Ok(()) };
        for (k, v) in entries {
            if k == "id" || k == "suppressed" || (k == "sketch" && needs_sketch(ty)) {
                continue;
            }
            if !re_key(k) {
                return Err(self.bad(k));
            }
            if (k == "edge" || k == "face") && v.is_array() {
                for r in jv::arr(Some(v)) {
                    let head = if k == "edge" {
                        match jv::as_arr(r.get("faces")) {
                            Some(f) if f.len() == 2 => {
                                let mut names = Vec::new();
                                for x in f {
                                    names.push(self.face_name(Some(x))?);
                                }
                                Some(names.join(" "))
                            }
                            _ => None,
                        }
                    } else if is_plain(Some(r)) {
                        Some(self.face_name(r.get("name"))?)
                    } else {
                        None
                    };
                    let Some(head) = head else { return Err(self.bad(k)) };
                    let at = match r.get("at") {
                        Some(a) => format!(" [at {}]", self.vec(Some(a))?),
                        None => String::new(),
                    };
                    self.out.push(format!("  {k} {head}{at}"));
                }
                continue;
            }
            if nums.contains(&k.as_str()) && is_plain(Some(v)) && v.get("expr").is_some_and(Value::is_string) {
                let e = self.expr(v.get("expr"))?;
                self.out.push(format!("  {k} = {e}"));
                continue;
            }
            if k == "seeds" && is_seeded(ty) && v.is_array() {
                let mut names = Vec::new();
                for x in jv::arr(Some(v)) {
                    names.push(self.name(Some(x))?);
                }
                self.out.push(format!("  seeds {}", names.join(", ")));
                continue;
            }
            if (k == "dir" && ty == "lpattern")
                || (k == "axis" && (ty == "cpattern" || ty == "revolve"))
                || (k == "plane" && ty == "mirror")
            {
                let w = if v.is_null() && k == "axis" { "first".to_string() } else { self.form_value(Some(v))? };
                self.out.push(format!("  {k} {w}"));
                continue;
            }
            let w = self.plain_value(Some(v))?;
            self.out.push(format!("  {k} {w}"));
        }
        Ok(())
    }
}

/// `scriptFromJson(obj)`: script text from an answer held to the schema. A JSON string is parsed first (a text that does not
/// parse is an error: the JS throws the engine's `SyntaxError`, whose wording is not reproduced).
pub fn script_from_json(obj: &Value) -> Res<String> {
    let parsed;
    let data: &Value = match obj {
        Value::String(s) => {
            parsed = serde_json::from_str::<Value>(s).map_err(|e| format!("SyntaxError: {e}"))?;
            &parsed
        }
        o => o,
    };
    let list: Option<&Vec<Value>> = match data {
        Value::Array(a) => Some(a),
        other => other.get("statements").and_then(Value::as_array),
    };
    let Some(list) = list.filter(|l| !l.is_empty() && l.len() <= MAX_STATEMENTS) else {
        return Err(t("xch.grammar.no_statements", &[]));
    };
    let mut w = Writer { out: vec![format!("pcscript {}", js::num_str(SCRIPT_VERSION))], at: 0 };
    let empty = Value::Object(serde_json::Map::new());
    for (at, st) in list.iter().enumerate() {
        w.at = at;
        if !is_plain(Some(st)) {
            return Err(w.bad("statement"));
        }
        let kind = st.get("kind");
        let s: &Value = st.get("settings").filter(|x| x.is_object()).unwrap_or(&empty);
        w.out.push(String::new());
        let k = jv::as_str(kind);
        match k {
            Some("kernel") => {
                let n = jv::as_str(st.get("name"));
                if n != Some("exact") && n != Some("mesh") {
                    return Err(w.bad_v(st.get("name")));
                }
                w.out.push(format!("kernel {}", n.unwrap_or("")));
            }
            Some("part") => {
                let head = match st.get("name") {
                    Some(n) => format!("part {}", quoted(&jstr(Some(n)))),
                    None => "part".to_string(),
                };
                w.out.push(head);
                if let Some(r) = s.get("resolution") {
                    match jv::as_num(Some(r)).filter(|x| js::is_integer(*x)) {
                        Some(x) => w.out.push(format!("  resolution {}", js::num_str(x))),
                        None => return Err(w.bad("resolution")),
                    }
                }
                if let Some(c) = s.get("printClearance") {
                    match jv::as_num(Some(c)).filter(|x| *x >= 0.0 && *x <= 2.0) {
                        Some(x) => w.out.push(format!("  print-clearance {}", js::num_str(x))),
                        None => return Err(w.bad("printClearance")),
                    }
                }
            }
            Some("param") => {
                let name = match jv::as_str(st.get("name")) {
                    Some(n) if re_param(n) => n,
                    _ => return Err(w.bad_v(st.get("name"))),
                };
                let e = w.expr(s.get("value"))?;
                w.out.push(format!("param {name} = {e}"));
                if let Some(n) = s.get("note") {
                    let q = w.note(Some(n));
                    w.out.push(format!("  note {q}"));
                }
            }
            Some("expect") => {
                let name = jv::as_str(st.get("name")).filter(|n| EXPECT_KINDS.contains(n));
                let op = jv::as_str(s.get("op")).filter(|o| ["<", "<=", ">", ">=", "=", "between"].contains(o));
                let (Some(name), Some(op)) = (name, op) else { return Err(w.bad("expect")) };
                let right = if op == "between" {
                    format!("{}, {}", w.expr(s.get("value"))?, w.expr(s.get("value2"))?)
                } else {
                    let mut r = w.expr(s.get("value"))?;
                    if op == "=" {
                        if let Some(tol) = jv::as_num(s.get("tol")).filter(|x| x.is_finite()) {
                            r.push_str(&format!(" within {}", js::num_str(tol)));
                        }
                    }
                    r
                };
                w.out.push(format!("expect {name} {op} {right}"));
                if let Some(id) = s.get("id") {
                    match w.test_text(Some(id), re_expect_id) {
                        Some(t) => w.out.push(format!("  id {t}")),
                        None => return Err(w.bad_v(Some(id))),
                    }
                }
                if let Some(n) = s.get("note") {
                    let q = w.note(Some(n));
                    w.out.push(format!("  note {q}"));
                }
            }
            Some("rollback") => {
                let n = w.name(st.get("name"))?;
                w.out.push(format!("rollback {n}"));
            }
            Some(kk @ ("drawing" | "material" | "configs" | "rules" | "props")) => w.out.push(format!("{kk} json {}", json_text(s))),
            Some("study") => {
                let n = match jv::as_str(st.get("name")) {
                    Some(n) if re_study(n) => n,
                    _ => return Err(w.bad_v(st.get("name"))),
                };
                w.out.push(format!("study {n} json {}", json_text(s)));
            }
            Some(kk) if GRAMMAR_FEATURES.contains(&kk) => {
                let n = w.name(st.get("name"))?;
                w.out.push(format!("{kk} {n}"));
                w.feature_lines(kk, s)?;
            }
            _ => return Err(w.bad_v(kind)),
        }
    }
    Ok(w.out.join("\n") + "\n")
}

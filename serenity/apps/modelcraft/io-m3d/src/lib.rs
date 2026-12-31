//! CadCraft L3: ModelCraft's (0.5) file formats on the cc-m3d kernel — the Rust form of `io.js` (OBJ + MTL, STL, GLB /
//! glTF, Collada, DXF / DWG site plans in and DXF / DWG out, IFC4 out), `xml.js` (the strict XML reader Collada uses),
//! `strokefont.js` (the single-stroke font drawn texts become), `solids.js` (Union / Subtract / Intersect through
//! cc-manifold), `skp-import.js` (a cc-skp model → definitions), `print3d.js` (printer readiness, binary STL, 3MF) and
//! `print-mc.js` (what ModelCraft hands it), `channel-route.js` (the cable channel through a solid: the fill grid on
//! `cc_m3d`, the A* router and smoothing, the manifold cut), `mold-solid.js` (molds from a solid: the two halves with
//! keys, a pour hole and vents, or an open pouring frame through `cc-manifold`), plus the native `.modelcraft` file (`Model::to_json_string`
//! + images).
//!
//! Every function is ported one for one from the frozen 0.5 JavaScript with the same order of floating-point
//! operations, V8's number formatting ([`num`]) and `Math` functions, and is checked against it by
//! `forks/tools/iodiff.mjs` (`cadcraft-cli m3dio`): byte for byte for the writers, at zero tolerance on the model JSON
//! for the readers.
//!
//! Layering: this crate is layer 3 and so may not use cc-io-dwg or cc-io-skp (also layer 3). The DWG importer takes
//! the cc-dwg drawing model as JSON (`readDwg`'s shape, [`site::import_dwg`]), the DWG exporter returns the cc-dwg
//! model as JSON ([`cad::to_dwg_model`]) for cc-io-dwg's writer, and the SketchUp importer takes its own copy of the
//! cc-skp model shape ([`skp::SkpModel`]); `cadcraft-cli` converts between them.
//!
//! Every reader treats its input as hostile: sizes and counts are capped from the input (the JS's own limits:
//! 2 million vertices / faces / line pieces, 5 million XML elements, 200 000 node visits), offsets are checked,
//! recursion is bounded (glTF and Collada nodes 64 deep, blocks 16 deep, definitions 32 deep), and nothing panics.

#![forbid(unsafe_code)]
#![deny(clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// `!(x > y)` is how the JS says "not greater, or NaN": kept as written for parity.
#![allow(clippy::neg_cmp_op_on_partial_ord)]
// ids and counts are JS numbers (f64) by design
#![allow(clippy::cast_precision_loss)]

#[allow(unused_imports)]
pub mod abc;
pub mod cad;
pub mod channel_route;
pub mod collada;
pub mod dm3_archive;
pub mod dm3_cdt;
pub mod dm3_geom;
pub mod dm3_import;
pub mod dm3_objects;
pub mod dm3_read;
pub mod dm3_tess;
pub mod dm3_write;
pub mod exr_read;
pub mod fbx_export;
pub mod fbx_import;
pub mod fbx_parse;
pub mod fbx_write;
pub mod formats_small;
pub mod gif_read;
pub mod gltf;
pub mod gltf_import;
pub mod gltf_read;
pub mod gltf_write;
pub mod gridbin_bool;
pub mod i18n;
pub mod ifc;
pub mod ifc_graft;
pub mod inflate;
pub mod jsx;
pub mod limit_colors;
pub mod mesh_writers;
pub mod meshfmt_import;
pub mod meshimp;
pub mod meshunit;
pub mod meshup;
pub mod mold_solid;
pub mod nametag;
pub mod nastran;
pub mod nastran_io;
pub mod native;
pub mod num;
pub mod nurbs_engine;
pub mod nurbs_from3dm;
pub mod obj;
pub mod obj_export;
pub mod obj_mtl;
pub mod pbr;
pub mod pdf_font;
pub mod ply;
pub mod print3d;
pub mod print_cage;
pub mod print_geom;
pub mod print_hollow;
pub mod print_job;
pub mod print_repair;
pub mod print_solid;
pub mod print_split;
pub mod print_spools;
pub mod print_supports;
pub mod printmc;
pub mod printprep;
pub mod sc_eval;
pub mod sc_import;
pub mod section_layers;
pub mod sheet_export;
pub mod sheet_pdf;
pub mod site;
pub mod site_ent;
pub mod skp;
pub mod solids;
pub mod step_csg;
pub mod step_geom;
pub mod step_import;
pub mod step_part21;
pub mod step_read;
pub mod step_rec;
pub mod step_tess;
pub mod stl;
pub mod strokefont;
pub mod support_rib;
pub mod swept;
pub mod text3d;
pub mod tga;
pub mod threedxml;
pub mod tool_tray_solid;
pub mod util;
pub mod view_cut;
pub mod view_dxf;
pub mod view_hatch;
pub mod view_pdf;
pub mod view_svg;
pub mod woodjoint_solid;
pub mod xml;

pub use cc_m3d::{Error, Res};

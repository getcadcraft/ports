//! CadCraft L2: the drafting geometry kernel — the Rust form of the CadCraft app's (0.5) geom.js, dims.js,
//! dimstyle.js, units.js, walk.js, font.js, leader.js, linetypes.js and hatch.js (patterns), and arrays.js
//! (associative arrays: the numbers, the item placement, the source and array blocks; CAD-014).
//!
//! Each function is ported one for one (same math, same order of floating-point operations, JS `Math.hypot` /
//! `Math.round` / `toFixed` semantics from `cc_cad::js`) and checked against the frozen JS by
//! `forks/tools/gdiff.mjs` (`cadcraft-cli cadgeom`).
//!
//! Units: drawing units, Y up, angles in radians. Primitives ([`geom::Prim`]): `L` segments and `A` arcs (CCW a0 →
//! a1); every entity breaks down into them ([`geom::prims`]).
//!
//! hatch.js `boundaryAt` (HATCH pick-inside) is [`hatch::boundary_at`] since M4.10. walk clips XCLIP'd references and reports pictures (M4.18–M4.19). Not ported: add-on grip
//! and name hooks, the per-entity caches (textLayout / dimGeometry / hatchLines are recomputed: pure functions).
//! Where the JS throws on a malformed object (a dimension without its points, a multileader without points), the
//! Rust returns an empty result instead.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing
)]
// `!(x > y)` is how the JS says "not greater, or NaN": kept as written for parity.
#![allow(clippy::neg_cmp_op_on_partial_ord)]
// flat [x, y, x, y, …] loops read pairwise, as the JS loops do
#![allow(clippy::chunks_exact_to_as_chunks)]

pub mod acis_plan;
pub mod anno_scale_cad;
pub mod anno_scale_lists;
pub mod annoscale;
pub mod api_layers;
#[allow(unused_imports)]
pub mod arrays;
pub mod audit;
pub mod autocomplete;
pub mod bestfit;
pub mod bidi;
pub mod bidi_text;
pub mod block_box;
pub mod blockforms;
pub mod blockmatch;
pub mod blockparams;
pub mod blockparams_parts;
pub mod blockplace;
pub mod bomzones;
pub mod boundarycut;
pub mod boundarycut_faces;
pub mod boxjoint;
pub mod chamfernote;
pub mod clearance;
pub mod clip_cad;
pub mod clip_geom;
pub mod cmdnames;
pub mod conic;
pub mod corners;
pub mod decimalcomma;
pub mod dimbreak;
pub mod dimjog;
pub mod dimkinds;
pub mod dimrebuild;
pub mod dims;
pub mod dimspace;
pub mod dimstyle;
pub mod display;
pub mod draft_small;
pub mod drawing_content;
pub mod dyn_eval;
pub mod earcut;
pub mod edit;
pub mod edit_depth;
pub mod fcf;
pub mod fills_store;
pub mod font;
pub mod fx_cad;
pub mod geom;
pub mod geom2d;
pub mod geom_snap;
pub mod geomclean;
pub mod glyph_paths;
pub mod hatch;
pub mod hatch_gradient;
pub mod hatch_real;
pub mod hatch_tiles;
pub mod hatch_tiles_pdf;
pub mod hatch_trim;
pub mod holenote;
pub mod ifc_link;
pub mod ix;
pub mod jsmath;
pub mod layermove;
pub mod leader;
pub mod legacy_text;
pub mod linetypes;
pub mod linfile;
pub mod lisp_curve;
pub mod materials;
pub mod mleaderstyle;
pub mod mline_copy;
pub mod mline_edit;
pub mod mtext;
pub mod mtext_draw;
pub mod mtext_edit;
pub mod newtemplate;
mod nfd;
pub mod outlines;
pub mod parity;
pub mod pdf_emit;
pub mod pdf_vector;
pub mod pdfimport_curves;
pub mod pdfimport_fills;
pub mod pick;
pub mod plan2d_walls;
pub mod pline_grips;
pub mod plot_tile_grid;
pub mod qrencode;
pub mod region2d;
pub mod revcloud_scale;
pub mod shx;
pub mod shx_lib;
pub mod shx_text;
pub mod snapcycle;
pub mod splarcs;
pub mod spline;
pub mod spline_cmd;
pub mod standards;
pub mod tables;
pub mod tables_cad;
pub mod tables_cmd;
pub mod tables_doc;
pub mod tables_rec;
pub mod tcircle;
pub mod text_layout;
pub mod text_para;
pub mod textrecover;
pub mod textstyles;
pub mod thermo;
pub mod thermo_activity;
pub mod thermo_data;
pub mod thermo_eos;
pub mod tx;
pub mod ucat;
pub mod ucsicon;
pub mod units;
pub mod vectorfx;
pub mod vplayerovr;
pub mod walk;
pub mod walk_more;
pub mod walls_cut;
pub mod walls_joins;
pub mod walls_tools;
pub mod wipeout;
pub mod wrap_outline;
pub mod xclip;
pub mod xrec;

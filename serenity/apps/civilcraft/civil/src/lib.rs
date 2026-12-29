//! CadCraft L2: CivilCraft's engine — the Rust form of the DOM-free modules of CivilCraft 0.5
//! (`public_html/assets/apps/civilcraft/dev/`), one module per JS file, the same floating-point order, checked
//! against the frozen JS at zero tolerance by `forks/tools/cvdiff.mjs` (`cadcraft-cli civil <script.json>`).
//!
//! Units: a project is in US survey feet or metres; every coordinate, elevation and length is in that unit; x =
//! easting, y = northing, z = elevation. Large (survey) coordinates are handled the way the JS handles them: a TIN
//! works in local coordinates relative to its floored minimum corner ([`tin`]), so state-plane and UTM values keep
//! their precision.
//!
//! - [`units`], [`points`], [`tin`] (+ [`delaunator`], [`predicates`]), [`alignment`], [`profile`] …
//! - [`script`]: the call-script runner behind `cadcraft-cli civil` and the parity harness.
//!
//! Where the JS relies on the engine (a typed array read at NaN, V8's sort on an inconsistent comparator) the
//! difference is written next to the code as a "Spec gap".

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// `!(x > y)` is how the JS says "not greater, or NaN": kept as written for parity.
#![allow(clippy::neg_cmp_op_on_partial_ord, clippy::nonminimal_bool)]
// counts become JS numbers (f64) by design
#![allow(clippy::cast_precision_loss)]
// the JS's nested shapes (closures over typed parts) are kept as they are
#![allow(clippy::type_complexity)]

pub mod adjust;
pub mod alignment;
pub mod apply_draft;
pub mod apply_pc;
pub mod asbuilt;
pub mod civil_agent;
pub mod civil_agent_more;
pub mod clip;
pub mod cloud_types;
pub mod contour_smooth;
pub mod coord_grid;
pub mod corridor;
pub mod corridor_objects;
pub mod corridor_parts;
pub mod curve_return;
pub mod cutfill_3d;
pub mod delaunator;
pub mod desckeys;
pub mod design_points;
pub mod detention;
pub mod drawing;
pub mod drawing_arcs;
pub mod drive;
pub mod e57;
pub mod earthwork;
pub mod eg_agent;
pub mod element_scene;
pub mod element_styles;
pub mod element_styles_data;
pub mod erosion;
pub mod extra_surfaces;
pub mod feature_groups;
pub mod feature_quick;
pub mod feature_templates_17;
pub mod featureline;
pub mod featureline_arc;
pub mod featureline_edit;
pub mod featureline_pi;
pub mod geo;
pub mod geo_run;
pub mod geo_run_pit_link;
pub mod geotech;
pub mod gis_analysis;
pub mod gis_poly;
pub mod gis_run;
pub mod gis_state;
pub mod gis_symbology;
pub mod gis_table;
pub mod grading;
pub mod grading_runs;
pub mod gridding;
pub mod ground_classify;
pub mod ground_surface;
pub mod hardscape;
pub mod hydro;
pub mod i18n;
pub mod ifc_civil_corridors;
pub mod ifc_civil_model;
pub mod ifc_civil_networks;
pub mod ifc_civil_site;
pub mod ifc_native;
pub mod inlet;
pub mod intersection;
pub mod intersection_corridor;
pub mod intersection_project;
pub mod issues;
pub mod js;
pub mod junction;
pub mod junction_corner;
pub mod landbook;
pub mod landscape_glb;
pub mod landscape_grade;
pub mod landscape_grade_items;
pub mod landscape_irrigation;
pub mod landscape_planting;
pub mod line_limits;
pub mod masshaul;
pub mod massing;
pub mod massing_options;
pub mod massing_shape;
pub mod measure_tools;
pub mod mining;
pub mod model_cut;
pub mod offset_alignment;
pub mod pad_edit;
pub mod parcel_styles;
pub mod parcels;
pub mod parking;
pub mod parking_apply;
pub mod parking_regions;
pub mod paving_patterns;
pub mod pipes;
pub mod pipes_edit;
pub mod pit_geom;
pub mod plan_tables;
pub mod plant_labels;
pub mod platform;
pub mod point_controls;
pub mod point_create;
pub mod point_create_geo;
pub mod point_edit;
pub mod point_groups;
pub mod point_markers;
pub mod point_table;
pub mod pointcloud;
pub mod pointcloud_info;
pub mod pointcloud_load;
pub mod pointcloud_scan;
pub mod points;
pub mod powerline_don;
pub mod powerline_library;
pub mod powerline_model;
pub mod powerline_obstacles;
pub mod powerline_outputs;
pub mod powerline_pack;
pub mod powerline_sag;
pub mod powerline_underground;
pub mod predicates;
pub mod profile;
pub mod profile_snap;
pub mod profiles;
pub mod project;
pub mod pv;
pub mod pv_shade;
pub mod pv_string;
pub mod pv_yield;
pub mod rail;
pub mod rail_checks;
pub mod rail_clearance;
pub mod rail_standard;
pub mod rail_turnouts;
pub mod rain;
pub mod ref_bundle;
pub mod river;
pub mod river_solve;
pub mod river_structures;
pub mod roadstd;
pub mod route;
pub mod rulesets;
pub mod scanstart_place;
pub mod script;
pub mod script_contour;
pub mod script_gis;
pub mod script_grid;
pub mod script_ground;
pub mod script_mass;
pub mod script_merge;
pub mod script_modelcut;
pub mod script_ops;
pub mod script_ops2;
pub mod script_platform;
pub mod script_poly;
pub mod script_se;
pub mod script_sides;
pub mod script_survey;
pub mod script_terrain;
pub mod script_terrains;
pub mod script_unit;
pub mod script_volume;
pub mod sections;
pub mod sewer;
pub mod sides;
pub mod sides_ui;
pub mod site3d;
pub mod site3d_clip;
pub mod site3d_corridor_body;
pub mod site3d_design;
pub mod site3d_ext;
pub mod site3d_input;
pub mod site3d_landscape;
pub mod site3d_rail;
pub mod site3d_solar_pit;
pub mod site3d_templates;
pub mod sitelink_civil;
pub mod siteplan_set;
pub mod siteplan_words;
pub mod snap;
pub mod solar;
pub mod solar_run;
pub mod solve_why;
pub mod staking;
pub mod station_offset;
pub mod sunhours;
pub mod superelev;
pub mod surface_edit;
pub mod surface_merge;
pub mod surface_volume;
pub mod survey;
pub mod survey_tools;
pub mod swept;
pub mod target_lines;
pub mod team_lines;
pub mod telecom;
pub mod templates;
pub mod terrain_clipped;
pub mod terrain_filters;
pub mod terrain_objects;
pub mod terrain_regions;
pub mod terrain_section;
pub mod terrain_templates;
pub mod terrains;
pub mod tin;
pub mod traverse;
pub mod turnout;
pub mod unit_prefs;
pub mod unit_table;
pub mod units;
pub mod units_length;
pub mod utilnet;
pub mod water;
pub mod water_objects;
pub mod wind_abl;
pub mod xref;
pub mod zoning;

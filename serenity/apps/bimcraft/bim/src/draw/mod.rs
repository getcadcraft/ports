//! BimCraft's building tools (CadCraft 0.5 part 3, track BM; `model-*.js`, `new-model.js`, `ifc-edit.js`, the parts of
//! `res-roof.js` / `res-skeleton.js` the Roof tool uses), one for one with the frozen JS, writing through cc-ifc's
//! IfcAPI ([`crate::wapi`]). No DOM, no clock, no randomness of their own: GlobalIds come from the model's seeded
//! [`crate::wapi::Rand`], dates from the caller.

pub mod arc_write;
pub mod clip;
pub mod clipjob;
pub mod cut_priority;
pub mod cutters_model;
pub mod editor;
pub mod job;
pub mod joins_model;
pub mod levels;
pub mod m;
pub mod newmodel;
pub mod niche_recess;
pub mod opening_heads;
pub mod openings;
pub mod ops;
pub mod pdf;
pub mod place;
pub mod plan;
pub mod res;
pub mod rescounter;
pub mod reselec;
pub mod resfound;
pub mod resframe;
pub mod resground;
pub mod resops;
pub mod ressheets;
pub mod resstair;
pub mod restakeoff;
pub mod resterrain;
pub mod resviews;
pub mod roof;
pub mod rooms;
pub mod section_cut_priority;
pub mod schedule;
pub mod sheetjob;
pub mod skeleton;
pub mod slabs;
pub mod tools;
pub mod tr;
pub mod units;
pub mod wall_adopt;
pub mod wall_adopt_shape;
pub mod qty_rules;
pub mod wall_assemblies;
pub mod wall_geom;
pub mod wall_host;
pub mod wall_model;
pub mod wall_outlines;
pub mod wall_shape;
pub mod wall_stack;
pub mod wall_taper;
pub mod walls;
pub mod writer;

//! The formula engine of `tables/formula.js` and `worksheet/worksheet.js` (the same files in BimCraft, TakeoffCraft and MarkupCraft, 0.17.0):
//! the expression parser, the unit-checked formula columns and the JSON helpers they use. A copy of the TakeoffCraft port (that crate is
//! not a dependency of this one), tested here by `tests/fp21b5_formula.rs` with the same expected values (taken from the JavaScript under node).

pub mod jv;
pub mod tables_formula;
pub mod worksheet;

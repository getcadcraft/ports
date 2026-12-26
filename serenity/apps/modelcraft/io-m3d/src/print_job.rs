//! print-job.js — Check for 3D printing in the page's worker pool (FX.641): `printCheckJob({positions, indices, colors, bed})`
//! runs print3d.js `printCheck` with the printer bed.
//!
//! Spec gap: `print_check` has no `progress` / `cancelled` hooks in this port, so the job's `ctx.progress` and
//! `ctx.cancelled` (the page's progress bar and its Stop button) have no counterpart; `groups` is not carried by [`Mesh`].

use crate::print3d::{CheckOpts, Mesh, Report, print_check};

/// `printCheckJob(mesh, bed)` → the print3d report.
pub fn print_check_job(mesh: &Mesh, bed: Option<[f64; 3]>) -> Report {
    print_check(mesh, &CheckOpts { bed, ..CheckOpts::default() })
}

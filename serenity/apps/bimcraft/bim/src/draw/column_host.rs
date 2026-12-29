//! The columns of the model for the wall dimensions: wall-dim-holds.js reads a level's columns (`readColumns`, a dimension's column
//! reference measures to a column's middle) and moves one with `remakeColumn` (a column that follows a dimension). [`ModelColumns`] is the
//! [`ColumnHost`] of wall_dim_refs.rs that does both through model_columns.rs; [`NoColumns`](crate::draw::wall_dim_refs::NoColumns) is the
//! host of a model that has none.

use cc_io_ifc::model::Id;

use crate::api::{JsErr, R};
use crate::draw::model_columns::{read_columns, remake_column};
use crate::draw::wall_dim_refs::{ColRef, ColumnHost};
use crate::draw::writer::W;

/// `readColumns` / `remakeColumn` of model-columns.js as the dimension code's column host.
pub struct ModelColumns;

impl ColumnHost for ModelColumns {
    fn read_columns(&mut self, w: &mut W<'_>, storey: Id) -> R<Vec<ColRef>> {
        Ok(read_columns(w, Some(storey))?.into_iter().map(|c| ColRef { guid: c.guid.unwrap_or_default(), at: c.at, id: c.id }).collect())
    }
    /// `remakeColumn(w, { ...c, at })`: the column as it is read now, made again at `at`
    fn remake_column(&mut self, w: &mut W<'_>, c: &ColRef, at: [f64; 2]) -> R<()> {
        let mut col = read_columns(w, None)?
            .into_iter()
            .find(|x| x.guid.as_deref() == Some(c.guid.as_str()))
            .ok_or_else(|| JsErr("Cannot read properties of undefined (reading 'at')".into()))?;
        col.at = at;
        remake_column(w, &col)?;
        Ok(())
    }
}

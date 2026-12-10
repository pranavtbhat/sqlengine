use std::sync::{Arc, Mutex};

use common::ExecutionResult;

use crate::{Error, ExecutionContext, Result, RowIterator, TableRowIterator};

pub(crate) fn execute_select(
    ctx: &mut ExecutionContext<'_>,
    sel: &sema::Select,
) -> Result<ExecutionResult> {
    let db = ctx.current_db.as_ref().ok_or(Error::NoDatabaseSelected)?;
    let table = Arc::clone(
        db.tables
            .get(&sel.table)
            .ok_or_else(|| Error::TableNotFound(sel.table.clone()))?
            .value(),
    );

    let mut iterator = make_iterator(sel, &table);
    let result = iterator.coalesce()?;
    Ok(ExecutionResult::Table(Arc::new(result)))
}

fn make_iterator<'a>(
    _sel: &sema::Select,
    root: &'a Mutex<data::Table>,
) -> Box<dyn RowIterator + 'a> {
    Box::new(TableRowIterator::new(root))
}

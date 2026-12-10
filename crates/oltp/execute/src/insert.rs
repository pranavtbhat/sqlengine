use common::ExecutionResult;
use data::Record;

use crate::{Error, ExecutionContext, Result};

pub(crate) fn execute_insert(
    ctx: &mut ExecutionContext<'_>,
    ins: &sema::Insert,
) -> Result<ExecutionResult> {
    let db = ctx.current_db.as_ref().ok_or(Error::NoDatabaseSelected)?;
    let table_lock = db
        .tables
        .get(&ins.table)
        .ok_or_else(|| Error::TableNotFound(ins.table.clone()))?;
    let table_schema = db
        .schema
        .tables
        .get(&ins.table)
        .ok_or_else(|| Error::TableNotFound(ins.table.clone()))?;

    let mut table = table_lock.lock().unwrap();
    for row in &ins.rows {
        let record = if ins.columns.is_empty() {
            Record::new(row.clone())
        } else {
            let mut values = Record::new_with_defaults(&table_schema).values().to_vec();
            for (col_name, val) in ins.columns.iter().zip(row) {
                let col_idx = table_schema
                    .columns
                    .iter()
                    .position(|c| &c.name == col_name)
                    .ok_or_else(|| Error::TableNotFound(ins.table.clone()))?;
                values[col_idx] = val.clone();
            }
            Record::new(values)
        };
        table.push_validated(record)?;
    }

    Ok(ExecutionResult::Ok)
}

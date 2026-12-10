mod insert;
mod query;

use std::sync::{Arc, Mutex, MutexGuard};

use common::ExecutionResult;
use dashmap::DashMap;
use data::{Record, Table as DataTable, Value};
use oltp_common::Db;
use schema::{Column, DataType, Schemas, Table};
use std::iter::Iterator;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database `{0}` does not exist")]
    DatabaseNotFound(String),
    #[error("database `{0}` already exists")]
    DatabaseAlreadyExists(String),
    #[error("no database selected")]
    NoDatabaseSelected,
    #[error("table `{0}` already exists")]
    TableAlreadyExists(String),
    #[error("table `{0}` does not exist")]
    TableNotFound(String),
    #[error("validation error: {0}")]
    Validation(#[from] data::ValidationError),
}

pub type Result<T> = std::result::Result<T, Error>;

pub struct ExecutionContext<'a> {
    pub current_db: &'a mut Option<Arc<Db>>,
    pub dbs: Arc<DashMap<String, Arc<Db>>>,
    pub schemas: Arc<Schemas>,
}

pub async fn execute(
    ctx: &mut ExecutionContext<'_>,
    stmt: &sema::Statement,
) -> Result<ExecutionResult> {
    match stmt {
        sema::Statement::Use(u) => {
            let db = ctx
                .dbs
                .get(&u.db)
                .ok_or_else(|| Error::DatabaseNotFound(u.db.clone()))?;
            *ctx.current_db = Some(Arc::clone(db.value()));
            Ok(ExecutionResult::Ok)
        }
        sema::Statement::CreateDatabase(db) => {
            if !db.if_not_exists && ctx.dbs.contains_key(&db.name) {
                return Err(Error::DatabaseAlreadyExists(db.name.clone()));
            }
            let schema_db = Arc::clone(
                ctx.schemas
                    .0
                    .entry(db.name.clone())
                    .or_insert_with(|| Arc::new(schema::Db::new(&db.name)))
                    .value(),
            );
            ctx.dbs
                .entry(db.name.clone())
                .or_insert_with(|| Arc::new(Db::new(schema_db)));
            Ok(ExecutionResult::Ok)
        }
        sema::Statement::CreateTable(ct) => {
            let db = ctx.current_db.as_ref().ok_or(Error::NoDatabaseSelected)?;
            if !ct.if_not_exists && db.tables.contains_key(&ct.name) {
                return Err(Error::TableAlreadyExists(ct.name.clone()));
            }
            let table_schema = Arc::clone(
                db.schema
                    .tables
                    .entry(ct.name.clone())
                    .or_insert_with(|| {
                        Arc::new(Table {
                            name: ct.name.clone(),
                            columns: ct.columns.clone(),
                        })
                    })
                    .value(),
            );
            db.tables
                .entry(ct.name.clone())
                .or_insert_with(|| Arc::new(Mutex::new(DataTable::new(table_schema))));
            Ok(ExecutionResult::Ok)
        }
        sema::Statement::DropTable(dt) => {
            let db = ctx.current_db.as_ref().ok_or(Error::NoDatabaseSelected)?;
            if db.tables.remove(&dt.name).is_none() {
                return Err(Error::TableNotFound(dt.name.clone()));
            }
            db.schema.tables.remove(&dt.name);
            Ok(ExecutionResult::Ok)
        }
        sema::Statement::ShowDatabases => {
            let output_schema = Arc::new(Table {
                name: "databases".to_string(),
                columns: vec![
                    Column {
                        idx: 0,
                        name: "database".to_string(),
                        r#type: DataType::Text,
                        options: vec![],
                    },
                    Column {
                        idx: 1,
                        name: "tables".to_string(),
                        r#type: DataType::Text,
                        options: vec![],
                    },
                ],
            });
            let mut result_table = DataTable::new(output_schema);
            let mut dbs: Vec<_> = ctx
                .dbs
                .iter()
                .map(|entry| {
                    let db = entry.value();
                    let mut tables: Vec<String> =
                        db.tables.iter().map(|t| t.key().clone()).collect();
                    tables.sort();
                    (db.schema.name.clone(), tables.join(", "))
                })
                .collect();
            dbs.sort_by(|a, b| a.0.cmp(&b.0));

            for (db_name, tables_str) in dbs {
                result_table.push_validated(Record::new(vec![
                    Value::Text(db_name),
                    Value::Text(tables_str),
                ]))?;
            }

            Ok(ExecutionResult::Table(Arc::new(result_table)))
        }
        sema::Statement::ShowTables => {
            let db = ctx.current_db.as_ref().ok_or(Error::NoDatabaseSelected)?;
            let output_schema = Arc::new(Table {
                name: "tables".to_string(),
                columns: vec![
                    Column {
                        idx: 0,
                        name: "name".to_string(),
                        r#type: DataType::Text,
                        options: vec![],
                    },
                    Column {
                        idx: 1,
                        name: "type".to_string(),
                        r#type: DataType::Text,
                        options: vec![],
                    },
                    Column {
                        idx: 2,
                        name: "columns".to_string(),
                        r#type: DataType::Text,
                        options: vec![],
                    },
                ],
            });
            let mut result_table = DataTable::new(output_schema);
            let mut tables: Vec<_> = db
                .schema
                .tables
                .iter()
                .map(|entry| {
                    let table = entry.value();
                    let cols = table
                        .columns
                        .iter()
                        .map(|c| c.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    (table.name.clone(), cols)
                })
                .collect();
            tables.sort_by(|a, b| a.0.cmp(&b.0));

            for (table_name, cols) in tables {
                result_table.push_validated(Record::new(vec![
                    Value::Text(table_name),
                    Value::Text("BASE TABLE".to_string()),
                    Value::Text(cols),
                ]))?;
            }

            Ok(ExecutionResult::Table(Arc::new(result_table)))
        }
        sema::Statement::Insert(ins) => insert::execute_insert(ctx, ins),
        sema::Statement::Select(sel) => query::execute_select(ctx, sel),
    }
}

pub trait RowIterator: Iterator<Item = Result<Record>> {
    fn schema(&self) -> Arc<schema::Table>;

    fn coalesce(&mut self) -> Result<DataTable> {
        let mut table = DataTable::new(self.schema());
        for record in self {
            table.push_validated(record?)?;
        }
        Ok(table)
    }
}

pub(crate) struct TableRowIterator<'a> {
    schema: Arc<schema::Table>,
    inner: Option<MutexGuard<'a, data::Table>>,
    cursor: usize,
}

impl<'a> TableRowIterator<'a> {
    pub fn new(table: &'a Mutex<data::Table>) -> Self {
        let guard = table.lock().unwrap();
        let schema = Arc::clone(guard.schema());
        Self {
            schema,
            inner: Some(guard),
            cursor: 0,
        }
    }
}

impl Iterator for TableRowIterator<'_> {
    type Item = Result<Record>;

    fn next(&mut self) -> Option<Self::Item> {
        let guard = self.inner.as_ref()?;
        let len = guard.rows().len();
        if self.cursor >= len {
            self.inner = None;
            return None;
        }
        let record = guard.rows()[self.cursor].clone();
        self.cursor += 1;
        if self.cursor >= len {
            self.inner = None;
        }
        Some(Ok(record))
    }
}

impl RowIterator for TableRowIterator<'_> {
    fn schema(&self) -> Arc<schema::Table> {
        Arc::clone(&self.schema)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_row_iterator_drops_guard_on_completion() {
        let schema = Arc::new(Table {
            name: "users".to_string(),
            columns: vec![Column {
                idx: 0,
                name: "name".to_string(),
                r#type: DataType::Text,
                options: vec![],
            }],
        });
        let mut data_table = DataTable::new(schema);
        data_table
            .push_validated(Record::new(vec![Value::Text("alice".to_string())]))
            .unwrap();
        let mutex = Mutex::new(data_table);

        let mut iter = TableRowIterator::new(&mutex);
        assert!(mutex.try_lock().is_err());

        let row = iter.next().unwrap().unwrap();
        assert_eq!(row, Record::new(vec![Value::Text("alice".to_string())]));

        // Guard is released as soon as the final row is yielded, even while `iter` is still alive.
        assert!(mutex.try_lock().is_ok());
        assert!(iter.next().is_none());
    }
}

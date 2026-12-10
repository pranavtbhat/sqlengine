use std::sync::Arc;

use schema::{Db, Schemas, Table};
use serde_json::{Value, json};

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
}

pub type Result<T> = std::result::Result<T, Error>;

pub struct ExecutionContext<'a> {
    pub current_db: &'a mut Option<Arc<Db>>,
    pub schemas: Arc<Schemas>,
}

pub async fn execute(ctx: &mut ExecutionContext<'_>, stmt: &sema::Statement) -> Result<Value> {
    match stmt {
        sema::Statement::Use(u) => {
            let db = ctx
                .schemas
                .0
                .get(&u.db)
                .ok_or_else(|| Error::DatabaseNotFound(u.db.clone()))?;
            *ctx.current_db = Some(Arc::clone(db.value()));
            Ok(json!({ "current_db": u.db }))
        }
        sema::Statement::CreateDatabase(db) => {
            if !db.if_not_exists && ctx.schemas.0.contains_key(&db.name) {
                return Err(Error::DatabaseAlreadyExists(db.name.clone()));
            }
            ctx.schemas
                .0
                .entry(db.name.clone())
                .or_insert_with(|| Arc::new(Db::new(&db.name)));
            Ok(json!({ "created_database": db.name }))
        }
        sema::Statement::CreateTable(ct) => {
            let db = ctx.current_db.as_ref().ok_or(Error::NoDatabaseSelected)?;
            if !ct.if_not_exists && db.tables.contains_key(&ct.name) {
                return Err(Error::TableAlreadyExists(ct.name.clone()));
            }
            db.tables.entry(ct.name.clone()).or_insert_with(|| {
                Arc::new(Table {
                    name: ct.name.clone(),
                    columns: ct.columns.clone(),
                })
            });
            Ok(json!({ "created_table": ct.name }))
        }
        sema::Statement::DropTable(dt) => {
            let db = ctx.current_db.as_ref().ok_or(Error::NoDatabaseSelected)?;
            if db.tables.remove(&dt.name).is_none() {
                return Err(Error::TableNotFound(dt.name.clone()));
            }
            Ok(json!({ "dropped_table": dt.name }))
        }
    }
}

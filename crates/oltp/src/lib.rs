use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use common::{BoxError, ExecutionResult, SqlEngine};
use dashmap::DashMap;
use fs::Filesystem;
use oltp_common::Db;
use schema::Schemas;
use sema::Bind;
use serde::Serialize;
use sqlparser::ast::Statement;
use sqlparser::parser::ParserError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("parse error: {0}")]
    Parse(#[from] ParserError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("semantic error: {0}")]
    Sema(#[from] sema::Error),
    #[error("execution error: {0}")]
    Execute(#[from] execute::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

pub fn parse(sql: &str) -> Result<Vec<Statement>> {
    Ok(sqlparser::parser::Parser::parse_sql(
        &sqlparser::dialect::MySqlDialect {},
        sql,
    )?)
}

const SCHEMAS_FILE: &str = "SCHEMAS";

#[derive(Serialize)]
pub struct Engine {
    #[serde(skip)]
    dir: PathBuf,
    #[serde(skip)]
    fs: Arc<dyn Filesystem>,
    schemas: Arc<Schemas>,
    #[serde(skip)]
    dbs: Arc<DashMap<String, Arc<Db>>>,
    #[serde(skip)]
    current_db: Option<Arc<Db>>,
}

impl Engine {
    pub async fn bootstrap(dir: impl AsRef<Path>, fs: Arc<dyn Filesystem>) -> Result<Self> {
        let dir = dir.as_ref().to_path_buf();
        let schemas = match fs.read(&dir.join(SCHEMAS_FILE)).await {
            Ok(bytes) => Arc::new(serde_json::from_slice(&bytes)?),
            Err(err) if err.kind() == ErrorKind::NotFound => Arc::new(Schemas::default()),
            Err(err) => return Err(err.into()),
        };

        let dbs = Arc::new(DashMap::new());
        let schema_dbs: Vec<(String, Arc<schema::Db>)> = schemas
            .0
            .iter()
            .map(|entry| (entry.key().clone(), Arc::clone(entry.value())))
            .collect();

        for (db_name, schema_db) in schema_dbs {
            let db = Db::new(Arc::clone(&schema_db));
            let table_schemas: Vec<(String, Arc<schema::Table>)> = schema_db
                .tables
                .iter()
                .map(|entry| (entry.key().clone(), Arc::clone(entry.value())))
                .collect();

            for (table_name, table_schema) in table_schemas {
                let table_path = dir.join(&db_name).join(&table_schema.name);
                let data_table = match fs.read(&table_path).await {
                    Ok(bytes) => data::Table::from_jsonl(table_schema, &bytes)?,
                    Err(err) if err.kind() == ErrorKind::NotFound => {
                        data::Table::new(table_schema)
                    }
                    Err(err) => return Err(err.into()),
                };
                db.tables
                    .insert(table_name, Arc::new(Mutex::new(data_table)));
            }

            dbs.insert(db_name, Arc::new(db));
        }

        Ok(Self {
            dir,
            fs,
            schemas,
            dbs,
            current_db: None,
        })
    }

    pub fn schemas(&self) -> &Arc<Schemas> {
        &self.schemas
    }

    pub fn current_db(&self) -> Option<&Arc<Db>> {
        self.current_db.as_ref()
    }

    async fn execute_stmt(&mut self, stmt: Statement) -> Result<ExecutionResult> {
        let bind_ctx = sema::BindContext {
            schemas: &self.schemas,
            current_db: self.current_db.as_ref().map(|db| db.schema.as_ref()),
        };
        let bound = stmt.bind(&bind_ctx)?;
        let optimized = optimizer::optimize(bound);
        let mut ctx = execute::ExecutionContext {
            current_db: &mut self.current_db,
            dbs: Arc::clone(&self.dbs),
            schemas: Arc::clone(&self.schemas),
        };
        Ok(execute::execute(&mut ctx, &optimized).await?)
    }
}

#[async_trait::async_trait]
impl SqlEngine for Engine {
    async fn execute_sql(&mut self, stmt: Statement) -> ExecutionResult {
        match self.execute_stmt(stmt).await {
            Ok(res) => res,
            Err(err) => ExecutionResult::Error(Box::new(err)),
        }
    }

    fn dump_ast(&self, sql: &str) -> std::result::Result<String, BoxError> {
        let parsed = parse(sql)?;
        Ok(format!("{parsed:#?}"))
    }

    fn dump_sema(&self, sql: &str) -> std::result::Result<String, BoxError> {
        let parsed = parse(sql)?;
        let bind_ctx = sema::BindContext {
            schemas: &self.schemas,
            current_db: self.current_db.as_ref().map(|db| db.schema.as_ref()),
        };
        let bound: Vec<sema::Statement> = parsed
            .into_iter()
            .map(|stmt| stmt.bind(&bind_ctx))
            .collect::<std::result::Result<_, _>>()
            .map_err(Error::from)?;
        Ok(format!("{bound:#?}"))
    }

    async fn shutdown(self) -> std::result::Result<(), BoxError> {
        self.fs.create_dir_all(&self.dir).await?;
        let bytes = serde_json::to_vec_pretty(&self.schemas)?;
        self.fs.write(&self.dir.join(SCHEMAS_FILE), &bytes).await?;

        let db_dumps: Vec<(String, Vec<(String, Vec<u8>)>)> = self
            .dbs
            .iter()
            .map(|db_entry| {
                let db = db_entry.value();
                let tables = db
                    .tables
                    .iter()
                    .map(|table_entry| {
                        let bytes = table_entry.value().lock().unwrap().to_jsonl()?;
                        Ok((table_entry.key().clone(), bytes))
                    })
                    .collect::<std::result::Result<Vec<_>, serde_json::Error>>()?;
                Ok((db.schema.name.clone(), tables))
            })
            .collect::<std::result::Result<Vec<_>, serde_json::Error>>()?;

        for (db_name, tables) in db_dumps {
            let db_dir = self.dir.join(&db_name);
            self.fs.create_dir_all(&db_dir).await?;
            for (table_name, table_bytes) in tables {
                self.fs
                    .write(&db_dir.join(table_name), &table_bytes)
                    .await?;
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "not yet implemented"]
    fn parse_select() {
        let stmts = parse("SELECT 1").expect("failed to parse SQL");
        assert_eq!(stmts.len(), 1);
    }
}

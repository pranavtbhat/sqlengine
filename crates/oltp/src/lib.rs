use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use common::{BoxError, ExecutionResult, SqlEngine};
use fs::Filesystem;
use schema::{Db, Schemas};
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

        Ok(Self {
            dir,
            fs,
            schemas,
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
        let mut ctx = execute::ExecutionContext {
            current_db: &mut self.current_db,
            schemas: Arc::clone(&self.schemas),
        };
        let bound = stmt.bind(&self.schemas)?;
        let optimized = optimizer::optimize(bound);
        execute::execute(&mut ctx, &optimized).await?;
        Ok(ExecutionResult::Ok)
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
        let bound: Vec<sema::Statement> = parsed
            .into_iter()
            .map(|stmt| stmt.bind(&self.schemas))
            .collect::<std::result::Result<_, _>>()
            .map_err(Error::from)?;
        Ok(format!("{bound:#?}"))
    }

    async fn shutdown(self) -> std::result::Result<(), BoxError> {
        self.fs.create_dir_all(&self.dir).await?;
        let bytes = serde_json::to_vec_pretty(&self.schemas)?;
        self.fs.write(&self.dir.join(SCHEMAS_FILE), &bytes).await?;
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

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dashmap::DashMap;
use schema::Db;
use sema::Bind;
use serde::Serialize;
use serde_json::Value;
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
    schemas: DashMap<String, Arc<Db>>,
}

impl Engine {
    pub async fn bootstrap(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref().to_path_buf();
        let schemas = match tokio::fs::read(dir.join(SCHEMAS_FILE)).await {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(err) if err.kind() == ErrorKind::NotFound => DashMap::new(),
            Err(err) => return Err(err.into()),
        };

        Ok(Self { dir, schemas })
    }

    pub async fn shutdown(self) -> Result<()> {
        tokio::fs::create_dir_all(&self.dir).await?;
        let bytes = serde_json::to_vec_pretty(&self.schemas)?;
        tokio::fs::write(self.dir.join(SCHEMAS_FILE), bytes).await?;
        Ok(())
    }

    pub fn dump_ast(&self, sql: &str) -> Result<String> {
        let parsed = parse(sql)?;
        Ok(format!("{parsed:#?}"))
    }

    pub fn dump_sema(&self, sql: &str) -> Result<String> {
        let parsed = parse(sql)?;
        let bound: Vec<sema::Statement> = parsed
            .into_iter()
            .map(Bind::bind)
            .collect::<std::result::Result<_, _>>()?;
        Ok(format!("{bound:#?}"))
    }

    pub async fn execute_sql(&mut self, sql: &str) -> Result<Value> {
        let parsed = parse(sql)?;
        let mut last = Value::Null;

        for stmt in parsed {
            let bound = stmt.bind()?;
            let optimized = optimizer::optimize(bound);
            last = execute::execute(optimized).await;
        }

        Ok(last)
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

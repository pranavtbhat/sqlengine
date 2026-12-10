use std::fmt;
use std::sync::Arc;

use sqlparser::ast::Statement;
use sqlparser::parser::ParserError;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

pub fn parse(sql: &str) -> Result<Vec<Statement>, ParserError> {
    sqlparser::parser::Parser::parse_sql(&sqlparser::dialect::MySqlDialect {}, sql)
}

pub enum ExecutionResult {
    Ok,
    Error(BoxError),
    Table(Arc<dyn fmt::Display + Send + Sync>),
}

impl ExecutionResult {
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Ok | Self::Table(_))
    }

    pub fn is_err(&self) -> bool {
        matches!(self, Self::Error(_))
    }
}

#[async_trait::async_trait]
pub trait SqlEngine {
    async fn execute_sql(&mut self, stmt: Statement) -> ExecutionResult;
    fn dump_ast(&self, sql: &str) -> Result<String, BoxError>;
    fn dump_sema(&self, sql: &str) -> Result<String, BoxError>;
    async fn shutdown(self) -> Result<(), BoxError>;
}

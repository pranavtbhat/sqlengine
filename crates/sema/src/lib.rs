mod create_table;

use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unsupported statement: {0}")]
    UnsupportedStatement(String),
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CreateTable {
    name: String,
    columns: Vec<schema::Column>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Statement {
    CreateTable(CreateTable),
}

pub trait Bind {
    type Output;

    fn bind(self) -> Result<Self::Output>;
}

impl Bind for sqlparser::ast::Statement {
    type Output = Statement;

    fn bind(self) -> Result<Self::Output> {
        match self {
            sqlparser::ast::Statement::CreateTable(stmt) => stmt.bind(),
            _ => Err(Error::UnsupportedStatement(self.to_string())),
        }
    }
}

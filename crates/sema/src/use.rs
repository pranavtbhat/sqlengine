use schema::Schemas;

use crate::{Bind, Error, Result, Statement, Use, bind_ident};

impl Bind for sqlparser::ast::Use {
    type Output = Statement;

    fn bind(self, schemas: &Schemas) -> Result<Self::Output> {
        match self {
            sqlparser::ast::Use::Database(name) | sqlparser::ast::Use::Object(name) => {
                let db = bind_ident(&name, "use database")?;
                if !schemas.0.contains_key(&db) {
                    return Err(Error::DatabaseNotFound(db));
                }
                Ok(Statement::Use(Use { db }))
            }
            _ => Err(Error::UnsupportedStatement(self.to_string())),
        }
    }
}

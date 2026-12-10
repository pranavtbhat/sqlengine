use crate::{Bind, BindContext, Error, Result, Statement, Use, bind_ident};

impl Bind for sqlparser::ast::Use {
    type Output = Statement;

    fn bind(self, ctx: &BindContext<'_>) -> Result<Self::Output> {
        match self {
            sqlparser::ast::Use::Database(name) | sqlparser::ast::Use::Object(name) => {
                let db = bind_ident(&name, "use database")?;
                if !ctx.schemas.0.contains_key(&db) {
                    return Err(Error::DatabaseNotFound(db));
                }
                Ok(Statement::Use(Use { db }))
            }
            _ => Err(Error::UnsupportedStatement(self.to_string())),
        }
    }
}

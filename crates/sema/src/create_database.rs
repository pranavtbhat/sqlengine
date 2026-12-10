use schema::Schemas;

use crate::{CreateDatabase, Error, Result, Statement, bind_ident};

pub(crate) fn bind_create_database(
    db_name: sqlparser::ast::ObjectName,
    if_not_exists: bool,
    schemas: &Schemas,
) -> Result<Statement> {
    let name = bind_ident(&db_name, "create database")?;
    if !if_not_exists && schemas.0.contains_key(&name) {
        return Err(Error::DatabaseAlreadyExists(name));
    }

    Ok(Statement::CreateDatabase(CreateDatabase {
        name,
        if_not_exists,
    }))
}

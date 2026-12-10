use crate::{DropTable, Error, Result, Statement, bind_ident};

#[allow(clippy::too_many_arguments)]
pub(crate) fn bind_drop_table(
    object_type: sqlparser::ast::ObjectType,
    if_exists: bool,
    names: Vec<sqlparser::ast::ObjectName>,
    cascade: bool,
    restrict: bool,
    purge: bool,
    temporary: bool,
    table: Option<sqlparser::ast::ObjectName>,
) -> Result<Statement> {
    if object_type != sqlparser::ast::ObjectType::Table {
        return Err(Error::UnsupportedStatement(format!(
            "drop {object_type} is not supported"
        )));
    }

    let checks = [
        (if_exists, "if_exists"),
        (cascade, "cascade"),
        (restrict, "restrict"),
        (purge, "purge"),
        (temporary, "temporary"),
        (table.is_some(), "table"),
    ];

    for (present, field) in checks {
        if present {
            return Err(Error::UnsupportedStatement(format!(
                "{field} on drop table is not supported"
            )));
        }
    }

    let [name] = names.as_slice() else {
        return Err(Error::UnsupportedStatement(
            "drop table requires exactly one table name".to_string(),
        ));
    };

    let name = bind_ident(name, "drop table")?;

    Ok(Statement::DropTable(DropTable { name }))
}

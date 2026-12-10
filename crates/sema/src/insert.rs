use std::collections::HashSet;

use crate::{
    Bind, BindContext, Error, Insert, Result, Statement, bind_ident, bind_value,
    ensure_query_supported,
};

fn bind_insert_value(expr: sqlparser::ast::Expr, data_type: &schema::DataType) -> Result<data::Value> {
    let sqlparser::ast::Expr::Value(val_with_span) = expr else {
        return Err(Error::UnsupportedStatement(format!(
            "insert value expression `{expr}` is not supported"
        )));
    };

    bind_value(val_with_span.value, data_type, "insert")
}

fn ensure_insert_supported(stmt: &sqlparser::ast::Insert) -> Result<()> {
    let checks = [
        (!stmt.optimizer_hints.is_empty(), "optimizer_hints"),
        (stmt.or.is_some(), "or"),
        (stmt.ignore, "ignore"),
        (stmt.table_alias.is_some(), "table_alias"),
        (stmt.by_name, "by_name"),
        (stmt.overwrite, "overwrite"),
        (!stmt.assignments.is_empty(), "assignments"),
        (stmt.partitioned.is_some(), "partitioned"),
        (!stmt.after_columns.is_empty(), "after_columns"),
        (stmt.overriding.is_some(), "overriding"),
        (stmt.has_table_keyword, "has_table_keyword"),
        (stmt.on.is_some(), "on"),
        (stmt.returning.is_some(), "returning"),
        (stmt.output.is_some(), "output"),
        (stmt.replace_into, "replace_into"),
        (stmt.priority.is_some(), "priority"),
        (stmt.insert_alias.is_some(), "insert_alias"),
        (stmt.settings.is_some(), "settings"),
        (stmt.format_clause.is_some(), "format_clause"),
        (
            stmt.multi_table_insert_type.is_some(),
            "multi_table_insert_type",
        ),
        (
            !stmt.multi_table_into_clauses.is_empty(),
            "multi_table_into_clauses",
        ),
        (
            !stmt.multi_table_when_clauses.is_empty(),
            "multi_table_when_clauses",
        ),
        (
            stmt.multi_table_else_clause.is_some(),
            "multi_table_else_clause",
        ),
    ];

    for (present, field) in checks {
        if present {
            return Err(Error::UnsupportedStatement(format!(
                "{field} on insert is not supported"
            )));
        }
    }

    Ok(())
}

impl Bind for sqlparser::ast::Insert {
    type Output = Statement;

    fn bind(self, ctx: &BindContext<'_>) -> Result<Self::Output> {
        ensure_insert_supported(&self)?;

        let table_name = match self.table {
            sqlparser::ast::TableObject::TableName(name) => name,
            other => {
                return Err(Error::UnsupportedStatement(format!(
                    "table target `{other}` on insert is not supported"
                )));
            }
        };
        let table = bind_ident(&table_name, "insert")?;

        let db = ctx.current_db.ok_or(Error::NoDatabaseSelected)?;
        let table_schema = db
            .tables
            .get(&table)
            .ok_or_else(|| Error::TableNotFound(table.clone()))?;

        let columns = self
            .columns
            .iter()
            .map(|col| bind_ident(col, "insert column"))
            .collect::<Result<Vec<_>>>()?;

        let target_cols: Vec<(usize, &schema::DataType)> = if columns.is_empty() {
            table_schema
                .columns
                .iter()
                .enumerate()
                .map(|(i, c)| (i, &c.r#type))
                .collect()
        } else {
            let mut seen = HashSet::with_capacity(columns.len());
            columns
                .iter()
                .map(|col_name| {
                    if !seen.insert(col_name.as_str()) {
                        return Err(Error::UnsupportedStatement(format!(
                            "duplicate column `{col_name}` in insert"
                        )));
                    }
                    let (i, col) = table_schema
                        .columns
                        .iter()
                        .enumerate()
                        .find(|(_, c)| &c.name == col_name)
                        .ok_or_else(|| Error::ColumnNotFound {
                            table: table.clone(),
                            column: col_name.clone(),
                        })?;
                    Ok((i, &col.r#type))
                })
                .collect::<Result<Vec<_>>>()?
        };

        let Some(source) = self.source else {
            return Err(Error::UnsupportedStatement(
                "insert without VALUES source is not supported".to_string(),
            ));
        };
        ensure_query_supported(&source, "insert source query")?;

        let sqlparser::ast::SetExpr::Values(values) = *source.body else {
            return Err(Error::UnsupportedStatement(format!(
                "insert source `{}` is not supported",
                source.body
            )));
        };

        let rows = values
            .rows
            .into_iter()
            .map(|row| {
                if row.content.len() != target_cols.len() {
                    return Err(Error::UnsupportedStatement(format!(
                        "insert value count {} does not match column count {}",
                        row.content.len(),
                        target_cols.len()
                    )));
                }
                let bound_row = row
                    .content
                    .into_iter()
                    .zip(&target_cols)
                    .map(|(expr, (_, ty))| bind_insert_value(expr, ty))
                    .collect::<Result<Vec<_>>>()?;

                let mut full_values = data::Record::new_with_defaults(&table_schema)
                    .values()
                    .to_vec();
                for ((col_idx, _), val) in target_cols.iter().zip(&bound_row) {
                    full_values[*col_idx] = val.clone();
                }
                data::validate(&table_schema, &data::Record::new(full_values))?;

                Ok(bound_row)
            })
            .collect::<Result<Vec<_>>>()?;

        Ok(Statement::Insert(Insert {
            table,
            columns,
            rows,
        }))
    }
}

#[cfg(test)]
mod tests {
    use schema::Schemas;

    use super::*;

    fn parse_one(sql: &str) -> sqlparser::ast::Statement {
        sqlparser::parser::Parser::parse_sql(&sqlparser::dialect::MySqlDialect {}, sql)
            .unwrap()
            .into_iter()
            .next()
            .unwrap()
    }

    fn db_with_users() -> schema::Db {
        use std::sync::Arc;

        let db = schema::Db::new("app");
        db.tables.insert(
            "users".to_string(),
            Arc::new(schema::Table {
                name: "users".to_string(),
                columns: vec![
                    schema::Column {
                        idx: 0,
                        name: "id".to_string(),
                        r#type: schema::DataType::Integer {
                            sign: schema::SignedSign::Signed,
                            data_type: schema::IntegerType::Int,
                        },
                        options: vec![schema::ColumnOption::NotNull],
                    },
                    schema::Column {
                        idx: 1,
                        name: "name".to_string(),
                        r#type: schema::DataType::Varchar(16),
                        options: vec![],
                    },
                    schema::Column {
                        idx: 2,
                        name: "active".to_string(),
                        r#type: schema::DataType::Boolean,
                        options: vec![],
                    },
                ],
            }),
        );
        db
    }

    #[test]
    fn bind_insert_values() {
        let schemas = Schemas::default();
        let db = db_with_users();
        let ctx = BindContext {
            schemas: &schemas,
            current_db: Some(&db),
        };
        let stmt = parse_one(
            "INSERT INTO users (id, name, active) VALUES (1, 'alice', true), (2, NULL, false);",
        );
        let bound = stmt.bind(&ctx).unwrap();
        assert_eq!(
            bound,
            Statement::Insert(Insert {
                table: "users".to_string(),
                columns: vec!["id".to_string(), "name".to_string(), "active".to_string()],
                rows: vec![
                    vec![
                        data::Value::Int(1),
                        data::Value::VarChar("alice".to_string()),
                        data::Value::Bool(true),
                    ],
                    vec![
                        data::Value::Int(2),
                        data::Value::Null,
                        data::Value::Bool(false),
                    ],
                ],
            })
        );
    }

    #[test]
    fn bind_insert_rejects_unsupported_forms_and_missing_table() {
        let schemas = Schemas::default();
        let db = db_with_users();
        let no_db_ctx = BindContext {
            schemas: &schemas,
            current_db: None,
        };
        let ctx = BindContext {
            schemas: &schemas,
            current_db: Some(&db),
        };

        // No database selected
        assert!(matches!(
            parse_one("INSERT INTO users (id) VALUES (1);").bind(&no_db_ctx),
            Err(Error::NoDatabaseSelected)
        ));
        // Table does not exist
        assert!(matches!(
            parse_one("INSERT INTO missing (id) VALUES (1);").bind(&ctx),
            Err(Error::TableNotFound(name)) if name == "missing"
        ));
        // Unknown column
        assert!(matches!(
            parse_one("INSERT INTO users (nope) VALUES (1);").bind(&ctx),
            Err(Error::ColumnNotFound { table, column }) if table == "users" && column == "nope"
        ));
        // Duplicate column
        assert!(parse_one("INSERT INTO users (id, id) VALUES (1, 2);").bind(&ctx).is_err());
        // Value count mismatch
        assert!(parse_one("INSERT INTO users (id, name) VALUES (1);").bind(&ctx).is_err());
        // Type mismatch
        assert!(parse_one("INSERT INTO users (id) VALUES ('bad');").bind(&ctx).is_err());
        // NOT NULL violation (explicit NULL and omitted NOT NULL column)
        assert!(matches!(
            parse_one("INSERT INTO users (id) VALUES (NULL);").bind(&ctx),
            Err(Error::Validation(data::ValidationError::NullConstraint { column })) if column == "id"
        ));
        assert!(matches!(
            parse_one("INSERT INTO users (name) VALUES ('alice');").bind(&ctx),
            Err(Error::Validation(data::ValidationError::NullConstraint { column })) if column == "id"
        ));
        // Compound table name
        assert!(parse_one("INSERT INTO db.users (id) VALUES (1);").bind(&ctx).is_err());
        // Compound column name
        assert!(parse_one("INSERT INTO users (users.id) VALUES (1);").bind(&ctx).is_err());
        // Non-value expression
        assert!(parse_one("INSERT INTO users (id) VALUES (1 + 2);").bind(&ctx).is_err());
        // ON DUPLICATE KEY UPDATE
        assert!(
            parse_one("INSERT INTO users (id) VALUES (1) ON DUPLICATE KEY UPDATE id = 2;")
                .bind(&ctx)
                .is_err()
        );
        // INSERT ... SELECT
        assert!(parse_one("INSERT INTO users (id) SELECT 1;").bind(&ctx).is_err());
    }
}

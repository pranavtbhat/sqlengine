use crate::{Bind, BindContext, Error, Result, Select, Statement, bind_ident, ensure_query_supported};

fn ensure_select_supported(select: &sqlparser::ast::Select) -> Result<()> {
    let is_empty_group_by = matches!(
        &select.group_by,
        sqlparser::ast::GroupByExpr::Expressions(exprs, modifiers)
            if exprs.is_empty() && modifiers.is_empty()
    );

    let checks = [
        (!select.optimizer_hints.is_empty(), "optimizer_hints"),
        (select.distinct.is_some(), "distinct"),
        (select.select_modifiers.is_some(), "select_modifiers"),
        (select.top.is_some(), "top"),
        (select.top_before_distinct, "top_before_distinct"),
        (select.exclude.is_some(), "exclude"),
        (select.into.is_some(), "into"),
        (!select.lateral_views.is_empty(), "lateral_views"),
        (select.prewhere.is_some(), "prewhere"),
        (select.selection.is_some(), "where"),
        (!select.connect_by.is_empty(), "connect_by"),
        (!is_empty_group_by, "group_by"),
        (!select.cluster_by.is_empty(), "cluster_by"),
        (!select.distribute_by.is_empty(), "distribute_by"),
        (!select.sort_by.is_empty(), "sort_by"),
        (select.having.is_some(), "having"),
        (!select.named_window.is_empty(), "named_window"),
        (select.qualify.is_some(), "qualify"),
        (select.window_before_qualify, "window_before_qualify"),
        (select.value_table_mode.is_some(), "value_table_mode"),
        (
            select.flavor != sqlparser::ast::SelectFlavor::Standard,
            "from_first",
        ),
    ];

    for (present, field) in checks {
        if present {
            return Err(Error::UnsupportedStatement(format!(
                "{field} on select is not supported"
            )));
        }
    }

    Ok(())
}

fn ensure_wildcard_supported(opts: &sqlparser::ast::WildcardAdditionalOptions) -> Result<()> {
    let checks = [
        (opts.opt_ilike.is_some(), "ilike"),
        (opts.opt_exclude.is_some(), "exclude"),
        (opts.opt_except.is_some(), "except"),
        (opts.opt_replace.is_some(), "replace"),
        (opts.opt_rename.is_some(), "rename"),
        (opts.opt_alias.is_some(), "alias"),
    ];

    for (present, field) in checks {
        if present {
            return Err(Error::UnsupportedStatement(format!(
                "{field} on wildcard projection is not supported"
            )));
        }
    }

    Ok(())
}

impl Bind for sqlparser::ast::Query {
    type Output = Statement;

    fn bind(self, ctx: &BindContext<'_>) -> Result<Self::Output> {
        ensure_query_supported(&self, "select")?;

        let sqlparser::ast::SetExpr::Select(select) = *self.body else {
            return Err(Error::UnsupportedStatement(format!(
                "query `{}` is not supported",
                self.body
            )));
        };

        select.bind(ctx)
    }
}

impl Bind for sqlparser::ast::Select {
    type Output = Statement;

    fn bind(self, ctx: &BindContext<'_>) -> Result<Self::Output> {
        ensure_select_supported(&self)?;

        let [item] = self.projection.as_slice() else {
            return Err(Error::UnsupportedStatement(
                "only single wildcard `*` projection is supported".to_string(),
            ));
        };
        let sqlparser::ast::SelectItem::Wildcard(opts) = item else {
            return Err(Error::UnsupportedStatement(format!(
                "projection `{item}` is not supported; only `*` is supported"
            )));
        };
        ensure_wildcard_supported(opts)?;

        let [table_with_joins] = self.from.as_slice() else {
            return Err(Error::UnsupportedStatement(
                "select requires exactly one table in FROM".to_string(),
            ));
        };
        if !table_with_joins.joins.is_empty() {
            return Err(Error::UnsupportedStatement(
                "joins on select are not supported".to_string(),
            ));
        }

        let sqlparser::ast::TableFactor::Table {
            name,
            alias,
            args,
            with_hints,
            version,
            partitions,
            with_ordinality,
            json_path,
            sample,
            index_directives,
            inheritance,
        } = &table_with_joins.relation
        else {
            return Err(Error::UnsupportedStatement(format!(
                "from clause `{}` is not supported",
                table_with_joins.relation
            )));
        };

        let table_checks = [
            (alias.is_some(), "alias"),
            (args.is_some(), "args"),
            (!with_hints.is_empty(), "with_hints"),
            (version.is_some(), "version"),
            (!partitions.is_empty(), "partitions"),
            (*with_ordinality, "with_ordinality"),
            (json_path.is_some(), "json_path"),
            (sample.is_some(), "sample"),
            (!index_directives.is_empty(), "index_directives"),
            (inheritance.is_some(), "inheritance"),
        ];
        for (present, field) in table_checks {
            if present {
                return Err(Error::UnsupportedStatement(format!(
                    "{field} on table in FROM is not supported"
                )));
            }
        }

        let table = bind_ident(name, "select")?;

        let db = ctx.current_db.ok_or(Error::NoDatabaseSelected)?;
        if !db.tables.contains_key(&table) {
            return Err(Error::TableNotFound(table));
        }

        Ok(Statement::Select(Select { table }))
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
                columns: vec![],
            }),
        );
        db
    }

    #[test]
    fn bind_select_star() {
        let schemas = Schemas::default();
        let db = db_with_users();
        let ctx = BindContext {
            schemas: &schemas,
            current_db: Some(&db),
        };

        let bound = parse_one("SELECT * FROM users;").bind(&ctx).unwrap();
        assert_eq!(
            bound,
            Statement::Select(Select {
                table: "users".to_string(),
            })
        );
    }

    #[test]
    fn bind_select_rejects_unsupported_forms() {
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

        assert!(matches!(
            parse_one("SELECT * FROM users;").bind(&no_db_ctx),
            Err(Error::NoDatabaseSelected)
        ));
        assert!(matches!(
            parse_one("SELECT * FROM missing;").bind(&ctx),
            Err(Error::TableNotFound(name)) if name == "missing"
        ));
        assert!(parse_one("SELECT * FROM app.users;").bind(&ctx).is_err());
        assert!(parse_one("SELECT id FROM users;").bind(&ctx).is_err());
        assert!(parse_one("SELECT *, id FROM users;").bind(&ctx).is_err());
        assert!(parse_one("SELECT * FROM users WHERE id = 1;").bind(&ctx).is_err());
        assert!(parse_one("SELECT * FROM users ORDER BY id;").bind(&ctx).is_err());
        assert!(parse_one("SELECT * FROM users LIMIT 1;").bind(&ctx).is_err());
        assert!(parse_one("SELECT * FROM users AS u;").bind(&ctx).is_err());
        assert!(parse_one("SELECT DISTINCT * FROM users;").bind(&ctx).is_err());
        assert!(parse_one("SELECT * FROM users JOIN orders ON users.id = orders.id;").bind(&ctx).is_err());
    }
}

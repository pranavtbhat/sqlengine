mod create_database;
mod create_table;
mod drop_table;
mod insert;
mod select;
mod r#use;

use schema::Schemas;
use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unsupported statement: {0}")]
    UnsupportedStatement(String),
    #[error("database `{0}` does not exist")]
    DatabaseNotFound(String),
    #[error("database `{0}` already exists")]
    DatabaseAlreadyExists(String),
    #[error("no database selected")]
    NoDatabaseSelected,
    #[error("table `{0}` does not exist")]
    TableNotFound(String),
    #[error("column `{column}` does not exist on table `{table}`")]
    ColumnNotFound { table: String, column: String },
    #[error("validation error: {0}")]
    Validation(#[from] data::ValidationError),
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CreateTable {
    pub name: String,
    pub if_not_exists: bool,
    pub columns: Vec<schema::Column>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CreateDatabase {
    pub name: String,
    pub if_not_exists: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Use {
    pub db: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DropTable {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Insert {
    pub table: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<data::Value>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Select {
    pub table: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Statement {
    CreateTable(CreateTable),
    CreateDatabase(CreateDatabase),
    DropTable(DropTable),
    Insert(Insert),
    Select(Select),
    ShowDatabases,
    ShowTables,
    Use(Use),
}

pub struct BindContext<'a> {
    pub schemas: &'a Schemas,
    pub current_db: Option<&'a schema::Db>,
}

pub trait Bind {
    type Output;

    fn bind(self, ctx: &BindContext<'_>) -> Result<Self::Output>;
}

pub(crate) fn bind_ident(name: &sqlparser::ast::ObjectName, context: &str) -> Result<String> {
    match name.0.as_slice() {
        [sqlparser::ast::ObjectNamePart::Identifier(ident)] => Ok(ident.value.clone()),
        _ => Err(Error::UnsupportedStatement(format!(
            "name `{name}` on {context} is not supported"
        ))),
    }
}

pub(crate) fn bind_value(
    val: sqlparser::ast::Value,
    data_type: &schema::DataType,
    context: &str,
) -> Result<data::Value> {
    use schema::{DataType, IntegerType, SignedSign};
    use sqlparser::ast::Value as AstValue;

    if matches!(val, AstValue::Null) {
        return Ok(data::Value::Null);
    }

    let mismatch = |detail: &str| {
        Error::UnsupportedStatement(format!(
            "{context} value `{detail}` is not valid for column type `{data_type:?}`"
        ))
    };

    match (data_type, val) {
        (DataType::Boolean, AstValue::Boolean(b)) => Ok(data::Value::Bool(b)),
        (
            DataType::Integer {
                sign,
                data_type: int_ty,
            },
            AstValue::Number(n, false),
        ) => {
            if matches!(sign, SignedSign::UnSigned) && n.starts_with('-') {
                return Err(mismatch(&n));
            }
            match int_ty {
                IntegerType::TinyInt => n
                    .parse::<i8>()
                    .map(data::Value::TinyInt)
                    .map_err(|_| mismatch(&n)),
                IntegerType::SmallInt => n
                    .parse::<i16>()
                    .map(data::Value::SmallInt)
                    .map_err(|_| mismatch(&n)),
                IntegerType::Int => n
                    .parse::<i32>()
                    .map(data::Value::Int)
                    .map_err(|_| mismatch(&n)),
                IntegerType::BigInt => n
                    .parse::<i64>()
                    .map(data::Value::BigInt)
                    .map_err(|_| mismatch(&n)),
            }
        }
        (DataType::Char(max_len), AstValue::SingleQuotedString(s)) => {
            if s.len() > *max_len {
                return Err(mismatch(&s));
            }
            Ok(data::Value::Char(s.into_boxed_str()))
        }
        (DataType::Varchar(max_len), AstValue::SingleQuotedString(s)) => {
            if s.len() > *max_len {
                return Err(mismatch(&s));
            }
            Ok(data::Value::VarChar(s))
        }
        (DataType::Text, AstValue::SingleQuotedString(s)) => Ok(data::Value::Text(s)),
        (_, other) => Err(mismatch(&other.to_string())),
    }
}

fn ensure_no_show_options(
    show_options: &sqlparser::ast::ShowStatementOptions,
    context: &str,
) -> Result<()> {
    let checks = [
        (show_options.show_in.is_some(), "show_in"),
        (show_options.starts_with.is_some(), "starts_with"),
        (show_options.limit.is_some(), "limit"),
        (show_options.limit_from.is_some(), "limit_from"),
        (show_options.filter_position.is_some(), "filter_position"),
    ];
    for (present, field) in checks {
        if present {
            return Err(Error::UnsupportedStatement(format!(
                "{field} on {context} is not supported"
            )));
        }
    }
    Ok(())
}

pub(crate) fn ensure_query_supported(
    query: &sqlparser::ast::Query,
    context: &str,
) -> Result<()> {
    let checks = [
        (query.with.is_some(), "with"),
        (query.order_by.is_some(), "order_by"),
        (query.limit_clause.is_some(), "limit_clause"),
        (query.fetch.is_some(), "fetch"),
        (!query.locks.is_empty(), "locks"),
        (query.for_clause.is_some(), "for_clause"),
        (query.settings.is_some(), "settings"),
        (query.format_clause.is_some(), "format_clause"),
        (!query.pipe_operators.is_empty(), "pipe_operators"),
    ];

    for (present, field) in checks {
        if present {
            return Err(Error::UnsupportedStatement(format!(
                "{field} on {context} is not supported"
            )));
        }
    }

    Ok(())
}

impl Bind for sqlparser::ast::Statement {
    type Output = Statement;

    fn bind(self, ctx: &BindContext<'_>) -> Result<Self::Output> {
        match self {
            sqlparser::ast::Statement::CreateTable(stmt) => stmt.bind(ctx),
            sqlparser::ast::Statement::CreateDatabase {
                db_name,
                if_not_exists,
                location,
                managed_location,
                or_replace,
                transient,
                clone,
                data_retention_time_in_days,
                max_data_extension_time_in_days,
                external_volume,
                catalog,
                replace_invalid_characters,
                default_ddl_collation,
                storage_serialization_policy,
                comment,
                default_charset,
                default_collation,
                catalog_sync,
                catalog_sync_namespace_mode,
                catalog_sync_namespace_flatten_delimiter,
                with_tags,
                with_contacts,
            } => {
                let checks = [
                    (location.is_some(), "location"),
                    (managed_location.is_some(), "managed_location"),
                    (or_replace, "or_replace"),
                    (transient, "transient"),
                    (clone.is_some(), "clone"),
                    (
                        data_retention_time_in_days.is_some(),
                        "data_retention_time_in_days",
                    ),
                    (
                        max_data_extension_time_in_days.is_some(),
                        "max_data_extension_time_in_days",
                    ),
                    (external_volume.is_some(), "external_volume"),
                    (catalog.is_some(), "catalog"),
                    (
                        replace_invalid_characters.is_some(),
                        "replace_invalid_characters",
                    ),
                    (default_ddl_collation.is_some(), "default_ddl_collation"),
                    (
                        storage_serialization_policy.is_some(),
                        "storage_serialization_policy",
                    ),
                    (comment.is_some(), "comment"),
                    (default_charset.is_some(), "default_charset"),
                    (default_collation.is_some(), "default_collation"),
                    (catalog_sync.is_some(), "catalog_sync"),
                    (
                        catalog_sync_namespace_mode.is_some(),
                        "catalog_sync_namespace_mode",
                    ),
                    (
                        catalog_sync_namespace_flatten_delimiter.is_some(),
                        "catalog_sync_namespace_flatten_delimiter",
                    ),
                    (with_tags.is_some(), "with_tags"),
                    (with_contacts.is_some(), "with_contacts"),
                ];

                for (present, field) in checks {
                    if present {
                        return Err(Error::UnsupportedStatement(format!(
                            "{field} on create database is not supported"
                        )));
                    }
                }

                create_database::bind_create_database(db_name, if_not_exists, ctx.schemas)
            }
            sqlparser::ast::Statement::Drop {
                object_type,
                if_exists,
                names,
                cascade,
                restrict,
                purge,
                temporary,
                table,
            } => drop_table::bind_drop_table(
                object_type,
                if_exists,
                names,
                cascade,
                restrict,
                purge,
                temporary,
                table,
            ),
            sqlparser::ast::Statement::Insert(stmt) => stmt.bind(ctx),
            sqlparser::ast::Statement::Query(query) => query.bind(ctx),
            sqlparser::ast::Statement::ShowDatabases {
                terse,
                history,
                show_options,
            } => {
                for (present, field) in [(terse, "terse"), (history, "history")] {
                    if present {
                        return Err(Error::UnsupportedStatement(format!(
                            "{field} on show databases is not supported"
                        )));
                    }
                }
                ensure_no_show_options(&show_options, "show databases")?;
                Ok(Statement::ShowDatabases)
            }
            sqlparser::ast::Statement::ShowTables {
                terse,
                history,
                extended,
                full,
                external,
                show_options,
            } => {
                for (present, field) in [
                    (terse, "terse"),
                    (history, "history"),
                    (extended, "extended"),
                    (full, "full"),
                    (external, "external"),
                ] {
                    if present {
                        return Err(Error::UnsupportedStatement(format!(
                            "{field} on show tables is not supported"
                        )));
                    }
                }
                ensure_no_show_options(&show_options, "show tables")?;
                Ok(Statement::ShowTables)
            }
            sqlparser::ast::Statement::Use(stmt) => stmt.bind(ctx),
            _ => Err(Error::UnsupportedStatement(self.to_string())),
        }
    }
}

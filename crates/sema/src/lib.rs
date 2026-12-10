mod create_database;
mod create_table;
mod drop_table;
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
pub enum Statement {
    CreateTable(CreateTable),
    CreateDatabase(CreateDatabase),
    DropTable(DropTable),
    Use(Use),
}

pub trait Bind {
    type Output;

    fn bind(self, schemas: &Schemas) -> Result<Self::Output>;
}

pub(crate) fn bind_ident(name: &sqlparser::ast::ObjectName, context: &str) -> Result<String> {
    match name.0.as_slice() {
        [sqlparser::ast::ObjectNamePart::Identifier(ident)] => Ok(ident.value.clone()),
        _ => Err(Error::UnsupportedStatement(format!(
            "name `{name}` on {context} is not supported"
        ))),
    }
}

impl Bind for sqlparser::ast::Statement {
    type Output = Statement;

    fn bind(self, schemas: &Schemas) -> Result<Self::Output> {
        match self {
            sqlparser::ast::Statement::CreateTable(stmt) => stmt.bind(schemas),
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

                create_database::bind_create_database(db_name, if_not_exists, schemas)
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
            sqlparser::ast::Statement::Use(stmt) => stmt.bind(schemas),
            _ => Err(Error::UnsupportedStatement(self.to_string())),
        }
    }
}

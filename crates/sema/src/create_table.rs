use schema::Schemas;

use crate::{Bind, CreateTable, Error, Result, Statement, bind_ident};

impl Bind for sqlparser::ast::CreateTable {
    type Output = Statement;

    fn bind(self, schemas: &Schemas) -> Result<Self::Output> {
        ensure_supported(&self)?;

        let name = bind_ident(&self.name, "create table")?;

        let columns = self
            .columns
            .into_iter()
            .enumerate()
            .map(|(idx, c)| {
                let mut col = c.bind(schemas)?;
                col.idx = u16::try_from(idx).map_err(|_| {
                    Error::UnsupportedStatement("too many columns in create table".to_string())
                })?;
                Ok(col)
            })
            .collect::<Result<Vec<_>>>()?;

        Ok(Statement::CreateTable(CreateTable {
            name,
            if_not_exists: self.if_not_exists,
            columns,
        }))
    }
}

impl Bind for sqlparser::ast::ColumnDef {
    type Output = schema::Column;

    fn bind(self, schemas: &Schemas) -> Result<Self::Output> {
        let r#type = self.data_type.bind(schemas)?;
        let options = self
            .options
            .into_iter()
            .map(|o| bind_column_option(o, &r#type))
            .collect::<Result<Vec<_>>>()?;

        let has_not_null = options.contains(&schema::ColumnOption::NotNull);
        let has_null_default = options.contains(&schema::ColumnOption::Default(data::Value::Null));
        if has_not_null && has_null_default {
            return Err(Error::UnsupportedStatement(format!(
                "column `{}` cannot be NOT NULL with a NULL default",
                self.name.value
            )));
        }

        Ok(schema::Column {
            idx: 0,
            name: self.name.value,
            r#type,
            options,
        })
    }
}

impl Bind for sqlparser::ast::DataType {
    type Output = schema::DataType;

    fn bind(self, _schemas: &Schemas) -> Result<Self::Output> {
        use sqlparser::ast::{CharacterLength, DataType as AstDataType, TimezoneInfo};

        let unsupported = |dt: &AstDataType| {
            Error::UnsupportedStatement(format!("data type `{dt}` is not supported"))
        };

        let int = |sign, data_type| {
            Ok(schema::DataType::Integer { sign, data_type })
        };

        match &self {
            AstDataType::Bool | AstDataType::Boolean => Ok(schema::DataType::Boolean),
            AstDataType::TinyInt(None) => int(schema::SignedSign::Signed, schema::IntegerType::TinyInt),
            AstDataType::TinyIntUnsigned(None) => {
                int(schema::SignedSign::UnSigned, schema::IntegerType::TinyInt)
            }
            AstDataType::SmallInt(None) | AstDataType::Int2(None) => {
                int(schema::SignedSign::Signed, schema::IntegerType::SmallInt)
            }
            AstDataType::SmallIntUnsigned(None) | AstDataType::Int2Unsigned(None) => {
                int(schema::SignedSign::UnSigned, schema::IntegerType::SmallInt)
            }
            AstDataType::Int(None) | AstDataType::Integer(None) | AstDataType::Int4(None) => {
                int(schema::SignedSign::Signed, schema::IntegerType::Int)
            }
            AstDataType::IntUnsigned(None)
            | AstDataType::IntegerUnsigned(None)
            | AstDataType::Int4Unsigned(None) => {
                int(schema::SignedSign::UnSigned, schema::IntegerType::Int)
            }
            AstDataType::BigInt(None) | AstDataType::Int8(None) => {
                int(schema::SignedSign::Signed, schema::IntegerType::BigInt)
            }
            AstDataType::BigIntUnsigned(None) | AstDataType::Int8Unsigned(None) => {
                int(schema::SignedSign::UnSigned, schema::IntegerType::BigInt)
            }
            AstDataType::Char(Some(CharacterLength::IntegerLength { length, unit: None }))
            | AstDataType::Character(Some(CharacterLength::IntegerLength {
                length,
                unit: None,
            })) => {
                let len = usize::try_from(*length).map_err(|_| unsupported(&self))?;
                Ok(schema::DataType::Char(len))
            }
            AstDataType::Varchar(Some(CharacterLength::IntegerLength { length, unit: None }))
            | AstDataType::CharVarying(Some(CharacterLength::IntegerLength {
                length,
                unit: None,
            }))
            | AstDataType::CharacterVarying(Some(CharacterLength::IntegerLength {
                length,
                unit: None,
            })) => {
                let len = usize::try_from(*length).map_err(|_| unsupported(&self))?;
                Ok(schema::DataType::Varchar(len))
            }
            AstDataType::Text => Ok(schema::DataType::Text),
            AstDataType::Date => Ok(schema::DataType::Date),
            AstDataType::Time(None, TimezoneInfo::None) => Ok(schema::DataType::Time),
            AstDataType::Timestamp(None, TimezoneInfo::None) | AstDataType::Datetime(None) => {
                Ok(schema::DataType::TimeStamp)
            }
            AstDataType::Bytea => Ok(schema::DataType::ByteA),
            _ => Err(unsupported(&self)),
        }
    }
}

fn bind_column_option(
    opt: sqlparser::ast::ColumnOptionDef,
    data_type: &schema::DataType,
) -> Result<schema::ColumnOption> {
    if opt.name.is_some() {
        return Err(Error::UnsupportedStatement(format!(
            "named column option `{opt}` is not supported"
        )));
    }

    match opt.option {
        sqlparser::ast::ColumnOption::Null => Ok(schema::ColumnOption::Null),
        sqlparser::ast::ColumnOption::NotNull => Ok(schema::ColumnOption::NotNull),
        sqlparser::ast::ColumnOption::Default(expr) => match expr {
            sqlparser::ast::Expr::Value(val) => {
                Ok(schema::ColumnOption::Default(bind_default_value(val.value, data_type)?))
            }
            _ => Err(Error::UnsupportedStatement(format!(
                "default expression `{expr}` is not supported"
            ))),
        },
        _ => Err(Error::UnsupportedStatement(format!(
            "column option `{}` is not supported",
            opt.option
        ))),
    }
}

fn bind_default_value(
    val: sqlparser::ast::Value,
    data_type: &schema::DataType,
) -> Result<data::Value> {
    use schema::{DataType, IntegerType, SignedSign};
    use sqlparser::ast::Value as AstValue;

    if matches!(val, AstValue::Null) {
        return Ok(data::Value::Null);
    }

    let mismatch = |detail: &str| {
        Error::UnsupportedStatement(format!(
            "default value `{detail}` is not valid for column type `{data_type:?}`"
        ))
    };

    match (data_type, val) {
        (DataType::Boolean, AstValue::Boolean(b)) => Ok(data::Value::Bool(b)),
        (DataType::Integer { sign, data_type: int_ty }, AstValue::Number(n, false)) => {
            if matches!(sign, SignedSign::UnSigned) && n.starts_with('-') {
                return Err(mismatch(&n));
            }
            match int_ty {
                IntegerType::TinyInt => n.parse::<i8>().map(data::Value::TinyInt).map_err(|_| mismatch(&n)),
                IntegerType::SmallInt => n.parse::<i16>().map(data::Value::SmallInt).map_err(|_| mismatch(&n)),
                IntegerType::Int => n.parse::<i32>().map(data::Value::Int).map_err(|_| mismatch(&n)),
                IntegerType::BigInt => n.parse::<i64>().map(data::Value::BigInt).map_err(|_| mismatch(&n)),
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

fn ensure_supported(stmt: &sqlparser::ast::CreateTable) -> Result<()> {
    let sqlparser::ast::CreateTable {
        or_replace,
        temporary,
        unlogged,
        external,
        dynamic,
        global,
        if_not_exists: _,
        transient,
        volatile,
        iceberg,
        snapshot,
        name: _,
        columns: _,
        constraints,
        hive_distribution,
        hive_formats,
        table_options,
        file_format,
        location,
        query,
        sqlite_table_options,
        like,
        clone,
        version,
        comment,
        on_commit,
        on_cluster,
        primary_key,
        order_by,
        partition_by,
        cluster_by,
        clustered_by,
        inherits,
        partition_of,
        for_values,
        copy_grants,
        enable_schema_evolution,
        change_tracking,
        data_retention_time_in_days,
        max_data_extension_time_in_days,
        default_ddl_collation,
        with_aggregation_policy,
        with_row_access_policy,
        with_storage_lifecycle_policy,
        with_tags,
        external_volume,
        with_connection,
        base_location,
        catalog,
        catalog_sync,
        storage_serialization_policy,
        target_lag,
        warehouse,
        refresh_mode,
        initialize,
        require_user,
        diststyle,
        distkey,
        sortkey,
        backup,
        multiset,
        fallback,
        with_data,
    } = stmt;

    let checks = [
        (*or_replace, "or_replace"),
        (*temporary, "temporary"),
        (*unlogged, "unlogged"),
        (*external, "external"),
        (*dynamic, "dynamic"),
        (global.is_some(), "global"),
        (*transient, "transient"),
        (*volatile, "volatile"),
        (*iceberg, "iceberg"),
        (*snapshot, "snapshot"),
        (!constraints.is_empty(), "constraints"),
        (
            *hive_distribution != sqlparser::ast::HiveDistributionStyle::NONE,
            "hive_distribution",
        ),
        (hive_formats.is_some(), "hive_formats"),
        (
            *table_options != sqlparser::ast::CreateTableOptions::None,
            "table_options",
        ),
        (file_format.is_some(), "file_format"),
        (location.is_some(), "location"),
        (query.is_some(), "query"),
        (
            sqlite_table_options.leading_comma || !sqlite_table_options.options.is_empty(),
            "sqlite_table_options",
        ),
        (like.is_some(), "like"),
        (clone.is_some(), "clone"),
        (version.is_some(), "version"),
        (comment.is_some(), "comment"),
        (on_commit.is_some(), "on_commit"),
        (on_cluster.is_some(), "on_cluster"),
        (primary_key.is_some(), "primary_key"),
        (order_by.is_some(), "order_by"),
        (partition_by.is_some(), "partition_by"),
        (cluster_by.is_some(), "cluster_by"),
        (clustered_by.is_some(), "clustered_by"),
        (inherits.is_some(), "inherits"),
        (partition_of.is_some(), "partition_of"),
        (for_values.is_some(), "for_values"),
        (*copy_grants, "copy_grants"),
        (enable_schema_evolution.is_some(), "enable_schema_evolution"),
        (change_tracking.is_some(), "change_tracking"),
        (
            data_retention_time_in_days.is_some(),
            "data_retention_time_in_days",
        ),
        (
            max_data_extension_time_in_days.is_some(),
            "max_data_extension_time_in_days",
        ),
        (default_ddl_collation.is_some(), "default_ddl_collation"),
        (with_aggregation_policy.is_some(), "with_aggregation_policy"),
        (with_row_access_policy.is_some(), "with_row_access_policy"),
        (
            with_storage_lifecycle_policy.is_some(),
            "with_storage_lifecycle_policy",
        ),
        (with_tags.is_some(), "with_tags"),
        (external_volume.is_some(), "external_volume"),
        (with_connection.is_some(), "with_connection"),
        (base_location.is_some(), "base_location"),
        (catalog.is_some(), "catalog"),
        (catalog_sync.is_some(), "catalog_sync"),
        (
            storage_serialization_policy.is_some(),
            "storage_serialization_policy",
        ),
        (target_lag.is_some(), "target_lag"),
        (warehouse.is_some(), "warehouse"),
        (refresh_mode.is_some(), "refresh_mode"),
        (initialize.is_some(), "initialize"),
        (*require_user, "require_user"),
        (diststyle.is_some(), "diststyle"),
        (distkey.is_some(), "distkey"),
        (sortkey.is_some(), "sortkey"),
        (backup.is_some(), "backup"),
        (multiset.is_some(), "multiset"),
        (fallback.is_some(), "fallback"),
        (with_data.is_some(), "with_data"),
    ];

    for (present, field) in checks {
        if present {
            return Err(Error::UnsupportedStatement(format!(
                "{field} on create table is not supported"
            )));
        }
    }

    Ok(())
}

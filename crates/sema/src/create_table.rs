use crate::{Bind, CreateTable, Error, Result, Statement};

impl Bind for sqlparser::ast::CreateTable {
    type Output = Statement;

    fn bind(self) -> Result<Self::Output> {
        ensure_supported(&self)?;

        let name = match self.name.0.as_slice() {
            [sqlparser::ast::ObjectNamePart::Identifier(ident)] => ident.value.clone(),
            _ => {
                return Err(Error::UnsupportedStatement(format!(
                    "table name `{}` on create table is not supported",
                    self.name
                )));
            }
        };

        let columns = self
            .columns
            .into_iter()
            .map(Bind::bind)
            .collect::<Result<Vec<_>>>()?;

        Ok(Statement::CreateTable(CreateTable { name, columns }))
    }
}

impl Bind for sqlparser::ast::ColumnDef {
    type Output = schema::Column;

    fn bind(self) -> Result<Self::Output> {
        let r#type = self.data_type.bind()?;
        let options = self
            .options
            .into_iter()
            .map(Bind::bind)
            .collect::<Result<Vec<_>>>()?;

        Ok(schema::Column {
            name: self.name.value,
            r#type,
            options,
        })
    }
}

impl Bind for sqlparser::ast::DataType {
    type Output = schema::DataType;

    fn bind(self) -> Result<Self::Output> {
        use sqlparser::ast::{CharacterLength, DataType as AstDataType, ExactNumberInfo, TimezoneInfo};

        let unsupported = |dt: &AstDataType| {
            Error::UnsupportedStatement(format!("data type `{dt}` is not supported"))
        };

        match &self {
            AstDataType::Bool | AstDataType::Boolean => Ok(schema::DataType::Boolean),
            AstDataType::TinyInt(None) => Ok(schema::DataType::TinyInt),
            AstDataType::SmallInt(None) | AstDataType::Int2(None) => Ok(schema::DataType::SmallInt),
            AstDataType::Int(None) | AstDataType::Integer(None) | AstDataType::Int4(None) => {
                Ok(schema::DataType::Int)
            }
            AstDataType::BigInt(None) | AstDataType::Int8(None) => Ok(schema::DataType::BigInt),
            AstDataType::Float(ExactNumberInfo::None) | AstDataType::Real | AstDataType::Float4 => {
                Ok(schema::DataType::Float)
            }
            AstDataType::Double(ExactNumberInfo::None)
            | AstDataType::DoublePrecision
            | AstDataType::Float8 => Ok(schema::DataType::Double),
            AstDataType::Decimal(ExactNumberInfo::PrecisionAndScale(p, s))
            | AstDataType::Numeric(ExactNumberInfo::PrecisionAndScale(p, s))
            | AstDataType::Dec(ExactNumberInfo::PrecisionAndScale(p, s)) => {
                let precision = usize::try_from(*p).map_err(|_| unsupported(&self))?;
                let scale = usize::try_from(*s).map_err(|_| unsupported(&self))?;
                Ok(schema::DataType::Decimal { precision, scale })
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
            AstDataType::Interval {
                fields: None,
                precision: None,
            } => Ok(schema::DataType::Interval),
            AstDataType::Blob(None) => Ok(schema::DataType::Blob),
            AstDataType::Bytea => Ok(schema::DataType::ByteA),
            _ => Err(unsupported(&self)),
        }
    }
}

impl Bind for sqlparser::ast::ColumnOptionDef {
    type Output = schema::ColumnOption;

    fn bind(self) -> Result<Self::Output> {
        if self.name.is_some() {
            return Err(Error::UnsupportedStatement(format!(
                "named column option `{self}` is not supported"
            )));
        }

        match self.option {
            sqlparser::ast::ColumnOption::Null => Ok(schema::ColumnOption::Null),
            sqlparser::ast::ColumnOption::NotNull => Ok(schema::ColumnOption::NotNull),
            _ => Err(Error::UnsupportedStatement(format!(
                "column option `{}` is not supported",
                self.option
            ))),
        }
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
        if_not_exists,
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
        (*if_not_exists, "if_not_exists"),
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

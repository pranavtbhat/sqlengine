use schema::{ColumnOption, DataType, IntegerType, SignedSign};

use crate::{Record, Value};

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ValidationError {
    #[error("column count mismatch: expected {expected}, got {actual}")]
    ColumnCountMismatch { expected: usize, actual: usize },
    #[error("column `{column}` cannot be null")]
    NullConstraint { column: String },
    #[error("type mismatch on column `{column}`: expected {expected:?}, got {actual:?}")]
    TypeMismatch {
        column: String,
        expected: DataType,
        actual: Value,
    },
    #[error("value too long for column `{column}`: max length {max_len}, got {actual_len}")]
    ValueTooLong {
        column: String,
        max_len: usize,
        actual_len: usize,
    },
    #[error("unsigned integer column `{column}` cannot be negative")]
    NegativeUnsigned { column: String },
}

pub fn validate(schema: &schema::Table, record: &Record) -> Result<(), ValidationError> {
    let values = record.values();
    if values.len() != schema.columns.len() {
        return Err(ValidationError::ColumnCountMismatch {
            expected: schema.columns.len(),
            actual: values.len(),
        });
    }

    for (col, val) in schema.columns.iter().zip(values) {
        if matches!(val, Value::Null) {
            if col.options.contains(&ColumnOption::NotNull) {
                return Err(ValidationError::NullConstraint {
                    column: col.name.clone(),
                });
            }
            continue;
        }

        match (&col.r#type, val) {
            (DataType::Boolean, Value::Bool(_))
            | (DataType::Text, Value::Text(_))
            | (DataType::Date, Value::Date(_))
            | (DataType::Time, Value::Time(_))
            | (DataType::TimeStamp, Value::Timestamp(_))
            | (DataType::ByteA, Value::ByteA(_)) => {}
            (
                DataType::Integer {
                    sign,
                    data_type: IntegerType::TinyInt,
                },
                Value::TinyInt(v),
            ) => {
                if *sign == SignedSign::UnSigned && *v < 0 {
                    return Err(ValidationError::NegativeUnsigned {
                        column: col.name.clone(),
                    });
                }
            }
            (
                DataType::Integer {
                    sign,
                    data_type: IntegerType::SmallInt,
                },
                Value::SmallInt(v),
            ) => {
                if *sign == SignedSign::UnSigned && *v < 0 {
                    return Err(ValidationError::NegativeUnsigned {
                        column: col.name.clone(),
                    });
                }
            }
            (
                DataType::Integer {
                    sign,
                    data_type: IntegerType::Int,
                },
                Value::Int(v),
            ) => {
                if *sign == SignedSign::UnSigned && *v < 0 {
                    return Err(ValidationError::NegativeUnsigned {
                        column: col.name.clone(),
                    });
                }
            }
            (
                DataType::Integer {
                    sign,
                    data_type: IntegerType::BigInt,
                },
                Value::BigInt(v),
            ) => {
                if *sign == SignedSign::UnSigned && *v < 0 {
                    return Err(ValidationError::NegativeUnsigned {
                        column: col.name.clone(),
                    });
                }
            }
            (DataType::Char(max_len), Value::Char(s)) => {
                let actual_len = s.chars().count();
                if actual_len > *max_len {
                    return Err(ValidationError::ValueTooLong {
                        column: col.name.clone(),
                        max_len: *max_len,
                        actual_len,
                    });
                }
            }
            (DataType::Varchar(max_len), Value::VarChar(s)) => {
                let actual_len = s.chars().count();
                if actual_len > *max_len {
                    return Err(ValidationError::ValueTooLong {
                        column: col.name.clone(),
                        max_len: *max_len,
                        actual_len,
                    });
                }
            }
            _ => {
                return Err(ValidationError::TypeMismatch {
                    column: col.name.clone(),
                    expected: col.r#type.clone(),
                    actual: val.clone(),
                });
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::Table;

    fn test_schema() -> Arc<schema::Table> {
        Arc::new(schema::Table {
            name: "users".to_string(),
            columns: vec![
                schema::Column {
                    idx: 0,
                    name: "id".to_string(),
                    r#type: DataType::Integer {
                        sign: SignedSign::UnSigned,
                        data_type: IntegerType::Int,
                    },
                    options: vec![ColumnOption::NotNull],
                },
                schema::Column {
                    idx: 1,
                    name: "name".to_string(),
                    r#type: DataType::Varchar(4),
                    options: vec![],
                },
            ],
        })
    }

    #[test]
    fn push_validated_accepts_valid_and_nullable_records() {
        let mut table = Table::new(test_schema());
        assert_eq!(
            table.push_validated(Record::new(vec![Value::Int(1), Value::Null])),
            Ok(())
        );
        assert_eq!(
            table.push_validated(Record::new(vec![
                Value::Int(2),
                Value::VarChar("abcd".to_string()),
            ])),
            Ok(())
        );
    }

    #[test]
    fn push_validated_rejects_invalid_records() {
        let mut table = Table::new(test_schema());

        assert_eq!(
            table.push_validated(Record::new(vec![Value::Int(1)])),
            Err(ValidationError::ColumnCountMismatch {
                expected: 2,
                actual: 1,
            })
        );

        assert_eq!(
            table.push_validated(Record::new(vec![Value::Null, Value::Null])),
            Err(ValidationError::NullConstraint {
                column: "id".to_string(),
            })
        );

        assert_eq!(
            table.push_validated(Record::new(vec![Value::Int(-1), Value::Null])),
            Err(ValidationError::NegativeUnsigned {
                column: "id".to_string(),
            })
        );

        assert_eq!(
            table.push_validated(Record::new(vec![
                Value::Int(1),
                Value::VarChar("abcde".to_string()),
            ])),
            Err(ValidationError::ValueTooLong {
                column: "name".to_string(),
                max_len: 4,
                actual_len: 5,
            })
        );

        assert!(matches!(
            table.push_validated(Record::new(vec![Value::Bool(true), Value::Null])),
            Err(ValidationError::TypeMismatch { column, .. }) if column == "id"
        ));
    }
}

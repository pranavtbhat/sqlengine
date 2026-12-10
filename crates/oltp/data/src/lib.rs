use std::fmt;
use std::sync::Arc;

pub use schema::{Date, Time, Timestamp, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct Record(Vec<Value>);

impl Record {
    pub fn new_with_defaults(table: &schema::Table) -> Self {
        let values = table
            .columns
            .iter()
            .map(|col| {
                col.options
                    .iter()
                    .find_map(|opt| match opt {
                        schema::ColumnOption::Default(val) => Some(val.clone()),
                        _ => None,
                    })
                    .unwrap_or(Value::Null)
            })
            .collect();

        Self(values)
    }

    pub fn values(&self) -> &[Value] {
        &self.0
    }
}

pub struct Table {
    schema: Arc<schema::Table>,
    storage: Vec<Record>,
}

impl Table {
    pub fn new(schema: Arc<schema::Table>) -> Self {
        Self { schema, storage: Vec::new() }
    }
}

impl fmt::Display for Table {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.schema.columns.is_empty() {
            return Ok(());
        }

        let mut widths: Vec<usize> = self
            .schema
            .columns
            .iter()
            .map(|col| col.name.chars().count())
            .collect();

        let rows: Vec<Vec<String>> = self
            .storage
            .iter()
            .map(|record| {
                record
                    .values()
                    .iter()
                    .enumerate()
                    .map(|(i, val)| {
                        let s = val.to_string();
                        if let Some(w) = widths.get_mut(i) {
                            *w = (*w).max(s.chars().count());
                        }
                        s
                    })
                    .collect()
            })
            .collect();

        let write_border = |f: &mut fmt::Formatter<'_>| -> fmt::Result {
            for w in &widths {
                f.write_str("+")?;
                for _ in 0..(*w + 2) {
                    f.write_str("-")?;
                }
            }
            f.write_str("+")
        };

        let write_row = |f: &mut fmt::Formatter<'_>, cells: &[&str]| -> fmt::Result {
            for (cell, w) in cells.iter().zip(&widths) {
                write!(f, "| {:<w$} ", cell, w = *w)?;
            }
            f.write_str("|")
        };

        write_border(f)?;
        writeln!(f)?;

        let headers: Vec<&str> = self
            .schema
            .columns
            .iter()
            .map(|col| col.name.as_str())
            .collect();
        write_row(f, &headers)?;
        writeln!(f)?;
        write_border(f)?;

        if !rows.is_empty() {
            for row in &rows {
                writeln!(f)?;
                let cells: Vec<&str> = row.iter().map(String::as_str).collect();
                write_row(f, &cells)?;
            }
            writeln!(f)?;
            write_border(f)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_schema() -> Arc<schema::Table> {
        Arc::new(schema::Table {
            name: "items".to_string(),
            columns: vec![
                schema::Column {
                    idx: 0,
                    name: "id".to_string(),
                    r#type: schema::DataType::Integer {
                        sign: schema::SignedSign::Signed,
                        data_type: schema::IntegerType::Int,
                    },
                    options: vec![],
                },
                schema::Column {
                    idx: 1,
                    name: "Col 2".to_string(),
                    r#type: schema::DataType::Text,
                    options: vec![],
                },
                schema::Column {
                    idx: 2,
                    name: "Col 3".to_string(),
                    r#type: schema::DataType::Boolean,
                    options: vec![],
                },
            ],
        })
    }

    #[test]
    fn display_empty_table() {
        let table = Table::new(sample_schema());
        let expected = "\
+----+-------+-------+
| id | Col 2 | Col 3 |
+----+-------+-------+";
        assert_eq!(table.to_string(), expected);
    }

    #[test]
    fn display_table_with_rows() {
        let mut table = Table::new(sample_schema());
        table.storage.push(Record(vec![
            Value::Int(1),
            Value::VarChar("Val 2".to_string()),
            Value::Bool(true),
        ]));
        table.storage.push(Record(vec![
            Value::Int(1000),
            Value::Null,
            Value::Bool(false),
        ]));

        let expected = "\
+------+-------+-------+
| id   | Col 2 | Col 3 |
+------+-------+-------+
| 1    | Val 2 | true  |
| 1000 | NULL  | false |
+------+-------+-------+";
        assert_eq!(table.to_string(), expected);
    }
}
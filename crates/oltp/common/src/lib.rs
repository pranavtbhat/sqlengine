use std::sync::{Arc, Mutex};

use dashmap::DashMap;

pub struct Db {
    pub schema: Arc<schema::Db>,
    pub tables: DashMap<String, Arc<Mutex<data::Table>>>,
}

impl Db {
    pub fn new(schema: Arc<schema::Db>) -> Self {
        let tables = DashMap::new();
        for entry in schema.tables.iter() {
            tables.insert(
                entry.key().clone(),
                Arc::new(Mutex::new(data::Table::new(Arc::clone(entry.value())))),
            );
        }
        Self { schema, tables }
    }
}

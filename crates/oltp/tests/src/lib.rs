#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use fs::MemoryFs;
    use oltp::{Engine, ExecutionResult, SqlEngine};
    use schema::{ColumnOption, DataType, IntegerType, SignedSign};

    async fn exec_all(engine: &mut Engine, sql: &str) -> Vec<ExecutionResult> {
        let stmts = match oltp::parse(sql) {
            Ok(stmts) => stmts,
            Err(err) => return vec![ExecutionResult::Error(Box::new(err))],
        };
        let mut results = Vec::with_capacity(stmts.len());
        for stmt in stmts {
            let res = engine.execute_sql(stmt).await;
            let stop = res.is_err();
            results.push(res);
            if stop {
                break;
            }
        }
        results
    }

    async fn exec_ok(engine: &mut Engine, sql: &str) -> bool {
        let results = exec_all(engine, sql).await;
        !results.is_empty() && results.iter().all(ExecutionResult::is_ok)
    }

    async fn exec_err(engine: &mut Engine, sql: &str) -> bool {
        exec_all(engine, sql)
            .await
            .into_iter()
            .any(|res| res.is_err())
    }

    #[tokio::test]
    async fn create_and_use_database() {
        let mem_fs = Arc::new(MemoryFs::new());
        let mut engine = Engine::bootstrap("test_db", mem_fs.clone())
            .await
            .expect("bootstrap failed");

        assert!(engine.current_db().is_none());

        // Using a non-existent database should fail in sema.
        assert!(exec_err(&mut engine, "USE app;").await);

        // Create and switch to the database.
        assert!(exec_ok(&mut engine, "CREATE DATABASE app; USE app;").await);

        assert!(engine.schemas().0.contains_key("app"));
        assert_eq!(
            engine.current_db().map(|db| db.schema.name.as_str()),
            Some("app")
        );

        // Creating the same database without IF NOT EXISTS should fail.
        assert!(exec_err(&mut engine, "CREATE DATABASE app;").await);
        // With IF NOT EXISTS it should succeed.
        assert!(exec_ok(&mut engine, "CREATE DATABASE IF NOT EXISTS app;").await);

        engine.shutdown().await.expect("shutdown failed");

        // Re-bootstrapping from the same MemoryFs should restore the persisted database.
        let reloaded = Engine::bootstrap("test_db", mem_fs)
            .await
            .expect("re-bootstrap failed");
        assert!(reloaded.schemas().0.contains_key("app"));
    }

    #[tokio::test]
    async fn create_table_persists_columns_and_schema() {
        let mem_fs = Arc::new(MemoryFs::new());
        let mut engine = Engine::bootstrap("test_db", mem_fs.clone())
            .await
            .expect("bootstrap failed");

        // Creating a table with no current database selected should fail.
        assert!(exec_err(&mut engine, "CREATE TABLE users (id INT);").await);

        assert!(
            exec_ok(
                &mut engine,
                "CREATE DATABASE app;
                 USE app;
                 CREATE TABLE users (
                     name VARCHAR(32) NOT NULL,
                     age INT,
                     address TEXT
                 );",
            )
            .await
        );

        let db = engine.current_db().expect("expected current_db");
        let table = db.schema.tables.get("users").expect("expected users table");
        assert_eq!(table.name, "users");
        assert_eq!(table.columns.len(), 3);
        assert_eq!(table.columns[0].name, "name");
        assert_eq!(table.columns[0].r#type, DataType::Varchar(32));
        assert_eq!(table.columns[0].options, vec![ColumnOption::NotNull]);
        assert_eq!(table.columns[1].name, "age");
        assert_eq!(
            table.columns[1].r#type,
            DataType::Integer {
                sign: SignedSign::Signed,
                data_type: IntegerType::Int,
            }
        );
        assert_eq!(table.columns[2].name, "address");
        assert_eq!(table.columns[2].r#type, DataType::Text);
        drop(table);

        // Duplicate table without IF NOT EXISTS fails; with IF NOT EXISTS succeeds.
        assert!(exec_err(&mut engine, "CREATE TABLE users (id INT);").await);
        assert!(exec_ok(&mut engine, "CREATE TABLE IF NOT EXISTS users (id INT);").await);

        engine.shutdown().await.expect("shutdown failed");

        let reloaded = Engine::bootstrap("test_db", mem_fs)
            .await
            .expect("re-bootstrap failed");
        let reloaded_db = reloaded.schemas().0.get("app").expect("expected app db");
        let reloaded_table = reloaded_db
            .tables
            .get("users")
            .expect("expected persisted users table");
        assert_eq!(reloaded_table.columns.len(), 3);
    }

    #[tokio::test]
    async fn create_table_with_column_defaults() {
        let mem_fs = Arc::new(MemoryFs::new());
        let mut engine = Engine::bootstrap("test_db", mem_fs)
            .await
            .expect("bootstrap failed");

        assert!(
            exec_ok(
                &mut engine,
                "CREATE DATABASE app;
                 USE app;
                 CREATE TABLE items (
                     id INT,
                     active BOOLEAN DEFAULT true,
                     label VARCHAR(16) DEFAULT 'untitled',
                     count TINYINT DEFAULT 7
                 );",
            )
            .await
        );

        // Non-value default expression and type-mismatched defaults should be rejected.
        assert!(exec_err(&mut engine, "CREATE TABLE bad (x INT DEFAULT (1 + 2));").await);
        assert!(exec_err(&mut engine, "CREATE TABLE bad_type (x INT DEFAULT 'hello');").await);
        assert!(exec_err(&mut engine, "CREATE TABLE bad_null (x INT NOT NULL DEFAULT NULL);").await);
        assert!(exec_err(&mut engine, "CREATE TABLE bad_null2 (x INT DEFAULT NULL NOT NULL);").await);

        let db = engine.current_db().expect("expected current_db");
        let table = db.schema.tables.get("items").expect("expected items table");
        assert_eq!(
            table.columns[1].options,
            vec![ColumnOption::Default(data::Value::Bool(true))]
        );
        assert_eq!(
            table.columns[2].options,
            vec![ColumnOption::Default(data::Value::VarChar(
                "untitled".to_string()
            ))]
        );
        assert_eq!(
            table.columns[3].options,
            vec![ColumnOption::Default(data::Value::TinyInt(7))]
        );

        let record = data::Record::new_with_defaults(&table);
        assert_eq!(
            record.values(),
            &[
                data::Value::Null,
                data::Value::Bool(true),
                data::Value::VarChar("untitled".to_string()),
                data::Value::TinyInt(7),
            ]
        );
    }

    #[tokio::test]
    async fn drop_table_removes_schema() {
        let mem_fs = Arc::new(MemoryFs::new());
        let mut engine = Engine::bootstrap("test_db", mem_fs.clone())
            .await
            .expect("bootstrap failed");

        // Dropping a table without a selected database should fail.
        assert!(exec_err(&mut engine, "DROP TABLE users;").await);

        assert!(exec_ok(&mut engine, "CREATE DATABASE app; USE app;").await);

        // Dropping a non-existent table should fail.
        assert!(exec_err(&mut engine, "DROP TABLE users;").await);

        // Compound names, IF EXISTS, and multiple tables should be rejected.
        assert!(exec_err(&mut engine, "DROP TABLE app.users;").await);
        assert!(exec_err(&mut engine, "DROP TABLE IF EXISTS users;").await);
        assert!(exec_err(&mut engine, "DROP TABLE a, b;").await);

        let results = exec_all(&mut engine, "CREATE TABLE users (id INT); DROP TABLE users;").await;
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(ExecutionResult::is_ok));

        let db = engine.current_db().expect("expected current_db");
        assert!(!db.tables.contains_key("users"));

        // Dropping the already-dropped table should fail, and re-creating it should succeed.
        assert!(exec_err(&mut engine, "DROP TABLE users;").await);
        assert!(exec_ok(&mut engine, "CREATE TABLE users (id INT); DROP TABLE users;").await);

        engine.shutdown().await.expect("shutdown failed");

        let reloaded = Engine::bootstrap("test_db", mem_fs)
            .await
            .expect("re-bootstrap failed");
        let reloaded_db = reloaded.schemas().0.get("app").expect("expected app db");
        assert!(!reloaded_db.tables.contains_key("users"));
    }

    #[tokio::test]
    async fn show_databases_returns_table() {
        let mem_fs = Arc::new(MemoryFs::new());
        let mut engine = Engine::bootstrap("test_db", mem_fs)
            .await
            .expect("bootstrap failed");

        assert!(exec_err(&mut engine, "SHOW TERSE DATABASES;").await);

        assert!(
            exec_ok(
                &mut engine,
                "CREATE DATABASE alpha;
                 USE alpha;
                 CREATE TABLE users (id INT);
                 CREATE TABLE orders (id INT);
                 CREATE DATABASE beta;",
            )
            .await
        );

        let mut results = exec_all(&mut engine, "SHOW DATABASES;").await;
        assert_eq!(results.len(), 1);
        match results.pop().unwrap() {
            ExecutionResult::Table(table) => {
                let expected = "\
+----------+---------------+
| database | tables        |
+----------+---------------+
| alpha    | orders, users |
| beta     |               |
+----------+---------------+";
                assert_eq!(table.to_string(), expected);
            }
            _ => panic!("expected ExecutionResult::Table"),
        }
    }

    #[tokio::test]
    async fn show_tables_returns_table() {
        let mem_fs = Arc::new(MemoryFs::new());
        let mut engine = Engine::bootstrap("test_db", mem_fs)
            .await
            .expect("bootstrap failed");

        // SHOW TABLES without a selected database should fail.
        assert!(exec_err(&mut engine, "SHOW TABLES;").await);
        // Options are not supported.
        assert!(exec_err(&mut engine, "SHOW FULL TABLES;").await);
        assert!(exec_err(&mut engine, "SHOW TABLES FROM app;").await);

        assert!(
            exec_ok(
                &mut engine,
                "CREATE DATABASE app;
                 USE app;
                 CREATE TABLE users (id INT, name VARCHAR(32) NOT NULL);
                 CREATE TABLE orders (order_id INT);",
            )
            .await
        );

        let mut results = exec_all(&mut engine, "SHOW TABLES;").await;
        assert_eq!(results.len(), 1);
        match results.pop().unwrap() {
            ExecutionResult::Table(table) => {
                let expected = "\
+--------+------------+----------+
| name   | type       | columns  |
+--------+------------+----------+
| orders | BASE TABLE | order_id |
| users  | BASE TABLE | id, name |
+--------+------------+----------+";
                assert_eq!(table.to_string(), expected);
            }
            _ => panic!("expected ExecutionResult::Table"),
        }
    }

    #[tokio::test]
    async fn table_rows_persist_as_jsonl_across_restart() {
        use fs::Filesystem;
        use std::path::Path;

        let mem_fs = Arc::new(MemoryFs::new());
        let mut engine = Engine::bootstrap("test_db", mem_fs.clone())
            .await
            .expect("bootstrap failed");

        assert!(
            exec_ok(
                &mut engine,
                "CREATE DATABASE app;
                 USE app;
                 CREATE TABLE items (id INT, label VARCHAR(16));",
            )
            .await
        );
        let items_schema = engine
            .current_db()
            .unwrap()
            .schema
            .tables
            .get("items")
            .unwrap()
            .clone();
        engine.shutdown().await.expect("shutdown failed");

        // Empty table should be dumped as an empty file in the storage directory.
        let table_path = Path::new("test_db").join("app").join("items");
        let empty_bytes = mem_fs.read(&table_path).await.expect("expected items file");
        assert!(empty_bytes.is_empty());

        // Seed JSONL rows and verify bootstrap loads them into the table.
        let mut seeded = data::Table::new(items_schema);
        seeded
            .push_validated(data::Record::new(vec![
                data::Value::Int(1),
                data::Value::VarChar("widget".to_string()),
            ]))
            .unwrap();
        seeded
            .push_validated(data::Record::new(vec![
                data::Value::Int(2),
                data::Value::Null,
            ]))
            .unwrap();
        let seeded_bytes = seeded.to_jsonl().unwrap();
        mem_fs.write(&table_path, &seeded_bytes).await.unwrap();

        let mut reloaded = Engine::bootstrap("test_db", mem_fs.clone())
            .await
            .expect("re-bootstrap failed");
        assert!(exec_ok(&mut reloaded, "USE app;").await);
        let db = reloaded.current_db().expect("expected current_db");
        let items = db.tables.get("items").expect("expected items table");
        assert_eq!(items.lock().unwrap().rows(), seeded.rows());
        drop(items);

        reloaded.shutdown().await.expect("second shutdown failed");
        let persisted_bytes = mem_fs.read(&table_path).await.unwrap();
        assert_eq!(persisted_bytes, seeded_bytes);
    }

    #[tokio::test]
    async fn insert_appends_validated_rows_and_persists() {
        let mem_fs = Arc::new(MemoryFs::new());
        let mut engine = Engine::bootstrap("test_db", mem_fs.clone())
            .await
            .expect("bootstrap failed");

        assert!(
            exec_ok(
                &mut engine,
                "CREATE DATABASE app;
                 USE app;
                 CREATE TABLE users (
                     id INT NOT NULL,
                     name VARCHAR(16),
                     active BOOLEAN DEFAULT true
                 );
                 INSERT INTO users VALUES (1, 'alice', false);
                 INSERT INTO users (name, id) VALUES ('bob', 2), (NULL, 3);",
            )
            .await
        );

        let expected_rows = vec![
            data::Record::new(vec![
                data::Value::Int(1),
                data::Value::VarChar("alice".to_string()),
                data::Value::Bool(false),
            ]),
            data::Record::new(vec![
                data::Value::Int(2),
                data::Value::VarChar("bob".to_string()),
                data::Value::Bool(true),
            ]),
            data::Record::new(vec![
                data::Value::Int(3),
                data::Value::Null,
                data::Value::Bool(true),
            ]),
        ];

        {
            let db = engine.current_db().expect("expected current_db");
            let users = db.tables.get("users").expect("expected users table");
            assert_eq!(users.lock().unwrap().rows(), expected_rows.as_slice());
        }

        engine.shutdown().await.expect("shutdown failed");

        let mut reloaded = Engine::bootstrap("test_db", mem_fs)
            .await
            .expect("re-bootstrap failed");
        assert!(exec_ok(&mut reloaded, "USE app;").await);
        let db = reloaded.current_db().expect("expected current_db");
        let users = db.tables.get("users").expect("expected users table");
        assert_eq!(users.lock().unwrap().rows(), expected_rows.as_slice());
    }

    #[tokio::test]
    async fn select_star_returns_table() {
        let mem_fs = Arc::new(MemoryFs::new());
        let mut engine = Engine::bootstrap("test_db", mem_fs)
            .await
            .expect("bootstrap failed");

        assert!(
            exec_ok(
                &mut engine,
                "CREATE DATABASE app;
                 USE app;
                 CREATE TABLE users (id INT NOT NULL, name VARCHAR(16));
                 INSERT INTO users VALUES (1, 'alice'), (2, 'bob');",
            )
            .await
        );

        let stmts = oltp::parse("SELECT * FROM users;").unwrap();
        let res = engine.execute_sql(stmts.into_iter().next().unwrap()).await;
        match res {
            ExecutionResult::Table(table) => {
                let rendered = table.to_string();
                assert!(rendered.contains("id"), "unexpected output:\n{rendered}");
                assert!(rendered.contains("name"), "unexpected output:\n{rendered}");
                assert!(rendered.contains("alice"), "unexpected output:\n{rendered}");
                assert!(rendered.contains("bob"), "unexpected output:\n{rendered}");
            }
            ExecutionResult::Ok => panic!("expected Table result, got Ok"),
            ExecutionResult::Error(err) => panic!("unexpected error: {err}"),
        }
    }
}

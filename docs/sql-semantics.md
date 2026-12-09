# SQL Language & Semantics (Engine Builder's Reference)

This document summarizes the SQL language and its **logical semantics**—what a SQL statement *means* independently of how a specific engine chooses to execute it.

---

## 1. Declarative Nature & Data Model

SQL is a **declarative** language: a query specifies *what* result relation should be produced, not *how* to iterate, join, or index the data.

### Relations, Tuples, and Bags (Multisets)
- **Mathematical relational model**: A relation is a **set** of tuples (no duplicate rows, no inherent row order), each conforming to a fixed **schema** (an ordered or named list of `(column_name, data_type)` attributes).
- **SQL in practice**: SQL tables and query results are **bags (multisets)**, not sets:
  - Duplicate rows are allowed unless eliminated via `DISTINCT`, `GROUP BY`, `UNION` (without `ALL`), or constraints (`PRIMARY KEY`, `UNIQUE`).
  - Row order is **undefined** unless an outer `ORDER BY` is specified.
  - Columns in a table or `SELECT` output have both a **positional order** (matters for `SELECT *`, `INSERT INTO t VALUES (...)`, and `UNION`) and **names** (which are not even guaranteed to be unique in query outputs).

---

## 2. Statement Categories

SQL statements fall into four classic families:

| Category | Meaning | Core Examples |
| :--- | :--- | :--- |
| **DDL** (Data Definition Language) | Defines or modifies schemas in the catalog | `CREATE TABLE`, `DROP TABLE`, `ALTER TABLE`, `CREATE INDEX` |
| **DML** (Data Manipulation Language) | Mutates row data in tables | `INSERT`, `UPDATE`, `DELETE` |
| **DQL** (Data Query Language) | Reads and computes derived relations | `SELECT`, `VALUES`, set operations (`UNION`, `INTERSECT`, `EXCEPT`) |
| **TCL / Utility** | Transactions and diagnostics | `BEGIN`, `COMMIT`, `ROLLBACK`, `EXPLAIN` |

---

## 3. Logical Evaluation Order of a `SELECT` Query

One of the most important distinctions in SQL is **syntactic order** (how you write a query) vs. **logical evaluation order** (the conceptual dataflow that defines what the query means).

```mermaid
flowchart TD
    FROM["1. FROM / JOIN<br/>Assemble input relations and evaluate ON conditions"]
    WHERE["2. WHERE<br/>Filter rows before grouping"]
    GROUP["3. GROUP BY<br/>Partition rows into groups and compute aggregates"]
    HAVING["4. HAVING<br/>Filter groups"]
    WINDOW["5. Window Functions<br/>Compute OVER (...) expressions"]
    SELECT["6. SELECT (Projection)<br/>Evaluate output expressions and bind aliases"]
    DISTINCT["7. DISTINCT<br/>Eliminate duplicate output rows"]
    SET["8. Set Operations<br/>UNION / INTERSECT / EXCEPT"]
    ORDER["9. ORDER BY<br/>Sort output rows"]
    LIMIT["10. LIMIT / OFFSET<br/>Slice final result"]

    FROM --> WHERE --> GROUP --> HAVING --> WINDOW --> SELECT --> DISTINCT --> SET --> ORDER --> LIMIT
```

> [!IMPORTANT]
> An optimizer is free to execute steps in a *different* physical order (e.g., pushing a `WHERE` filter below a `JOIN`, or pushing a `LIMIT` down) **only if the observable result is semantically identical** to this logical pipeline.

### Consequences of Logical Evaluation Order
- **`WHERE` cannot reference `SELECT` aliases** (in standard SQL) because `WHERE` runs before `SELECT`.
- **`WHERE` cannot contain aggregate functions** (`SUM`, `COUNT`, etc.) because grouping hasn't happened yet; aggregate predicates belong in `HAVING`.
- **`ORDER BY` runs after `SELECT`**, so it can reference output column aliases or 1-based ordinal positions (`ORDER BY 1`) as well as input columns (subject to `DISTINCT` / `GROUP BY` rules).
- **Joins**:
  - `INNER JOIN` pairs rows matching `ON` and discards unmatched rows.
  - `LEFT / RIGHT / FULL OUTER JOIN` preserves unmatched rows from the preserved side(s), padding the other side's columns with `NULL`.
  - **Subtlety**: A predicate in `ON` vs. `WHERE` has identical meaning for `INNER JOIN`, but **different** meaning for `OUTER JOIN`. Filtering the nullable side of a `LEFT JOIN` in `WHERE` turns it into an effective `INNER JOIN` because `NULL`-padded rows fail the `WHERE` predicate.

---

## 4. Three-Valued Logic (`NULL` Semantics)

SQL does **not** use Boolean two-valued logic. Because missing/unknown values are represented by `NULL`, predicates evaluate under **Kleene three-valued logic**: `TRUE`, `FALSE`, and `UNKNOWN` (represented as `NULL`).

### Truth Tables

| `A` | `B` | `A AND B` | `A OR B` | `NOT A` |
| :--- | :--- | :--- | :--- | :--- |
| `TRUE` | `TRUE` | `TRUE` | `TRUE` | `FALSE` |
| `TRUE` | `FALSE` | `FALSE` | `TRUE` | `FALSE` |
| `TRUE` | `UNKNOWN` | `UNKNOWN` | `TRUE` | `FALSE` |
| `FALSE` | `FALSE` | `FALSE` | `FALSE` | `TRUE` |
| `FALSE` | `UNKNOWN` | `FALSE` | `UNKNOWN` | `TRUE` |
| `UNKNOWN` | `UNKNOWN` | `UNKNOWN` | `UNKNOWN` | `UNKNOWN` |

### Key `NULL` Rules
1. **Propagation**: Most operators (`+`, `-`, `=`, `<`, `<>`, etc.) produce `NULL` if either operand is `NULL`. Crucially, `NULL = NULL` evaluates to `UNKNOWN`, **not** `TRUE`, and `NULL <> NULL` is also `UNKNOWN`.
2. **Testing for `NULL`**: Use `IS NULL`, `IS NOT NULL`, or `IS [NOT] DISTINCT FROM` (which always return `TRUE` or `FALSE`).
3. **Filtering (`WHERE`, `HAVING`, `ON`)**: Only rows evaluating to `TRUE` pass. Both `FALSE` and `UNKNOWN` are filtered out.
   - Watch out for `NOT IN (subquery)`: `x NOT IN (1, NULL)` expands to `x <> 1 AND x <> NULL`, which is `UNKNOWN` (or `FALSE`)—never `TRUE`.
4. **Grouping, `DISTINCT`, and `ORDER BY`**: Unlike `=`, `GROUP BY` and `DISTINCT` treat all `NULL` values as belonging to the **same group / equal**. `ORDER BY` places `NULL`s either all first or all last (`NULLS FIRST` / `NULLS LAST`, dialect-dependent default).
5. **Aggregates**:
   - `COUNT(*)` counts all rows including `NULL`s.
   - `COUNT(col)`, `SUM(col)`, `AVG(col)`, `MIN(col)`, `MAX(col)` ignore `NULL` values.
   - Over an empty input (or all-`NULL` column): `COUNT` returns `0`; `SUM`, `AVG`, `MIN`, `MAX` return `NULL`.
   - With no `GROUP BY` and an aggregate in `SELECT` (e.g., `SELECT COUNT(*) FROM empty_table`), SQL produces **one row**; with `GROUP BY` on an empty table, it produces **zero rows**.

---

## 5. Type System & Expressions

SQL is statically typed at query-binding time (with dialect variations like SQLite's dynamic typing).

- **Common Core Types**:
  - Booleans (`BOOLEAN`)
  - Exact integers (`TINYINT`, `SMALLINT`, `INT`/`INTEGER`, `BIGINT`)
  - Approximate/exact decimals (`FLOAT`/`REAL`, `DOUBLE`, `DECIMAL(p, s)`/`NUMERIC`)
  - Strings (`CHAR(n)`, `VARCHAR(n)`, `TEXT`)
  - Temporal (`DATE`, `TIME`, `TIMESTAMP`, `INTERVAL`)
  - Binary (`BLOB`/`BYTEA`)
- **Explicit vs. Implicit Casting**:
  - `CAST(expr AS type)` converts explicitly.
  - Implicit coercion (e.g., `INT + FLOAT -> FLOAT`) varies across dialects and must be well-defined in your binder/type-checker.
- **Short-Circuiting**: `CASE WHEN ... THEN ... ELSE ... END` evaluates branches in order and must not evaluate untaken branches (e.g., guarding division by zero). Standard SQL does *not* strictly guarantee short-circuiting for `AND`/`OR` (optimizers may reorder predicates), though many engines avoid unsafe reorderings.

---

## 6. Name Resolution, Scoping, and Aliasing

A SQL parser sees only raw identifiers; **semantic binding** resolves them against the catalog and query scopes:

- **Qualification**: Identifiers may be unqualified (`id`) or qualified (`users.id`, `schema.users.id`).
- **Ambiguity**: If an unqualified column name exists in more than one table in the current `FROM` scope, it is a **binding error** (must be qualified).
- **Table Aliases**: `FROM users AS u` hides the original name `users` within that scope—subsequent references must use `u`.
- **Case Sensitivity**:
  - In ANSI SQL, unquoted identifiers are case-insensitive (folded to uppercase in the standard; PostgreSQL folds to lowercase).
  - Double-quoted identifiers (`"MixedCase"`) preserve case and allow reserved words/spaces.
- **Subquery Correlation**: Inner subqueries can reference columns from outer scopes (correlated subqueries), whereas outer queries cannot see columns declared inside an inner subquery.
- **CTEs (`WITH`)**: Common Table Expressions introduce temporary named relations visible to the main query (and subsequent CTEs in the same `WITH` clause).

---

## 7. Grouping & Aggregation Semantics

When a query uses `GROUP BY` (or contains an aggregate function in `SELECT` / `HAVING`):

- Every non-aggregated column referenced in `SELECT` or `HAVING` must appear in the `GROUP BY` key list (or be functionally dependent on it).
- Aggregates cannot be nested directly (e.g., `SUM(COUNT(x))` is invalid without a subquery).
- `SELECT` expressions without `GROUP BY` are evaluated once per input row; with `GROUP BY` (or aggregates), they are evaluated once per group.

---

## 8. Set Operations

`UNION`, `INTERSECT`, and `EXCEPT` combine the outputs of two `Query` blocks:

- Both sides must have the **same number of columns** and **compatible types** (matched by position, not name; output column names come from the left side).
- By default (`DISTINCT` implied), set operations deduplicate results; adding `ALL` (`UNION ALL`, `INTERSECT ALL`, `EXCEPT ALL`) preserves bag multiplicity.

---

## 9. Common Semantic Pitfalls for Engine Builders

1. **Syntactic validity != semantic validity**: `SELECT 'abc' + TRUE FROM nonexistent WHERE SUM(x) > 1` parses cleanly in SQL parsers—catching these is the binder's job.
2. **Duplicate output column names**: `SELECT a.id, b.id FROM a JOIN b` is valid SQL; internal representations cannot rely on output column names alone being unique.
3. **Empty `FROM` clause**: `SELECT 1 + 1` is valid and returns a single row (conceptually scanning a 1-row, 0-column relation).
4. **Integer division & overflow**: Dialects disagree on `5 / 2` (`2` in Postgres/SQLite vs. `2.5` in MySQL) and integer overflow behavior.
5. **Predicate pushdown & `NULL` / `OUTER JOIN` / `LIMIT` / volatile functions**: Optimizations must preserve three-valued logic and outer-join null-padding semantics.

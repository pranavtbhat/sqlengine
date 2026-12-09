# `sqlparser` Crate Summary

`sqlparser` (maintained by Apache DataFusion as `datafusion-sqlparser-rs`; latest release **v0.64.0** on crates.io) is the standard extensible SQL lexer and parser for Rust, used by engines such as DataFusion, Polars, GlueSQL, and DuckDB-adjacent tooling.

---

## 1. What `sqlparser` Does — and Does *Not* Do

| Responsibility | Handled by `sqlparser`? |
| :--- | :--- |
| Tokenization / Lexing (keywords, literals, identifiers, comments) | Yes |
| Parsing SQL text into a structured Rust AST | Yes |
| Dialect-aware syntax rules (quoting, operators, dialect clauses) | Yes |
| Formatting an AST back to SQL (`Display` round-tripping) | Yes |
| Source location tracking (`Spanned` trait, WIP since v0.53) | Partial |
| Name resolution, catalog lookups, type checking, semantic validation | **No** (your binder's job) |
| Query planning, optimization, or execution | **No** (your engine's job) |

> [!NOTE]
> **Syntax vs. Semantics**: `sqlparser` deliberately avoids enforcing SQL semantics. It will happily parse queries that no real database accepts (e.g., nonsensical types, invalid `GROUP BY` usages, or dialect-mixed clauses) as long as the grammar matches.

---

## 2. Internal Design

- **Hand-written parser** (no parser generator like LALRPOP/ANTLR):
  - **Recursive descent** for statements, clauses, and DDL/DML structure.
  - **Pratt parser** (top-down operator precedence) for expressions (`Expr`), cleanly handling precedence and associativity for unary/binary operators.
- **Module Layout**:
  - `sqlparser::tokenizer` — `Tokenizer`, `Token`, `TokenWithSpan`
  - `sqlparser::keywords` — SQL keyword enum and lookup tables
  - `sqlparser::dialect` — `Dialect` trait and built-in dialect implementations
  - `sqlparser::parser` — `Parser`, `ParserOptions`, `ParserError`
  - `sqlparser::ast` — All AST types, `Spanned`, `Visit` / `VisitMut`, `Visitor` / `VisitorMut`

---

## 3. Core Parsing API & Dialects

### Entry Points
- **Quick one-liner**:
  `Parser::parse_sql(&dialect, sql) -> Result<Vec<Statement>, ParserError>`
  Parses one or more semicolon-separated SQL statements.
- **Configurable parser**:
  `Parser::new(&dialect).with_options(opts).try_with_sql(sql)?.parse_statements()`
  Lets you configure recursion limits, trailing-comma handling, or parse sub-fragments (e.g., `parse_expr()`).

### Dialects (`sqlparser::dialect`)
`Dialect` is a trait controlling lexical and syntactic variations (identifier quote characters, backslash escaping, dialect-specific keywords/syntax):
- `GenericDialect` — permissive superset accepting most standard and popular dialect extensions.
- `AnsiDialect` — closer to ANSI SQL.
- `PostgreSqlDialect`, `SQLiteDialect`, `MySqlDialect`, `DuckDbDialect`, `SnowflakeDialect`, `BigQueryDialect`, `MsSqlDialect`, etc.
- Custom dialects can be implemented via the `Dialect` trait (or the `derive_dialect!` macro).

---

## 4. Core AST Hierarchy

`sqlparser::ast` is large because it supports many SQL dialects. For a core SQL engine, only a compact subset of AST nodes matters initially.

```mermaid
flowchart TD
    Stmts["Vec&lt;Statement&gt;"]
    Stmts --> QueryStmt["Statement::Query(Box&lt;Query&gt;)"]
    Stmts --> CreateTable["Statement::CreateTable(CreateTable)"]
    Stmts --> Insert["Statement::Insert(Insert)"]
    Stmts --> Update["Statement::Update(...)"]
    Stmts --> Delete["Statement::Delete(Delete)"]
    Stmts --> Explain["Statement::Explain { ... }"]

    QueryStmt --> With["with: Option&lt;With&gt; (CTEs)"]
    QueryStmt --> Body["body: Box&lt;SetExpr&gt;"]
    QueryStmt --> OrderBy["order_by: Option&lt;OrderBy&gt;"]
    QueryStmt --> Limit["limit_clause / fetch"]

    Body --> Select["SetExpr::Select(Box&lt;Select&gt;)"]
    Body --> SetOp["SetExpr::SetOperation { op, left, right }"]
    Body --> Values["SetExpr::Values(Values)"]
    Body --> NestedQuery["SetExpr::Query(Box&lt;Query&gt;)"]

    Select --> Proj["projection: Vec&lt;SelectItem&gt;"]
    Select --> From["from: Vec&lt;TableWithJoins&gt;"]
    Select --> Sel["selection: Option&lt;Expr&gt; (WHERE)"]
    Select --> GroupBy["group_by: GroupByExpr"]
    Select --> Having["having: Option&lt;Expr&gt;"]
    Select --> Distinct["distinct: Option&lt;Distinct&gt;"]
```

### Key AST Types to Know

1. **`Statement`**: Top-level enum (`Query`, `CreateTable`, `Drop`, `Insert`, `Update`, `Delete`, `Explain`, transaction statements, etc.). Large variants typically wrap dedicated structs (e.g., `CreateTable`, `Insert`, `Delete`).
2. **`Query` vs. `Select` vs. `SetExpr`**:
   - **`Query`** is the full query expression: optional `WITH` (CTEs), `body: Box<SetExpr>`, `ORDER BY`, `LIMIT`/`OFFSET`/`FETCH`.
   - **`SetExpr`** is the query body: either a single `Select`, a `SetOperation` (`UNION`, `EXCEPT`, `INTERSECT`), `Values`, or a parenthesized sub-`Query`.
   - **`Select`** is a single `SELECT ... FROM ... WHERE ... GROUP BY ... HAVING ...` block (without `ORDER BY` or `LIMIT`, which live on `Query`).
3. **`SelectItem`**:
   - `UnnamedExpr(Expr)` — e.g., `a + 1`
   - `ExprWithAlias { expr, alias }` — e.g., `a + 1 AS total`
   - `Wildcard(...)` — `*`
   - `QualifiedWildcard(object_name, ...)` — `t.*`
4. **`TableWithJoins` & `TableFactor`**:
   - A `FROM` item is a `TableWithJoins { relation: TableFactor, joins: Vec<Join> }`.
   - Comma-separated tables (`FROM a, b`) appear as multiple entries in `Select::from` (semantically a cross join).
   - `TableFactor` covers base tables (`Table { name, alias, ... }`), subqueries (`Derived { subquery, alias, ... }`), and nested joins (`NestedJoin`).
   - Each `Join` has `relation: TableFactor` and `join_operator: JoinOperator` (`Inner`, `LeftOuter`, `RightOuter`, `FullOuter`, `CrossJoin`, etc., carrying a `JoinConstraint` like `On(Expr)` or `Using(...)`).
5. **`Expr`**:
   - Recursive expression enum: `Identifier(Ident)`, `CompoundIdentifier(Vec<Ident>)`, `Value(ValueWithSpan)`, `BinaryOp { left, op, right }`, `UnaryOp { op, expr }`, `Nested(Box<Expr>)`, `IsNull` / `IsNotNull`, `Between`, `InList` / `InSubquery`, `Case`, `Cast`, `Function(Function)`, `Subquery(Box<Query>)`, `Exists`, etc.
   - Note: `Function` is used for **both** scalar functions (`LOWER(x)`), aggregate functions (`SUM(x)`), and window functions (`ROW_NUMBER() OVER (...)`). Distinguishing scalar vs. aggregate functions is a semantic step, not a parser distinction.
6. **Identifiers & Names**:
   - `Ident { value: String, quote_style: Option<char>, span: Span }` — preserves whether the identifier was quoted (critical if you implement case-folding rules).
   - `ObjectName` — multi-part names like `schema.table`.
7. **Literals (`Value`) & Types (`DataType`)**:
   - Numbers are stored as **strings** (`Value::Number(String, bool)`) rather than `i64`/`f64`, avoiding precision loss during parsing; converting to concrete numeric types happens later.
   - `DataType` covers SQL column types (`Int`, `BigInt`, `Boolean`, `Varchar`, `Text`, `Float`, `Double`, `Decimal`, `Date`, `Timestamp`, etc.).

---

## 5. Traversal, Round-Tripping, and Spans

- **Visitor Pattern**:
  - AST nodes implement `Visit` and `VisitMut`.
  - Implement `Visitor` / `VisitorMut` (with `pre_visit_*` and `post_visit_*` hooks returning `std::ops::ControlFlow`) for read-only inspection or AST rewrites.
  - Convenience helpers exist such as `visit_relations`, `visit_expressions`, and `visit_statements_mut`.
- **SQL Round-Tripping**:
  - All AST nodes implement `Display`. Calling `.to_string()` prints normalized SQL; `{:#}` pretty-prints with indentation.
- **Source Spans**:
  - The `Spanned` trait exposes line/column `Span`s on supported AST nodes (useful for diagnostic error messages), though coverage across all AST nodes is still evolving.
- **Optional Cargo Features**:
  - `visitor` (enabled by default in recent versions; provides `Visit`/`Visitor` traits)
  - `serde` (serialize/deserialize ASTs to JSON, etc.)

---

## 6. Practical Considerations When Consuming `sqlparser`

1. **Expect exhaustive-match noise**: `Statement`, `Expr`, and `DataType` have dozens to hundreds of dialect-specific variants. Plan to match the subset your engine supports and return a clean `"unsupported ..."` error for the rest.
2. **Keep `sqlparser` types at the boundary**: Translating `sqlparser::ast` into your own internal types early (in the binder/planner) insulates the rest of your engine from `sqlparser`'s dialect bloat and breaking API changes across `0.x` releases.
3. **Check `Ident::quote_style` early**: Decide your identifier case-folding rules right at the AST-to-IR boundary while `quote_style` is still available.
4. **Watch `Statement::Explain` and `Values`**: `EXPLAIN` wraps an inner `Box<Statement>`, and `INSERT INTO t VALUES (...)` reuses `Query` (`SetExpr::Values`) as its `source` rather than having a completely separate literal-only row structure.
5. **Pin your minor version**: Because `sqlparser` is `0.x` (`0.64.x`), minor version bumps frequently include AST struct/enum breaking changes.

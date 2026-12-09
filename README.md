# sqlengine

A learning-focused SQL database engine built from scratch in Rust.

The goal of this project is to understand database internals by implementing the core subsystems by hand—especially **query planning, optimization, and execution**—while intentionally taking dependencies on a small set of third-party crates for non-core concerns (such as SQL parsing).

## Design Goals

- **Learn by building**: Core engine internals (binder, logical/physical planners, optimizers, executors, and storage) are hand-rolled.
- **Shared logical core, dual execution engines**: Start with a **row-oriented OLTP engine**, then add a **columnar/vectorized OLAP engine** as a sibling crate. Both engines share the same SQL frontend, type system, catalog interfaces, and logical optimizer—highlighting how a single logical plan can lower into very different physical execution strategies.
- **Vertical slice first**: Begin with an in-memory storage layer to get end-to-end SQL queries and `EXPLAIN` plans working quickly, then swap in a custom disk-backed storage engine (slotted pages, buffer pool, B+ trees).

## Architecture

```mermaid
flowchart TD
    SQL["SQL Query"] --> Parser["Parser (sqlparser-rs)"]
    Parser --> Binder["Binder / Semantic Analyzer"]
    Binder --> LogicalPlan["Logical Plan"]
    LogicalPlan --> LogicalOpt["Logical Optimizer<br/>(Filter Pushdown, Projection Pruning, Constant Folding, Join Reordering)"]

    LogicalOpt --> OLTPPlanner["OLTP Physical Planner"]
    LogicalOpt --> OLAPPlanner["OLAP Physical Planner (Future)"]

    OLTPPlanner --> OLTPExec["Row-Oriented Executor<br/>(Volcano Iterator Model)"]
    OLTPExec --> MemStore["In-Memory Storage (Initial)"]
    OLTPExec --> DiskStore["Disk Storage Engine<br/>(Pages, Buffer Pool, B+ Trees)"]

    OLAPPlanner --> OLAPExec["Vectorized Executor<br/>(Columnar Batches)"]
    OLAPExec --> ColStore["Columnar Storage"]
```

## Planned Workspace Layout

The repository will be organized as a Cargo workspace (crates introduced incrementally as each milestone is reached):

```text
sqlengine/
├── crates/
│   ├── common/          # Data types, values, schemas, errors, shared traits
│   ├── planner/         # SQL AST -> Binder -> Logical Plan -> Logical Optimizer
│   ├── oltp/            # Row-oriented physical planner, Volcano executor, storage engines
│   ├── olap/            # (Future) Columnar physical planner, vectorized executor
│   └── cli/             # Interactive REPL & EXPLAIN / plan inspection tools
└── Cargo.toml
```

## Third-Party Crate Policy

Third-party dependencies are kept intentionally minimal:

| Concern | Approach |
| :--- | :--- |
| SQL lexing & parsing | [`sqlparser`](https://crates.io/crates/sqlparser) (3P crate) |
| Error handling & CLI/REPL ergonomics | Lightweight utilities (`thiserror`, `clap`, `rustyline`) |
| Binder, catalog, planner, optimizer, executor, storage | Hand-rolled in Rust |

## Roadmap

### Milestone 0 — Workspace & Plumbing
- [ ] Set up Cargo workspace and `common` types/values/errors
- [ ] Wrap `sqlparser` to parse SQL statements into ASTs
- [ ] Build a basic CLI/REPL capable of printing parsed ASTs

### Milestone 1 — End-to-End In-Memory OLTP Vertical Slice
- [ ] In-memory catalog and row-based table storage
- [ ] Minimal binder & unoptimized logical-to-physical translation
- [ ] Volcano (iterator) execution engine: `CREATE TABLE`, `INSERT`, `SELECT`, `SeqScan`, `Filter`, `Projection`
- [ ] `EXPLAIN` command to inspect logical and physical plans

### Milestone 2 — Logical Planning & Rule-Based Optimization
- [ ] Clean relational algebra IR (`LogicalPlan` + expression trees)
- [ ] Optimizer rule framework (fixed-point / top-down & bottom-up passes)
- [ ] Core rule-based optimizations:
  - [ ] Constant folding & expression simplification
  - [ ] Predicate (filter) pushdown
  - [ ] Projection pruning (column elimination)
  - [ ] Limit pushdown
- [ ] `EXPLAIN` diffing (logical plan vs. optimized logical plan vs. physical plan)

### Milestone 3 — Relational Completeness & Cost-Based Optimization
- [ ] Joins (`INNER`, `LEFT`), physical operators (Nested Loop Join, Hash Join)
- [ ] Aggregations (`GROUP BY`, `COUNT`, `SUM`, `AVG`, `MIN`, `MAX`) and `HAVING`
- [ ] Sorting (`ORDER BY`) and `LIMIT` / `OFFSET`
- [ ] Table statistics, cardinality estimation, and cost-based join ordering

### Milestone 4 — Disk-Backed OLTP Storage Engine
- [ ] Fixed-size slotted pages & disk manager
- [ ] Buffer pool manager (page pinning, dirty tracking, LRU/Clock eviction)
- [ ] B+ tree indexes
- [ ] Physical planner integration: index selection (`IndexScan` vs. `SeqScan`)

### Milestone 5 — Columnar / Vectorized OLAP Engine
- [ ] Columnar data representation (vectors / record batches)
- [ ] OLAP physical planner lowering the shared logical plan into vectorized operators
- [ ] Vectorized filter, projection, hash aggregation, and hash join
- [ ] Side-by-side comparison of OLTP vs. OLAP plans and execution behavior

## Non-Goals (For Now)

- Writing a SQL lexer/parser from scratch
- Full ANSI SQL compliance
- Distributed execution or network wire protocols (may revisit later)
- Production durability or security guarantees

## Guidance for LLMs

This is a hands-on learning project. Any LLM or coding agent assisting in this repository must follow these guardrails strictly:

- **Act as a tutor, not an implementer**: Explain concepts, ask guiding questions, provide nudges in the right direction, and set up boilerplate only when explicitly requested. The user does the core implementation by hand.
- **Follow execution instructions to the letter**: Do exactly what is asked—nothing more, nothing less.
- **Do not innovate**: Do not introduce unsolicited ideas, extra abstractions, shortcuts, or unrequested features.
- **Do not spoil the learning experience**: Do not give away complete solutions, algorithms, or ready-to-paste implementations for core engine components.
- **Enforce these guardrails tightly**: Actively push back on the user's prompts if a request would violate these rules or undercut the learning goal.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

use clap::Parser;
use common::{ExecutionResult, SqlEngine};
use owo_colors::OwoColorize;
use rustyline::error::ReadlineError;
use rustyline::highlight::Highlighter;
use rustyline::hint::HistoryHinter;
use rustyline::{Completer, Config, Editor, Helper, Hinter, Validator};

const PROMPT: &str = "sql> ";
const HISTORY_FILE: &str = ".sqlengine_history";
const DATA_DIR: &str = ".sqlengine";

#[derive(Parser)]
#[command(name = "sqlengine", about = "Interactive SQL engine CLI")]
struct Args {
    /// Optional SQL script file to execute
    #[arg(short, long)]
    script: Option<PathBuf>,
}

#[derive(Helper, Completer, Hinter, Validator)]
struct ReplHelper {
    #[rustyline(Hinter)]
    hinter: HistoryHinter,
}

impl Highlighter for ReplHelper {
    fn highlight_prompt<'b, 's: 'b, 'p: 'b>(
        &'s self,
        prompt: &'p str,
        _default: bool,
    ) -> Cow<'b, str> {
        Cow::Owned(prompt.cyan().bold().to_string())
    }

    fn highlight_hint<'h>(&self, hint: &'h str) -> Cow<'h, str> {
        Cow::Owned(hint.dimmed().to_string())
    }
}

fn history_path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(HISTORY_FILE))
}

fn parse_cmd_sql(rest: &str) -> &str {
    let s = rest.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

fn print_execution_result(res: ExecutionResult) -> bool {
    match res {
        ExecutionResult::Ok => {
            println!("{}", "OK".green());
            true
        }
        ExecutionResult::Error(err) => {
            eprintln!("{} {}", "error:".red().bold(), err.red());
            false
        }
        ExecutionResult::Table(table) => {
            println!("{table}");
            true
        }
    }
}

async fn execute_sql_batch(engine: &mut impl SqlEngine, sql: &str, print_stmt: bool) {
    let stmts = match common::parse(sql) {
        Ok(stmts) => stmts,
        Err(err) => {
            eprintln!("{} {}", "error:".red().bold(), err.red());
            return;
        }
    };

    for stmt in stmts {
        if print_stmt {
            println!("{}", format!("> {stmt};").yellow());
        }
        let ok = print_execution_result(engine.execute_sql(stmt).await);
        if print_stmt {
            println!();
        }
        if !ok {
            break;
        }
    }
}

fn main() -> rustyline::Result<()> {
    let rt = tokio::runtime::Runtime::new().expect("failed to create tokio runtime");
    rt.block_on(async_main())
}

async fn async_main() -> rustyline::Result<()> {
    let args = Args::parse();
    let mut engine = oltp::Engine::bootstrap(DATA_DIR, Arc::new(fs::TokioFs))
        .await
        .expect("failed to bootstrap sql engine");

    if let Some(script_path) = args.script {
        match tokio::fs::read_to_string(&script_path).await {
            Ok(sql) => execute_sql_batch(&mut engine, &sql, true).await,
            Err(err) => eprintln!("{} {}", "error:".red().bold(), err.red()),
        }
        if let Err(err) = engine.shutdown().await {
            eprintln!("{} {}", "error:".red().bold(), err.red());
        }
        return Ok(());
    }

    let config = Config::builder().auto_add_history(true).build();
    let mut rl = Editor::with_config(config)?;
    rl.set_helper(Some(ReplHelper {
        hinter: HistoryHinter::new(),
    }));

    let hist_path = history_path();
    if let Some(ref path) = hist_path {
        let _ = rl.load_history(path);
    }

    println!("{}", "sqlengine REPL".cyan().bold());
    println!(
        "{}",
        "Type '.help' for commands, '.exit' or Ctrl-D to exit.".dimmed()
    );

    loop {
        match rl.readline(PROMPT) {
            Ok(line) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match trimmed {
                    ".exit" => {
                        println!("{}", "bye".dimmed());
                        break;
                    }
                    ".help" => {
                        println!("{}", "Commands:".cyan().bold());
                        println!("  {}        Print this list of commands", ".help".bold());
                        println!("  {}    Dump parsed AST for SQL", ".ast-dump".bold());
                        println!("  {}   Dump semantic IR for SQL", ".sema-dump".bold());
                        println!("  {}        Exit the REPL", ".exit".bold());
                    }
                    _ if trimmed.starts_with(".ast-dump") => {
                        let sql = parse_cmd_sql(&trimmed[".ast-dump".len()..]);
                        match engine.dump_ast(sql) {
                            Ok(ast) => println!("{ast}"),
                            Err(err) => eprintln!("{} {}", "error:".red().bold(), err.red()),
                        }
                    }
                    _ if trimmed.starts_with(".sema-dump") => {
                        let sql = parse_cmd_sql(&trimmed[".sema-dump".len()..]);
                        match engine.dump_sema(sql) {
                            Ok(sema) => println!("{sema}"),
                            Err(err) => eprintln!("{} {}", "error:".red().bold(), err.red()),
                        }
                    }
                    _ => execute_sql_batch(&mut engine, trimmed, false).await,
                }
            }
            Err(ReadlineError::Interrupted) => {
                println!("{}", "^C".dimmed());
            }
            Err(ReadlineError::Eof) => {
                println!("{}", "bye".dimmed());
                break;
            }
            Err(err) => {
                eprintln!("{} {}", "error:".red().bold(), err.red());
                break;
            }
        }
    }

    if let Err(err) = engine.shutdown().await {
        eprintln!("{} {}", "error:".red().bold(), err.red());
    }

    if let Some(ref path) = hist_path {
        let _ = rl.save_history(path);
    }

    Ok(())
}

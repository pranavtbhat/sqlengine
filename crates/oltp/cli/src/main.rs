use std::borrow::Cow;
use std::path::PathBuf;

use owo_colors::OwoColorize;
use rustyline::error::ReadlineError;
use rustyline::highlight::Highlighter;
use rustyline::hint::HistoryHinter;
use rustyline::{Completer, Config, Editor, Helper, Hinter, Validator};

const PROMPT: &str = "sql> ";
const HISTORY_FILE: &str = ".sqlengine_history";
const DATA_DIR: &str = ".sqlengine";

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

fn main() -> rustyline::Result<()> {
    let rt = tokio::runtime::Runtime::new().expect("failed to create tokio runtime");
    rt.block_on(async_main())
}

async fn async_main() -> rustyline::Result<()> {
    let mut engine = oltp::Engine::bootstrap(DATA_DIR)
        .await
        .expect("failed to bootstrap sql engine");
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
        "Type 'help' for commands, 'exit' or Ctrl-D to exit.".dimmed()
    );

    loop {
        match rl.readline(PROMPT) {
            Ok(line) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match trimmed {
                    "exit" => {
                        println!("{}", "bye".dimmed());
                        break;
                    }
                    "help" => {
                        println!("{}", "Commands:".cyan().bold());
                        println!("  {}  Print this list of commands", "help".bold());
                        println!("  {}  Exit the REPL", "exit".bold());
                    }
                    _ => match engine.execute_sql(trimmed).await {
                        Ok(value) => match serde_json::to_string_pretty(&value) {
                            Ok(pretty) => println!("{pretty}"),
                            Err(err) => eprintln!("{} {err}", "error:".red().bold()),
                        },
                        Err(err) => eprintln!("{} {err}", "error:".red().bold()),
                    },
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
                eprintln!("{} {err}", "error:".red().bold());
                break;
            }
        }
    }

    if let Err(err) = engine.shutdown().await {
        eprintln!("{} {err}", "error:".red().bold());
    }

    if let Some(ref path) = hist_path {
        let _ = rl.save_history(path);
    }

    Ok(())
}

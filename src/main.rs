mod cad;
mod cli;
mod docs;
mod files;
mod media;
mod metrics;
mod qa;

use cli::Args;
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn ext(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
fn clip(s: &str, n: usize) -> String {
    let mut it = s.chars();
    let mut result = it.by_ref().take(n).collect::<String>();
    if it.next().is_some() {
        result.push('…')
    }
    result
}
fn main() -> ExitCode {
    let Ok(args) = env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect::<std::result::Result<Vec<_>, _>>()
    else {
        eprintln!("{}", json!({"error":"Arguments must be valid Unicode"}));
        return ExitCode::FAILURE;
    };
    let version = env!("CARGO_PKG_VERSION");
    match args.first().map(String::as_str) {
        None | Some("help" | "--help" | "-h" | "--help-zh") => {
            let help = if args.first().is_some_and(|x| x == "--help-zh") {
                include_str!("help.zh-CN.txt")
            } else {
                include_str!("help.txt")
            };
            print!("WorkKit AI {version}\n\n{help}");
            return ExitCode::SUCCESS;
        }
        Some("--version" | "-V") => {
            println!("workkit {version}");
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    match Args::parse(args.into_iter()).and_then(|a| cli::run(&a)) {
        Ok(v) => {
            println!("{v}");
            if v["ok"] == false {
                ExitCode::from(2)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            eprintln!("{}", json!({"error":clip(&e.to_string(),400)}));
            ExitCode::FAILURE
        }
    }
}

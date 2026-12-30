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
    let first = args.first().map(String::as_str);
    if matches!(first, Some("--version" | "-V")) {
        println!("workkit {version}");
        return ExitCode::SUCCESS;
    }
    let is_help = |s: &str| matches!(s, "--help" | "-h" | "--help-zh");
    // A search term or query can itself be the literal string "--help".
    let help_flag = args.iter().enumerate().find(|(i, arg)| {
        is_help(arg)
            && !(*i == 2 && matches!(first, Some("grep" | "find")))
            && !(*i >= 3 && args[*i - 1] == "--query" && matches!(first, Some("doc" | "metrics")))
    });
    if first.is_none() || first == Some("help") || help_flag.is_some() {
        let command = match first {
            Some("help") => args.get(1).map(String::as_str).filter(|s| !is_help(s)),
            Some(s) if !is_help(s) => Some(s),
            _ => None,
        };
        match cli::help(command, args.iter().any(|s| s == "--help-zh")) {
            Ok(help) => {
                print!("WorkKit AI {version}\n\n{help}");
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("{}", json!({"error":clip(&e.to_string(),400)}));
                return ExitCode::FAILURE;
            }
        }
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

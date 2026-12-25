// A release build is a GUI program, so Windows opens no console beside it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    // `rsmagnet::worker::connect` starts the running program with this argument.
    let is_worker = std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "worker");
    let result = if is_worker {
        rsmagnet::worker::main().map_err(|e| format!("{e:#}"))
    } else {
        rsmagnet_app::run().map_err(|e| e.to_string())
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("error: {problem}");
            ExitCode::FAILURE
        }
    }
}

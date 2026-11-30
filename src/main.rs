mod cli;
mod render;
mod sys;
mod walk;

use std::process::ExitCode;

use cli::Action;

fn main() -> ExitCode {
    sys::default_sigpipe();

    match cli::parse(std::env::args_os().skip(1)) {
        Ok(Action::Help) => {
            print!("{}", cli::usage());
            ExitCode::SUCCESS
        }
        Ok(Action::Version) => {
            println!("tree {} (tree-rs alpha)", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Action::Run(config)) => match walk::run(config) {
            Ok(result) if result.had_error => ExitCode::from(2),
            Ok(_) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("tree: {err}");
                ExitCode::from(1)
            }
        },
        Err(err) => {
            eprintln!("tree: {err}");
            eprintln!("Try 'tree --help' for more information.");
            ExitCode::from(2)
        }
    }
}

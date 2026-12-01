mod parallel;
mod stream;

use std::io;

use crate::cli::Config;

pub struct RunResult {
    pub had_error: bool,
}

pub fn run(cfg: Config) -> io::Result<RunResult> {
    if cfg.jobs > 1 {
        parallel::run(cfg)
    } else {
        stream::run(cfg)
    }
}

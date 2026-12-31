use std::process::ExitCode;

/// Prints log messages to stderr as they are, leaving stdout for reports.
struct StderrLogger;

impl log::Log for StderrLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{}", record.args());
        }
    }

    fn flush(&self) {}
}

fn main() -> ExitCode {
    // This only fails if a logger is already set, and none is.
    let _ = log::set_logger(&StderrLogger);
    log::set_max_level(log::LevelFilter::Info);

    match cliquetool::cli::run(std::env::args_os().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

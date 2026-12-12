#![cfg(feature = "piv_logging")]

use std::env;

use log::{LevelFilter, Log, Metadata, Record, SetLoggerError};

const FILTER_ENV: &str = "RUST_LOG";

struct PivLogger {}

impl Log for PivLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            println!(
                "[{}] {}: {}",
                record.level(),
                record.target(),
                record.args()
            );
        }
    }

    fn flush(&self) {}
}

static LOGGER: PivLogger = PivLogger {};

pub fn init_logger() -> Result<(), SetLoggerError> {
    log::set_logger(&LOGGER)?;

    let level_result = env::var(FILTER_ENV);

    let level: LevelFilter = if let Ok(level_str) = level_result {
        match level_str.to_uppercase().as_str() {
            "OFF" => LevelFilter::Off,
            "ERROR" => LevelFilter::Error,
            "WARN" => LevelFilter::Warn,
            "DEBUG" => LevelFilter::Debug,
            _ => LevelFilter::Info,
        }
    } else {
        LevelFilter::Info
    };

    log::set_max_level(level);
    Ok(())
}

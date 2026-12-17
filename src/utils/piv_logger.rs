#[cfg(feature = "piv_logging")]
mod conditional {

    use std::env;

    use log::{LevelFilter, Log, Metadata, Record, SetLoggerError};

    const FILTER_ENV: &str = "RUST_LOG";
    const FILTER_DEFAULT: LevelFilter = LevelFilter::Info;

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

        let level = env::var(FILTER_ENV).map_or(FILTER_DEFAULT, |e: String| {
            e.parse().unwrap_or(FILTER_DEFAULT)
        });

        log::set_max_level(level);
        Ok(())
    }
}

#[cfg(feature = "piv_logging")]
pub use conditional::*;

#[macro_export]
macro_rules! error {
    ($($arg:tt)*) => {
        #[cfg(feature = "piv_logging")]
        {
            log::log!(log::Level::Error, $($arg)+);
        }
    };
}
#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => {
        #[cfg(feature = "piv_logging")]
        {
            log::log!(log::Level::Info, $($arg)+);
        }
    };
}
#[macro_export]
macro_rules! warning {
    ($($arg:tt)*) => {
        #[cfg(feature = "piv_logging")]
        {
            log::log!(log::Level::Warn, $($arg)+);
        }
    };
}

#[allow(unused)]
pub(crate) use error;
pub(crate) use info;
pub(crate) use warning;

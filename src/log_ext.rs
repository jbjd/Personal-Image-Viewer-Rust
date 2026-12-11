#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => {
        #[cfg(feature = "piv_logging")]
        {
            log::log!(log::Level::Info, $($arg)+)
        }
    };
}
#[macro_export]
macro_rules! warning {
    ($($arg:tt)*) => {
        #[cfg(feature = "piv_logging")]
        {
            log::log!(log::Level::Warn, $($arg)+)
        }
    };
}

pub(crate) use info;
pub(crate) use warning;

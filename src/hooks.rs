#[cfg(not(debug_assertions))]
use std::io::Write;

/// If in release mode, sets the panic hook to write to panic.log
pub fn setup_panic_hook() {
    #[cfg(not(debug_assertions))]
    {
        std::panic::set_hook(Box::new(|panic_info| {
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .open("panic.log")
            {
                let _ = writeln!(file, "{}", panic_info);
            }
        }));
    }
}

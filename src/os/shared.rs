use std::ffi::OsStr;
use std::path::Path;

use crate::constants::VALID_EXTS;

/// Returns true when `file_name` ends with an image extension this app supports
pub fn has_valid_ext<S: AsRef<OsStr>>(file_name: &S) -> bool {
    let Some(file_ext) = Path::new(file_name).extension() else {
        return false;
    };

    VALID_EXTS
        .iter()
        .any(|&valid| file_ext.eq_ignore_ascii_case(valid))
}

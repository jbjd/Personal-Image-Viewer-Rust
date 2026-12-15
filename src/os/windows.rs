use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::Path;

use windows::Win32::Foundation::{ERROR_NO_MORE_FILES, GetLastError, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FindClose, FindFirstFileW, FindNextFileW, WIN32_FIND_DATAW,
};
use windows::Win32::UI::Shell::StrCmpW;
use windows::core::PCWSTR;

use crate::os::shared::has_valid_ext;
use crate::utils::piv_logger;

/// Returns an OS native sorted Vec of files in provided dir path
pub fn get_files_in_folder(dir: &Path) -> Vec<OsString> {
    let mut files = Vec::new();

    let pattern = &dir.join("*.*").into_os_string();
    piv_logger::info!("WinAPI File search pattern: {:?}", pattern);
    let pattern_wide: Vec<u16> = os_str_to_wide(pattern);

    let mut find_data = WIN32_FIND_DATAW::default();

    unsafe {
        let handle = FindFirstFileW(as_pcwstr(&pattern_wide), &raw mut find_data)
            .expect("FindFirstFile failed");
        if handle == INVALID_HANDLE_VALUE {
            return files;
        }

        loop {
            if (find_data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0) == 0 {
                let len = find_data
                    .cFileName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(find_data.cFileName.len());
                let file_name = OsString::from_wide(&find_data.cFileName[..len]);

                if has_valid_ext(&file_name) {
                    files.push(file_name);
                }
            }

            let next_file_result = FindNextFileW(handle, &raw mut find_data);
            if let Err(e) = next_file_result {
                let win_error_code = GetLastError();
                if win_error_code != ERROR_NO_MORE_FILES {
                    let _ = FindClose(handle);
                    panic!("FindNextFile failed: {e:?}");
                }
                break;
            }
        }

        let _ = FindClose(handle);
    }

    files.sort_by(|a, b| {
        let a_wide = os_str_to_wide(a);
        let b_wide = os_str_to_wide(b);

        let result = unsafe { StrCmpW(as_pcwstr(&a_wide), as_pcwstr(&b_wide)) };

        result.cmp(&0)
    });

    files
}

/// Converts an `OsStr` to a windows API compatible UTF16 wide char array
fn os_str_to_wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// Makes the wide string into a PCWSTR for windows API use
fn as_pcwstr(wide: &[u16]) -> PCWSTR {
    PCWSTR(wide.as_ptr())
}

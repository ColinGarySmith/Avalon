use std::path::{Path, PathBuf};
use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_StartMenu, SHGetKnownFolderPath}};

/// The same redirected per-user Start folder for both Avalon entry points.
pub fn folder() -> Option<PathBuf> {
    thread_local! {
        static ROOT: Option<PathBuf> = unsafe {
            let mut path = std::ptr::null_mut();
            if SHGetKnownFolderPath(&FOLDERID_StartMenu, 0, std::ptr::null_mut(), &mut path) != 0 || path.is_null() {
                None
            } else {
                let mut len = 0;
                while *path.add(len) != 0 { len += 1; }
                use std::os::windows::ffi::OsStringExt;
                let dir = PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(path, len)));
                CoTaskMemFree(path.cast());
                Some(dir)
            }
        };
    }
    ROOT.with(Clone::clone)
}

pub fn explorer_beside(taskbar: &Path) -> Option<PathBuf> {
    ["Avalon Explorer.exe", "rust-explorer.exe"].iter()
        .map(|name| taskbar.with_file_name(name))
        .find(|file| file.is_file())
}

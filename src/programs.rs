//! Resolve opaque app IDs from the current user's local Start menu. No shell strings.
use std::{
    os::windows::ffi::OsStrExt,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub fn list() -> Vec<(String, PathBuf)> {
    let mut result = Vec::new();
    for env in ["APPDATA", "ProgramData"] {
        if let Some(root) = std::env::var_os(env) {
            let root = PathBuf::from(root).join("Microsoft/Windows/Start Menu/Programs");
            if root.is_absolute() && !root.to_string_lossy().starts_with(r"\\") {
                walk(&root, 0, &mut result);
            }
        }
    }
    result.sort_by_key(|(_, p)| p.file_stem().unwrap_or_default().to_ascii_lowercase());
    result
}
fn walk(dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
    if depth > 6 || out.len() >= 500 {
        return;
    }
    let Ok(entries) = dir.read_dir() else { return };
    for entry in entries.flatten() {
        if out.len() >= 500 {
            break;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.file_attributes() & 0x400 != 0 {
            continue;
        }
        let path = entry.path();
        if meta.is_dir() {
            walk(&path, depth + 1, out)
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        {
            out.push((uuid::Uuid::new_v4().simple().to_string(), path));
        }
    }
}
pub fn open(path: &Path) -> Result<(), String> {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            verb: *const u16,
            file: *const u16,
            args: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
    }
    let file = path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<u16>>();
    let verb = "open\0".encode_utf16().collect::<Vec<_>>();
    let null = std::ptr::null();
    let result = unsafe { ShellExecuteW(0, verb.as_ptr(), file.as_ptr(), null, null, 1) };
    if result <= 32 {
        Err("APP_LAUNCH_FAILED".into())
    } else {
        Ok(())
    }
}

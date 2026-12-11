use crate::core;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
use windows_sys::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE};
use winreg::{RegKey, enums::*};

fn candidate(p: PathBuf, out: &mut BTreeSet<PathBuf>) {
    if let Ok(root) = core::normalize(&p) {
        out.insert(root);
    }
}
fn game_name(s: &str) -> bool {
    let lower = s.to_lowercase();
    lower.contains("fate") || s.contains("命运扳机") || s.contains("2002428")
}
fn inspect_container(p: &Path, out: &mut BTreeSet<PathBuf>) {
    candidate(p.to_owned(), out);
    if let Ok(items) = fs::read_dir(p) {
        for item in items.take(4096).flatten() {
            if let Ok(kind) = item.file_type()
                && (!kind.is_dir() || kind.is_symlink())
            {
                continue;
            }
            let name = item.file_name().to_string_lossy().to_string();
            if game_name(&name) {
                candidate(item.path(), out);
            }
            if ["rail_apps", "wegameapps", "games"].contains(&name.to_lowercase().as_str())
                && let Ok(sub) = fs::read_dir(item.path())
            {
                for x in sub.take(4096).flatten() {
                    if game_name(&x.file_name().to_string_lossy()) {
                        candidate(x.path(), out);
                    }
                }
            }
        }
    }
}
pub fn discover() -> Vec<PathBuf> {
    let mut out = BTreeSet::new();
    if let Some(p) = core::remembered() {
        candidate(p, &mut out);
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut parent = exe.parent();
        for _ in 0..4 {
            if let Some(p) = parent {
                candidate(p.to_owned(), &mut out);
                parent = p.parent();
            }
        }
    }
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            if let Ok(key) = RegKey::predef(hive).open_subkey_with_flags(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ | view,
            ) {
                for name in key.enum_keys().take(10000).flatten() {
                    if let Ok(k) = key.open_subkey(&name) {
                        let title = k.get_value::<String, _>("DisplayName").unwrap_or_default();
                        if !game_name(&title) && !game_name(&name) {
                            continue;
                        }
                        for field in ["InstallLocation", "InstallPath", "DisplayIcon"] {
                            if let Ok(value) = k.get_value::<String, _>(field) {
                                let clean =
                                    value.split(',').next().unwrap_or(&value).trim_matches('"');
                                candidate(PathBuf::from(clean), &mut out);
                            }
                        }
                    }
                }
            }
        }
    }
    unsafe {
        let drives = GetLogicalDrives();
        for i in 0..26 {
            if drives & (1 << i) == 0 {
                continue;
            }
            let drive = format!("{}:\\", (b'A' + i as u8) as char);
            let kind = GetDriveTypeW(core::wide(&drive).as_ptr());
            if kind != DRIVE_FIXED && kind != DRIVE_REMOVABLE {
                continue;
            }
            let base = PathBuf::from(&drive);
            for rel in [
                "",
                "Program Files",
                "Program Files (x86)",
                "Games",
                "WeGameApps",
                "WeGame",
                "SteamLibrary/steamapps/common",
                "Program Files (x86)/Steam/steamapps/common",
            ] {
                inspect_container(&base.join(rel), &mut out);
            }
        }
    }
    out.into_iter().collect()
}

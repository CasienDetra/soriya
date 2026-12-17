//! Update check: ask GitHub for the latest release and download a newer exe.
//!
//! The running exe cannot be overwritten, but it can be renamed, so the
//! downloaded file is swapped in on exit (see [`apply_on_exit`]).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::platform::windows::{exe_path, http, kernel32, tray, user32, wide, HWND};

/// Owner/repo the updater talks to.
const RELEASES_API: &str = "https://api.github.com/repos/CasienDetra/soriya/releases/latest";
const DOWNLOAD_BASE: &str = "https://github.com/CasienDetra/soriya/releases/download";
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
const MOVEFILE_COPY_ALLOWED: u32 = 0x2;

#[derive(Clone)]
pub struct Ready {
    pub version: String,
    pub path: PathBuf,
}

static READY: Mutex<Option<Ready>> = Mutex::new(None);

pub fn ready() -> Option<Ready> {
    READY.lock().unwrap().clone()
}

pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let text = text.trim().trim_start_matches('v');
    let core = text.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

/// The `tag_name` of a GitHub release JSON body.
pub fn tag_from_release_json(json: &str) -> Option<String> {
    const KEY: &str = "\"tag_name\"";
    let after_key = &json[json.find(KEY)? + KEY.len()..];
    let after_colon = &after_key[after_key.find(':')? + 1..];
    let open = after_colon.find('"')?;
    let body = &after_colon[open + 1..];
    let close = body.find('"')?;
    Some(body[..close].to_string())
}

pub fn asset_url(tag: &str) -> String {
    format!("{DOWNLOAD_BASE}/{tag}/soriya.exe")
}

fn download_path(tag: &str) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("Soriya");
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!("soriya-{tag}.exe"))
}

/// Checks for a newer release on a background thread, downloads it, then
/// tells the tray window with [`tray::WM_UPDATE`].
pub fn check_in_background(hwnd: HWND) {
    std::thread::spawn(move || {
        let Some(body) = http::get_bytes(RELEASES_API) else {
            return;
        };
        let json = String::from_utf8_lossy(&body);
        let Some(tag) = tag_from_release_json(&json) else {
            return;
        };
        if !is_newer(&tag, CURRENT_VERSION) {
            return;
        }
        let path = download_path(&tag);
        if !http::download(&asset_url(&tag), &path) || !looks_like_exe(&path) {
            let _ = std::fs::remove_file(&path);
            return;
        }
        *READY.lock().unwrap() = Some(Ready { version: tag, path });
        unsafe {
            user32::PostMessageW(hwnd, tray::WM_UPDATE, 0, 0);
        }
    });
}

/// A usable download has a DOS header and a PE header where it points.
fn looks_like_exe(path: &PathBuf) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut dos = [0u8; 0x40];
    if file.read_exact(&mut dos).is_err() || &dos[..2] != b"MZ" {
        return false;
    }
    let pe_offset = u32::from_le_bytes([dos[0x3c], dos[0x3d], dos[0x3e], dos[0x3f]]) as u64;
    if file.seek(SeekFrom::Start(pe_offset)).is_err() {
        return false;
    }
    let mut signature = [0u8; 4];
    file.read_exact(&mut signature).is_ok() && &signature == b"PE\0\0"
}

/// Swaps the downloaded exe in place. Called once, on the way out.
pub fn apply_on_exit() -> ExitOutcome {
    let Some(ready) = ready() else {
        return ExitOutcome::Done;
    };
    let Some(current) = exe_path() else {
        return ExitOutcome::Failed;
    };
    let old = current.with_extension("old.exe");
    swap(&current, &old, &ready.path, |from, to, flags| unsafe {
        let from = wide(&from.to_string_lossy());
        let to = wide(&to.to_string_lossy());
        kernel32::MoveFileExW(from.as_ptr(), to.as_ptr(), flags) != 0
    })
}

/// What happened to a pending update on exit.
pub enum ExitOutcome {
    /// No update was pending, or the new exe is in place.
    Done,
    /// The update failed; the previous exe is back in place.
    Failed,
    /// The update failed and the previous exe could not be restored.
    /// It is preserved at this path for recovery.
    OldKept(PathBuf),
}

/// Swaps `new` in for `current`, rolling back into `old` on failure.
/// `move_file(from, to, flags)` renames a file and reports success.
fn swap(
    current: &Path,
    old: &Path,
    new: &Path,
    mut move_file: impl FnMut(&Path, &Path, u32) -> bool,
) -> ExitOutcome {
    if !move_file(current, old, MOVEFILE_REPLACE_EXISTING) {
        return ExitOutcome::Failed;
    }
    if move_file(
        new,
        current,
        MOVEFILE_REPLACE_EXISTING | MOVEFILE_COPY_ALLOWED,
    ) {
        return ExitOutcome::Done;
    }
    // Put the old exe back so the app stays launchable.
    if move_file(old, current, MOVEFILE_REPLACE_EXISTING) {
        ExitOutcome::Failed
    } else {
        ExitOutcome::OldKept(old.to_path_buf())
    }
}

/// Removes the previous exe left behind by an update.
pub fn cleanup() {
    let Some(current) = exe_path() else {
        return;
    };
    let old = wide(&current.with_extension("old.exe").to_string_lossy());
    unsafe {
        kernel32::DeleteFileW(old.as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_rollback_names_the_old_exe() {
        let current = Path::new("soriya.exe");
        let old = Path::new("soriya.old.exe");
        let new = Path::new("download.exe");

        assert!(matches!(
            swap(current, old, new, |_, _, _| true),
            ExitOutcome::Done
        ));

        // The new exe fails to move in and the rollback fails too.
        let moves = std::cell::Cell::new(0);
        let outcome = swap(current, old, new, |_, _, _| {
            moves.set(moves.get() + 1);
            moves.get() == 1
        });
        assert!(matches!(outcome, ExitOutcome::OldKept(path) if path == old));

        // The new exe fails to move in, but the rollback succeeds.
        let moves = std::cell::Cell::new(0);
        let outcome = swap(current, old, new, |_, _, _| {
            moves.set(moves.get() + 1);
            moves.get() != 2
        });
        assert!(matches!(outcome, ExitOutcome::Failed));
    }

    #[test]
    fn an_exe_needs_a_pe_header() {
        let path = std::env::temp_dir().join(format!("soriya-magic-{}.exe", std::process::id()));
        let mut dos = [0u8; 0x40];
        dos[..2].copy_from_slice(b"MZ");
        dos[0x3c..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        let mut good = dos.to_vec();
        good.extend_from_slice(b"PE\0\0");
        std::fs::write(&path, &good).unwrap();
        assert!(looks_like_exe(&path));
        std::fs::write(&path, &dos).unwrap();
        assert!(!looks_like_exe(&path));
        std::fs::write(&path, b"MZ").unwrap();
        assert!(!looks_like_exe(&path));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn newer_versions_are_detected() {
        assert!(is_newer("v0.1.1", "0.1.0"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        assert!(!is_newer("garbage", "0.1.0"));
    }

    #[test]
    fn tag_is_read_from_release_json() {
        let json =
            r#"{"url":"https://api.github.com/x","tag_name":"v0.2.0","name":"Soriya 0.2.0"}"#;
        assert_eq!(tag_from_release_json(json), Some("v0.2.0".to_string()));
        assert_eq!(tag_from_release_json("{}"), None);
    }

    #[test]
    fn asset_url_points_at_the_release_exe() {
        assert_eq!(
            asset_url("v0.2.0"),
            "https://github.com/CasienDetra/soriya/releases/download/v0.2.0/soriya.exe"
        );
    }

    #[test]
    fn version_without_patch_or_prefix_still_parses() {
        assert_eq!(parse_version("1"), Some((1, 0, 0)));
        assert_eq!(parse_version("v2.3"), Some((2, 3, 0)));
        assert_eq!(parse_version("v2.3.4-beta.1"), Some((2, 3, 4)));
    }
}

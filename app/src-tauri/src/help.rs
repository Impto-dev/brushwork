//! What the Help menu opens, and whether there is a newer version.

use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use std::{env, fs, process};
use workshop::{run::wait, tools::curl};

const HOME: &str = "https://github.com/Impto-dev/brushwork";
/// The address for the latest one leaves out test versions, so this asks for a few and looks.
const VERSIONS: &str = "https://api.github.com/repos/Impto-dev/brushwork/releases?per_page=5";
const LICENCES: &str = "Licences of others.txt";
/// Windows does not open longer addresses.
const LONGEST: usize = 2000;

#[derive(Debug, PartialEq, Serialize)]
pub struct Newer {
    /// Such as "v0.2.0".
    tag: String,
    /// The first line of what its makers wrote about it.
    about: String,
}

type Number = (u32, u32, u32);

fn number(tag: &str) -> Option<Number> {
    let tag = tag.strip_prefix('v').unwrap_or(tag);
    let mut parts = tag.split('-').next()?.split('.').map(|p| p.parse().ok());
    let out = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(out)
}

/// A tag becomes part of an address, so only plain ones will do.
fn plain(tag: &str) -> bool {
    let fine = |b: u8| b.is_ascii_alphanumeric() || b == b'.' || b == b'-';
    tag.len() < 40 && tag.bytes().all(fine) && number(tag).is_some()
}

fn newer(list: &[u8], than: &str) -> Option<Newer> {
    let list: Vec<Value> = serde_json::from_slice(list).ok()?;
    let tags = list.iter().filter_map(|v| {
        let tag = v["tag_name"].as_str().filter(|t| plain(t))?;
        Some((number(tag)?, tag, v))
    });
    let (best, tag, v) = tags.max_by_key(|t| t.0)?;
    if best <= number(than)? {
        return None;
    }
    let lines = v["body"].as_str().unwrap_or_default().lines();
    let mut lines = lines.map(str::trim);
    let about = lines.find(|l| !l.is_empty() && !l.starts_with('#'));
    Some(Newer {
        tag: tag.into(),
        about: about.unwrap_or_default().chars().take(120).collect(),
    })
}

/// Asks GitHub for the list of versions. Nothing is sent along, and no answer is no news.
#[tauri::command(async)]
pub fn new_version() -> Option<Newer> {
    let work = env::temp_dir().join(format!("brushwork-version-{}", process::id()));
    fs::create_dir_all(&work).ok()?;
    let answer = work.join("versions.json");
    let mut c = curl(1 << 20);
    c.arg("--output").arg(&answer).arg("--url").arg(VERSIONS);
    let never = AtomicBool::new(false);
    let log = work.join("log.txt");
    let said = wait(c, &log, Duration::from_secs(30), &never, &|| {});
    let list = said.is_ok_and(|s| s.0).then(|| fs::read(&answer).ok());
    let _ = fs::remove_dir_all(&work);
    newer(&list??, env!("CARGO_PKG_VERSION"))
}

/// Opens a page in the browser, or a file in the program that belongs to it. Explorer could do
/// it too, but shows your documents for a long address.
pub fn show(what: impl AsRef<Path>) -> Result<(), String> {
    #[cfg(windows)]
    let fine = {
        use std::os::windows::ffi::OsStrExt;
        use std::ptr::null;
        use windows_sys::Win32::System::Com::{
            CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
        };
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let what: Vec<u16> = what.as_ref().as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: the text ends in a zero and lives until the call is over. Only a start that
        // went well is ended again.
        unsafe {
            let own = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
            let window = std::ptr::null_mut();
            let said = ShellExecuteW(window, null(), what.as_ptr(), null(), null(), SW_SHOWNORMAL);
            if own {
                CoUninitialize();
            }
            said as usize > 32
        }
    };
    #[cfg(not(windows))]
    let fine = process::Command::new("xdg-open")
        .arg(what.as_ref())
        .spawn()
        .is_ok();
    fine.then_some(())
        .ok_or_else(|| "Windows could not open that.".into())
}

#[tauri::command(async)]
pub fn open_source() -> Result<(), String> {
    show(HOME)
}

#[tauri::command(async)]
pub fn open_version(tag: String) -> Result<(), String> {
    if !plain(&tag) {
        return Err("That is not a version.".into());
    }
    show(format!("{HOME}/releases/tag/{tag}"))
}

/// The list is put beside the program when it is installed.
#[tauri::command(async)]
pub fn open_licences() -> Result<(), String> {
    let list = env::current_exe().map_err(|e| e.to_string())?;
    let list = list.with_file_name(LICENCES);
    if !list.is_file() {
        return Err(format!(
            "“{LICENCES}” comes with the installer, and this copy was not installed with it."
        ));
    }
    show(list)
}

/// The page to report a problem on. `filled` is what is already typed in there.
fn report(filled: &str) -> Result<String, String> {
    let fine = |b: u8| b.is_ascii_alphanumeric() || b"-_.!~*'()%=&".contains(&b);
    if !filled.bytes().all(fine) {
        return Err("That can't be part of an address.".into());
    }
    let page = format!("{HOME}/issues/new?{filled}");
    if page.len() > LONGEST {
        return Err("That is too long to open. Copy it and paste it there.".into());
    }
    Ok(page)
}

#[tauri::command(async)]
pub fn open_report(filled: String) -> Result<(), String> {
    show(report(&filled)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_version_is_news() {
        let list = br##"[
            {"tag_name": "v0.2.0", "body": "# New\r\n\r\nDoors that lock\r\nMore"},
            {"tag_name": "v0.10.1-beta.2", "body": null},
            {"tag_name": "v99.0.0/../../evil", "body": "x"},
            {"tag_name": "nightly"}
        ]"##;
        let found = newer(list, "0.2.0").unwrap();
        assert_eq!((&*found.tag, &*found.about), ("v0.10.1-beta.2", ""));
        assert_eq!(newer(list, "0.10.1"), None);
        assert_eq!(newer(list, "1.0.0"), None);
        let one = br##"[{"tag_name": "v0.2.0", "body": "# New\r\n\r\nDoors that lock\r\nMore"}]"##;
        assert_eq!(newer(one, "0.1.9").unwrap().about, "Doors that lock");
        for bad in ["", "[]", "{\"message\":\"Not Found\"}", "[1]"] {
            assert_eq!(newer(bad.as_bytes(), "0.1.0"), None);
        }
    }

    #[test]
    fn a_report_stays_on_its_page() {
        assert!(report("title=a%20b&body=c%0A").unwrap().ends_with("c%0A"));
        for bad in ["title=a b", "title=\"", "x#y", "a\n"] {
            assert!(report(bad).is_err());
        }
        assert!(report(&"a".repeat(LONGEST)).is_err());
    }
}

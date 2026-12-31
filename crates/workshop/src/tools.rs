//! The two free programs this needs. They are downloaded once, from their makers, and only used
//! when they are exactly the files we looked at.

use crate::run::{quiet, wait, windows};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

#[derive(Debug, Serialize)]
pub struct Tool {
    pub name: &'static str,
    pub maker: &'static str,
    pub about: &'static str,
    /// About how much is downloaded, and what stays on the disk, in megabytes.
    pub download: u32,
    pub disk: u32,
    #[serde(skip)]
    pub url: &'static str,
    #[serde(skip)]
    pub size: u64,
    #[serde(skip)]
    pub sha256: &'static str,
    #[serde(skip)]
    program: &'static str,
}

/// Valve's own downloader. This small file is from 2013 and gets the rest from Valve itself,
/// which checks its own updates.
pub const STEAM: Tool = Tool {
    name: "SteamCMD",
    maker: "Valve",
    about: "Downloads maps from the Workshop",
    download: 35,
    disk: 180,
    url: "https://steamcdn-a.akamaihd.net/client/installer/steamcmd.zip",
    size: 774_825,
    sha256: "7669b170dee42db8ee2273775ed7dfb2d173bdba1b849f70d2c7b379290bce13",
    program: "steamcmd.exe",
};

/// Public domain (Unlicense). It brings the Java it needs. The hash is the one GitHub lists.
pub const SOURCE: Tool = Tool {
    name: "BSPSource",
    maker: "ata4 and others",
    about: "Turns a finished map back into blocks",
    download: 46,
    disk: 61,
    url: "https://github.com/ata4/bspsrc/releases/download/v1.4.8/bspsrc-windows.zip",
    size: 45_781_672,
    sha256: "6297f7fa567adbaf72738b0a707ff45916edc920c66543098408e4b9d41ec4a9",
    program: "bin/java.exe",
};

pub fn sha256(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut part = vec![0; 1 << 20];
    loop {
        let n = file.read(&mut part)?;
        if n == 0 {
            break;
        }
        hash.update(&part[..n]);
    }
    Ok(hex(&hash.finalize()))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Tool {
    /// Another version gets another folder.
    fn folder(&self, home: &Path) -> PathBuf {
        home.join(format!("{}-{}", self.name, &self.sha256[..8]))
    }

    pub fn find(&self, home: &Path) -> Option<PathBuf> {
        Some(self.folder(home).join(self.program)).filter(|p| p.is_file())
    }

    /// Downloads it, unless it is there. `progress` gets the part that is done, from 0 to 1.
    pub fn get(
        &self,
        home: &Path,
        work: &Path,
        stop: &AtomicBool,
        progress: &dyn Fn(f64),
    ) -> Result<PathBuf, String> {
        if let Some(p) = self.find(home) {
            return Ok(p);
        }
        let zip = work.join(format!("{}.zip", self.name));
        let look = || {
            let have = fs::metadata(&zip).map_or(0, |m| m.len());
            progress(have as f64 / self.size as f64);
        };
        download(self.url, &zip, self.size, stop, &look).map_err(|e| {
            crate::or_stopped(e, |e| format!("{} could not be downloaded. {e}", self.name))
        })?;
        self.check(&zip)?;
        self.unpack(&zip, home, work, stop)
    }

    /// Nothing from the internet is opened before this.
    pub fn check(&self, zip: &Path) -> Result<(), String> {
        let found = sha256(zip).map_err(|e| e.to_string())?;
        if found == self.sha256 {
            return Ok(());
        }
        let _ = fs::remove_file(zip);
        Err(format!("The download of {} is not the file Brushwork knows, so it was thrown away and nothing was started. A newer Brushwork may know it.", self.name))
    }

    fn unpack(
        &self,
        zip: &Path,
        home: &Path,
        work: &Path,
        stop: &AtomicBool,
    ) -> Result<PathBuf, String> {
        let text = |e: std::io::Error| format!("{} could not be unpacked. {e}", self.name);
        let part = home.join(format!("{}-{}.part", self.name, std::process::id()));
        let _ = fs::remove_dir_all(&part);
        fs::create_dir_all(&part).map_err(text)?;
        let mut c = quiet(windows("tar.exe"));
        c.arg("-xf").arg(zip).arg("-C").arg(&part);
        let done = wait(
            c,
            &work.join("unpack.txt"),
            Duration::from_secs(180),
            stop,
            &|| {},
        );
        let _ = fs::remove_file(zip);
        let fine = done.as_ref().is_ok_and(|d| d.0) && part.join(self.program).is_file();
        if fine {
            // Another editor may have been faster. Then its copy is just as good.
            let _ = fs::rename(&part, self.folder(home));
        }
        let _ = fs::remove_dir_all(&part);
        done?;
        let missing = || format!("{} could not be unpacked.", self.name);
        self.find(home).ok_or_else(missing)
    }
}

/// Uses the curl that comes with Windows. Only encrypted connections, also after a redirect.
pub fn curl(most: u64) -> std::process::Command {
    let mut c = quiet(windows("curl.exe"));
    // Must come first: leaves out a settings file that could change all of this.
    c.arg("--disable");
    c.args([
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--max-redirs",
        "5",
    ]);
    c.args([
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "20",
    ]);
    c.args(["--max-filesize", &most.to_string()]);
    c
}

pub fn download(
    url: &str,
    to: &Path,
    most: u64,
    stop: &AtomicBool,
    look: &dyn Fn(),
) -> Result<(), String> {
    let folder = to.parent().unwrap_or(Path::new(""));
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let mut c = curl(most);
    c.arg("--output").arg(to).arg("--url").arg(url);
    let log = to.with_extension("txt");
    let (fine, said) = wait(c, &log, Duration::from_secs(1800), stop, look)?;
    let why = said.lines().last().unwrap_or_default().trim().to_string();
    if fine {
        Ok(())
    } else {
        Err(if why.is_empty() {
            "Is the internet on?".into()
        } else {
            why
        })
    }
}

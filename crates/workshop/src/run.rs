//! Runs other programs without their windows, and stops them when asked.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const STOPPED: &str = "Stopped.";

pub fn quiet(program: impl AsRef<Path>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program.as_ref());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window.
        c.creation_flags(0x0800_0000);
    }
    c
}

/// A program that comes with Windows. The full path, so nothing else can take its place.
pub fn windows(name: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    Path::new(&root).join("System32").join(name)
}

/// SteamCMD starts itself again after an update, so what it started has to stop too.
fn stop_all(child: &mut Child) {
    let _ = quiet(windows("taskkill.exe"))
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

/// Waits for a program and gives whether it went well and what it said. `look` is called a few
/// times each second.
pub fn wait(
    mut c: Command,
    log: &Path,
    most: Duration,
    stop: &AtomicBool,
    look: &dyn Fn(),
) -> Result<(bool, String), String> {
    let text = |e: io::Error| e.to_string();
    let file = fs::File::create(log).map_err(text)?;
    let twin = file.try_clone().map_err(text)?;
    c.stdin(Stdio::null()).stdout(file).stderr(twin);
    let mut child = c.spawn().map_err(text)?;
    let end = Instant::now() + most;
    let mut turn = 0u32;
    let done = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {}
            Err(e) => {
                stop_all(&mut child);
                return Err(e.to_string());
            }
        }
        if stop.load(Ordering::Relaxed) {
            stop_all(&mut child);
            return Err(STOPPED.into());
        }
        if Instant::now() > end {
            stop_all(&mut child);
            return Err("It took too long.".into());
        }
        if turn % 6 == 0 {
            look();
        }
        turn += 1;
        std::thread::sleep(Duration::from_millis(50));
    };
    let said = fs::read(log).unwrap_or_default();
    Ok((done, String::from_utf8_lossy(&said).into()))
}

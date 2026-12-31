//! Finds what a map needs, packs it and puts it on the Steam Workshop. Packing and uploading is
//! done by Garry's Mod's own tools, so nobody has to sign in here.

mod inside;
pub mod known;
mod pack;
pub mod picture;
mod upload;
mod uses;

pub use inside::change as change_inside;
pub use pack::{pack, Ask, Packed, TAGS};
pub use upload::{read as read_upload, stage, upload, Sent, Target};
pub use uses::{find, Group, Missing, Uses, Whose};

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// One of the game's own programs, without a window and with nothing to type.
fn tool(gmod: &Path, name: &str) -> Result<Command, String> {
    let found = [format!("bin/{name}.exe"), format!("bin/win64/{name}.exe")]
        .iter()
        .map(|p| gmod.join(p))
        .find(|p| p.is_file());
    let exe: PathBuf = found.ok_or(format!(
        "{name}.exe is missing from Garry's Mod. In Steam, verify the game's files."
    ))?;
    let mut c = Command::new(exe);
    c.stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(NO_WINDOW);
    }
    Ok(c)
}

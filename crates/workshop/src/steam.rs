//! Finds a map on the Workshop and downloads it with Valve's own tool, without an account.

use crate::run::{quiet, wait};
use crate::tools::{curl, STEAM};
use crate::{or_stopped, size_of};
use base64::{prelude::BASE64_STANDARD, Engine};
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

const GMOD: &str = "4000";
const LIST: &str = "https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub number: String,
    pub title: String,
    pub size: u64,
    /// Where Steam has its picture.
    #[serde(skip)]
    pub shot: String,
    /// The picture itself, for the window.
    pub picture: Option<String>,
    /// Steam has it on this computer already.
    pub here: bool,
}

/// The number in a link to a Workshop page, or just the number.
pub fn number(text: &str) -> Option<String> {
    let text = text.trim();
    let right = |n: &str| {
        let fine = (4..=20).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit());
        fine.then(|| n.to_string())
    };
    if let Some(n) = right(text) {
        return Some(n);
    }
    let rest = text.split_once("steamcommunity.com/")?.1;
    let page =
        rest.starts_with("sharedfiles/filedetails") || rest.starts_with("workshop/filedetails");
    let settings = rest.split_once('?').filter(|_| page)?.1;
    let settings = settings.split('#').next()?;
    settings
        .split('&')
        .find_map(|s| right(s.strip_prefix("id=")?))
}

/// What Steam says about it.
pub fn read(data: &[u8], number: &str) -> Result<Item, String> {
    let odd = "Steam gave an answer Brushwork does not understand. Try again later.";
    let all: Value = serde_json::from_slice(data).map_err(|_| odd)?;
    let v = &all["response"]["publishedfiledetails"][0];
    let whole = |v: &Value| v.as_u64().or_else(|| v.as_str()?.parse().ok());
    if whole(&v["result"]) != Some(1) {
        return Err("Steam has no page with that number, or it is private.".into());
    }
    if whole(&v["consumer_app_id"]) != GMOD.parse().ok() {
        return Err("That is for another game, not for Garry's Mod.".into());
    }
    let size = whole(&v["file_size"]).unwrap_or(0);
    if size == 0 {
        return Err("That page has no files of its own. If it is a collection, open the page of the map inside it.".into());
    }
    let word = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    Ok(Item {
        number: number.into(),
        title: word("title"),
        size,
        shot: word("preview_url"),
        picture: None,
        here: false,
    })
}

/// Asks Steam about a map. Only its number is sent.
pub fn look_up(number: &str, gmod: Option<&Path>, work: &Path) -> Result<Item, String> {
    let never = AtomicBool::new(false);
    let ask = |c: std::process::Command, name: &str| {
        wait(c, &work.join(name), Duration::from_secs(40), &never, &|| {})
    };
    fs::create_dir_all(work).map_err(|e| e.to_string())?;
    let answer = work.join("item.json");
    let _ = fs::remove_file(&answer);
    let mut c = curl(4 << 20);
    c.args(["--data", "itemcount=1", "--data"]);
    c.arg(format!("publishedfileids[0]={number}"));
    c.arg("--output").arg(&answer).arg("--url").arg(LIST);
    let (fine, _) = ask(c, "item.txt")?;
    let data = fs::read(&answer).ok().filter(|_| fine);
    let data = data.ok_or("Steam could not be reached. Is the internet on?")?;
    let mut item = read(&data, number)?;
    item.here = local(number, gmod).is_some();
    // It is only nice to have, so a problem with it doesn't matter.
    if item.shot.starts_with("https://") {
        let shot = work.join("item.picture");
        let _ = fs::remove_file(&shot);
        let mut c = curl(4 << 20);
        c.arg("--output").arg(&shot).arg("--url").arg(&item.shot);
        if ask(c, "picture.txt").is_ok_and(|a| a.0) {
            item.picture = fs::read(&shot).ok().and_then(|d| picture(&d));
        }
    }
    Ok(item)
}

fn picture(data: &[u8]) -> Option<String> {
    let kind = match data {
        [0xff, 0xd8, 0xff, ..] => "jpeg",
        [0x89, b'P', b'N', b'G', ..] => "png",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        _ => return None,
    };
    Some(format!(
        "data:image/{kind};base64,{}",
        BASE64_STANDARD.encode(data)
    ))
}

fn addon_in(folder: &Path) -> Option<PathBuf> {
    let all = fs::read_dir(folder).ok()?.flatten().map(|e| e.path());
    all.filter(|p| p.is_file())
        .find(|p| p.extension().is_some_and(|e| e == "gma" || e == "bin"))
}

/// Steam downloads what somebody subscribes to. Then nothing has to be downloaded again.
pub fn local(number: &str, gmod: Option<&Path>) -> Option<PathBuf> {
    let steamapps = gmod?.parent()?.parent()?;
    addon_in(&steamapps.join("workshop/content").join(GMOD).join(number))
}

/// Downloads an addon into `to` and gives back the file.
pub fn download(
    item: &Item,
    steam: &Path,
    to: &Path,
    stop: &AtomicBool,
    progress: &dyn Fn(f64),
) -> Result<PathBuf, String> {
    // It says a file is there when it was deleted, so each download starts with nothing.
    let _ = fs::remove_dir_all(to);
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let done = to
        .join("steamapps/workshop/content")
        .join(GMOD)
        .join(&item.number);
    let part = to.join("steamapps/workshop/downloads");
    let look = || {
        let have = size_of(&done).max(size_of(&part));
        progress(have as f64 / item.size.max(1) as f64);
    };
    let mut said = String::new();
    // The first time it is busy with its own update, and can then forget what it was asked.
    for _ in 0..2 {
        let mut c = quiet(steam);
        c.current_dir(steam.parent().unwrap_or(to));
        c.arg("+force_install_dir").arg(to);
        c.args([
            "+login",
            "anonymous",
            "+workshop_download_item",
            GMOD,
            &item.number,
            "+quit",
        ]);
        let most = Duration::from_secs(3 * 60 * 60);
        said = wait(c, &to.join("steam.txt"), most, stop, &look)
            .map_err(|e| or_stopped(e, |e| format!("{} could not download it. {e}", STEAM.name)))?
            .1;
        if let Some(file) = addon_in(&done) {
            return Ok(file);
        }
    }
    let why = said.lines().rev().find(|l| l.contains("ERROR"));
    let why = why.map(|l| l.trim().trim_start_matches("ERROR!").trim());
    Err(format!(
        "Steam did not give the map. {}",
        why.unwrap_or("Try again later.")
    ))
}

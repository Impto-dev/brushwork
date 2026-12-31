//! Puts a packed map on the Workshop with Garry's Mod's own tool. It uses the Steam that is
//! running, so no name or password is ever asked for.

use crate::tool;
use serde::Serialize;
use std::io::Read;
use std::path::Path;
use std::process::Stdio;

pub enum Target<'a> {
    New,
    /// A map that is there already, with what is new about it.
    Update {
        number: &'a str,
        news: &'a str,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Sent {
    /// Its number in the Workshop. A failed upload can have one too: then the page exists, but
    /// is empty, and trying again must fill that page.
    pub number: Option<String>,
    /// What went wrong.
    pub error: Option<String>,
    /// Steam wants the person to accept its Workshop rules first.
    pub agree: bool,
}

/// `gma` and `picture` must be in the same folder. `progress` gets a few words, and how much of
/// it is done when that is known.
pub fn upload(
    gmod: &Path,
    gma: &Path,
    picture: Option<&Path>,
    target: &Target,
    progress: &dyn Fn(&str, Option<u8>),
) -> Result<Sent, String> {
    let name = |p: &Path| p.file_name().unwrap_or_default().to_owned();
    let mut c = tool(gmod, "gmpublish")?;
    c.current_dir(gma.parent().unwrap_or(gma));
    match target {
        Target::New => {
            c.arg("create");
        }
        Target::Update { number, news } => {
            if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
                return Err("That is not a Workshop number.".into());
            }
            c.args(["update", "-id", number]);
            if !news.trim().is_empty() {
                c.args(["-changes", news.trim()]);
            }
        }
    }
    c.arg("-addon").arg(name(gma));
    if let Some(p) = picture {
        c.arg("-icon").arg(name(p));
    }
    let mut child = c
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Garry's Mod's upload tool could not start. {e}"))?;
    let mut pipe = child.stdout.take().ok_or("no output")?;
    let mut text = Vec::new();
    let mut part = [0; 1024];
    while let Ok(n @ 1..) = pipe.read(&mut part) {
        text.extend(&part[..n]);
        if let Some((words, done)) = stage(&String::from_utf8_lossy(&text)) {
            progress(words, done);
        }
    }
    let _ = child.wait();
    let mut sent = read(&String::from_utf8_lossy(&text));
    if let Target::Update { number, .. } = target {
        sent.number = Some((*number).into());
    }
    Ok(sent)
}

/// What it is doing now, from everything it wrote so far.
pub fn stage(text: &str) -> Option<(&'static str, Option<u8>)> {
    let line = text.split(['\r', '\n']).rfind(|l| !l.trim().is_empty())?;
    let percent = line
        .split_once('%')
        .and_then(|(n, _)| n.trim().parse::<u8>().ok());
    if percent.is_some() {
        return Some(("Uploading", percent));
    }
    let known = [
        ("Preparing", "Getting ready"),
        ("Requesting", "Making its page"),
        ("Uploading", "Uploading"),
        ("Updating", "Getting ready"),
        ("Submitting", "Uploading"),
    ];
    let found = known
        .iter()
        .find(|(start, _)| line.trim().starts_with(start));
    found.map(|(_, words)| (*words, None))
}

/// Understands what the tool wrote.
pub fn read(text: &str) -> Sent {
    let after = |mark: &str| {
        let rest = text.split_once(mark)?.1;
        let number: String = rest.chars().take_while(char::is_ascii_digit).collect();
        (!number.is_empty()).then_some(number)
    };
    let number = after("Your new item ID is ").or_else(|| after("filedetails/?id="));
    let agree = text.contains("must agree to Workshop ToS");
    // Only how a line starts counts: the rest can hold the name of the map.
    let starts = [
        "Item creation failed",
        "Creation failed",
        "Update failed",
        "Image update failed",
        "Failed to",
        "Couldn't",
        "Icon is too large",
        "Image is the wrong size",
        "Error",
        "This addon doesn't",
        "Addon doesn't",
        "Addon has",
        "Addon version",
        "Missing -",
    ];
    let bad = text
        .lines()
        .map(str::trim)
        .find(|l| starts.iter().any(|w| l.starts_with(w)));
    let finished = text.contains("Success!") || text.contains("Addon creation finished");
    let error = if agree {
        Some("Steam asks you to accept its Workshop rules first.".into())
    } else if let Some(line) = bad {
        Some(explain(line))
    } else if !finished {
        Some("Steam did not answer. Is Steam running, and are you signed in?".into())
    } else {
        None
    };
    Sent {
        number,
        error,
        agree,
    }
}

fn explain(line: &str) -> String {
    let l = line.to_lowercase();
    let known = [
        (
            "not logged on",
            "Steam is not signed in. Start Steam, then try again.",
        ),
        ("no internet", "There is no internet connection."),
        ("logged in elsewhere", "Steam is signed in somewhere else."),
        (
            "limited user",
            "Steam doesn't let new accounts upload until they have spent a little money.",
        ),
        (
            "access denied",
            "Steam says this map is not yours, or was hidden or banned.",
        ),
        (
            "file not found",
            "This map is no longer on the Workshop. Upload it as a new map.",
        ),
        (
            "limit exceeded",
            "Your Steam Cloud space for this game is full, or the picture is too big.",
        ),
        (
            "timed out",
            "Steam took too long to answer. Try again in a few minutes.",
        ),
        (
            "service unavailable",
            "Steam's servers are busy. Try again in a few minutes.",
        ),
    ];
    match known.iter().find(|(k, _)| l.contains(k)) {
        Some((_, say)) => (*say).into(),
        None => format!("Steam refused it: {line}"),
    }
}

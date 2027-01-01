//! Reflections. Only the game can take the pictures for them, so this tells it to, and keeps the
//! pictures, because every build starts without them.

use crate::leak::spots;
use crate::{game, STOPPED};
use content::{inside, vmt::Material, Content};
use scene::math::{vec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};
use std::{fs, thread};
use vmf::Document;

/// A place where the game takes a picture all around.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Point {
    pub key: u32,
    pub name: String,
    pub at: Vec3,
    /// As it is in the map. Nothing and 0 are the usual size.
    pub size: String,
    /// There is a picture from here.
    pub made: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct State {
    pub points: Vec<Point>,
    /// Where pictures are missing.
    pub missing: Vec<Vec3>,
    /// The map has a hole, so nobody can say where they are missing.
    pub open: bool,
    /// Something in the map reflects.
    pub shiny: bool,
    /// The map changed since the pictures were taken.
    pub changed: bool,
    /// For who the pictures are: games with HDR on, and games with it off.
    pub hdr: bool,
    pub plain: bool,
}

/// What is known about the pictures of one map, next to the pictures.
#[derive(Default, Serialize, Deserialize)]
struct Made {
    /// Of the map as it was then.
    print: u64,
}

const LIST: &str = "made.json";

fn print(map: &Document) -> u64 {
    let mut h = DefaultHasher::new();
    map.to_bytes().hash(&mut h);
    h.finish()
}

/// Where the pictures of a map are kept. `all` is the folder for those of all maps.
pub fn folder(all: &Path, map: &Path) -> PathBuf {
    let mut h = DefaultHasher::new();
    map.to_string_lossy().to_lowercase().hash(&mut h);
    all.join(format!("{:016x}", h.finish()))
}

fn points(map: &Document) -> Vec<Point> {
    let of = |e: &vmf::Block| {
        let class = e.get("classname").unwrap_or_default();
        let at = vec3(&e.get("origin").unwrap_or_default());
        let at = at.filter(|_| class.eq_ignore_ascii_case("env_cubemap"))?;
        Some(Point {
            key: e.key(),
            name: e.get("targetname").unwrap_or_default().to_string(),
            at,
            size: e.get("cubemapsize").unwrap_or_default().to_string(),
            made: false,
        })
    };
    map.blocks("entity").filter_map(of).collect()
}

/// What the compiler calls the picture of a place. It leaves out what is behind the point.
fn file_name(at: Vec3) -> String {
    let [x, y, z] = at.map(|n| n as i64);
    format!("c{x}_{y}_{z}")
}

/// Whether this is a picture of a place, and not the one for all the rest.
fn is_picture(file: &str) -> bool {
    let stem = file.strip_suffix(".vtf").unwrap_or_default();
    let stem = stem.strip_suffix(".hdr").unwrap_or(stem);
    stem.strip_prefix('c').is_some_and(|s| {
        let n: Vec<&str> = s.split('_').collect();
        n.len() == 3 && n.iter().all(|n| n.parse::<i64>().is_ok())
    })
}

/// Whether anything in the map shows its surroundings.
fn is_shiny(scene: &scene::Scene, content: &Content) -> bool {
    let content = &content.for_map(scene.files());
    let shiny = |name: &str| {
        Material::load(content, name).is_some_and(|m| {
            let asks = |k| {
                m.get(k)
                    .is_some_and(|v| v.eq_ignore_ascii_case("env_cubemap"))
            };
            asks("$envmap") || m.shader.eq_ignore_ascii_case("water")
        })
    };
    let models: BTreeSet<String> = scene
        .items
        .iter()
        .filter(|i| !i.hidden && !i.model.is_empty())
        .map(|i| i.model.to_lowercase())
        .collect();
    scene.materials.iter().any(|m| shiny(&m.to_lowercase()))
        || models.iter().any(|m| {
            let files = content::model::files(content, m);
            let names = files.iter().filter_map(|f| {
                let f = f.strip_prefix("materials/")?;
                f.strip_suffix(".vmt")
            });
            names.into_iter().any(shiny)
        })
}

/// How it is with the reflections of a map. `kept` has its pictures, if there are any.
pub fn state(
    map: &Document,
    content: &Content,
    kept: Option<&Path>,
    see_through: &dyn Fn(&str) -> bool,
    stop: &dyn Fn() -> bool,
) -> State {
    let built = &map.as_built();
    let mut points = points(built);
    let files: HashSet<String> = kept
        .and_then(|f| fs::read_dir(f).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.file_name().to_string_lossy().to_lowercase())
        .collect();
    for p in &mut points {
        let name = file_name(p.at);
        p.made = [".vtf", ".hdr.vtf"]
            .iter()
            .any(|e| files.contains(&format!("{name}{e}")));
    }
    let made: Option<Made> = kept
        .and_then(|f| fs::read(f.join(LIST)).ok())
        .and_then(|d| serde_json::from_slice(&d).ok());
    let have: Vec<Vec3> = points.iter().map(|p| p.at).collect();
    let spots = spots::find(map, &have, see_through, stop);
    State {
        missing: spots.at,
        open: spots.open,
        shiny: is_shiny(&scene::build(built), content),
        changed: made.is_some_and(|m| m.print != print(built)),
        hdr: files.iter().any(|f| f.ends_with(".hdr.vtf")),
        plain: files
            .iter()
            .any(|f| f.ends_with(".vtf") && !f.ends_with(".hdr.vtf")),
        points,
    }
}

/// Keeps the pictures the game put in `built`.
pub fn keep(built: &Path, map: &Document, kept: &Path) -> Result<usize, String> {
    let data = fs::read(built).map_err(|e| format!("The finished map could not be read. {e}"))?;
    let last = |n: &str| n.rsplit('/').next().unwrap_or_default().to_string();
    let all = inside::take(&data, |n| {
        n.starts_with("materials/maps/") && is_picture(&last(n))
    })?;
    let write = |e| format!("The reflections could not be kept. {e}");
    if kept.exists() {
        fs::remove_dir_all(kept).map_err(write)?;
    }
    fs::create_dir_all(kept).map_err(write)?;
    for (name, data) in &all {
        fs::write(kept.join(last(name)), data).map_err(write)?;
    }
    let made = Made {
        print: print(&map.as_built()),
    };
    let made = serde_json::to_vec(&made).unwrap_or_default();
    fs::write(kept.join(LIST), made).map_err(write)?;
    Ok(all.len())
}

/// Puts the pictures we have in a map that was just built. Places that are gone or moved are left
/// out: the compiler made no place for them.
pub fn put(built: &Path, kept: &Path) -> Result<usize, String> {
    if !kept.join(LIST).is_file() {
        return Ok(0);
    }
    let read = |e| format!("The finished map could not be read. {e}");
    let map = fs::read(built).map_err(read)?;
    let mut new = Vec::new();
    for (name, _) in inside::take(&map, |n| n.starts_with("materials/maps/"))? {
        let file = name.rsplit('/').next().unwrap_or_default();
        if let Some(data) = is_picture(file)
            .then(|| fs::read(kept.join(file)).ok())
            .flatten()
        {
            new.push((name, data));
        }
    }
    if !new.is_empty() {
        let map = inside::change(&map, &HashSet::new(), &new)?;
        fs::write(built, map).map_err(|e| format!("The reflections could not be put in. {e}"))?;
    }
    Ok(new.len())
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Start,
    Pictures,
    Put,
}

pub struct Settings<'a> {
    pub gmod: &'a Path,
    /// What the game calls the map. It has to be in the game's maps folder.
    pub name: &'a str,
    /// For games with HDR on, and for those with it off.
    pub hdr: bool,
    pub plain: bool,
    /// Close the game when it is done. Only when it was not open before.
    pub close: bool,
    pub points: usize,
}

const READY: &str = "brushwork_ready.txt";
const CLOSED: &str = "Garry's Mod was closed before it was done.";
/// With many addons the game needs minutes to start.
const LOADING: Duration = Duration::from_secs(6 * 60);

/// What the game says about itself once the player is in the map.
#[derive(Debug, Clone, PartialEq)]
struct Ready {
    map: String,
    hdr: String,
    shiny: String,
}

fn ready(text: &str) -> Option<Ready> {
    let mut w = text.split_whitespace().map(str::to_string);
    let (map, hdr, shiny) = (w.next()?, w.next()?, w.next()?);
    Some(Ready { map, hdr, shiny })
}

struct Play<'a> {
    s: &'a Settings<'a>,
    stop: &'a AtomicBool,
    /// How the game was set, until it is set like that again.
    before: Option<Ready>,
    now: Option<Ready>,
    /// What it was told to be set to: `mat_hdr_level` and `mat_specular`. It counts from the
    /// moment it is said, because the game may never get to answer.
    told: Option<(String, String)>,
}

/// Lets the game take the pictures and put them in its copy of the map. Says whether the game is
/// still open.
pub fn take(s: &Settings, stop: &AtomicBool, progress: &dyn Fn(Step, u8)) -> Result<bool, String> {
    let ours = !game::is_running();
    // The game makes these on the way, and leaves them behind with nothing in them.
    let left: Vec<PathBuf> = ["materials", "materialsrc"]
        .iter()
        .flat_map(|top| {
            let top = s.gmod.join("garrysmod").join(top);
            [top.join("maps").join(s.name), top.join("maps"), top]
        })
        .filter(|f| !f.exists())
        .collect();
    let mut p = Play {
        s,
        stop,
        before: None,
        now: None,
        told: None,
    };
    let done = p.pictures(progress);
    let _ = fs::remove_file(p.file());
    let close = ours && (s.close || done.is_err());
    p.back(close);
    for f in left {
        // This only takes away empty folders.
        let _ = fs::remove_dir(f);
    }
    done.map(|()| !close)
}

impl Play<'_> {
    fn file(&self) -> PathBuf {
        self.s.gmod.join("garrysmod/data").join(READY)
    }

    fn map(&self) -> PathBuf {
        let maps = self.s.gmod.join("garrysmod/maps");
        maps.join(format!("{}.bsp", self.s.name))
    }

    fn pictures(&mut self, progress: &dyn Fn(Step, u8)) -> Result<(), String> {
        progress(Step::Start, 0);
        self.load("")?;
        let now = self.now.clone().ok_or("The game said nothing.")?;
        self.before = Some(now.clone());
        // What it is set to now comes first, because that saves loading the map again.
        let high = |r: &Ready| r.hdr == "2";
        let mut kinds: Vec<bool> = Vec::new();
        kinds.extend(self.s.hdr.then_some(true));
        kinds.extend(self.s.plain.then_some(false));
        kinds.sort_by_key(|k| *k != high(&now));
        let all = kinds.len().max(1);
        for (i, hdr) in kinds.into_iter().enumerate() {
            progress(Step::Pictures, (i * 10 / all) as u8);
            let now = self.now.clone().ok_or("The game said nothing.")?;
            if hdr != high(&now) || now.shiny == "0" {
                let level = if hdr { "2" } else { "0" };
                self.told = Some((level.into(), "1".into()));
                self.load(&format!("mat_hdr_level {level}; mat_specular 1; "))?;
            }
            self.shoot()?;
            progress(Step::Pictures, ((i + 1) * 10 / all) as u8);
        }
        progress(Step::Put, 0);
        Ok(())
    }

    fn check(&self) -> Result<(), String> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(STOPPED.into());
        }
        Ok(())
    }

    /// Loads the map and waits until the player is in it. `first` are commands to do before that.
    fn load(&mut self, first: &str) -> Result<(), String> {
        let _ = fs::remove_file(self.file());
        if game::is_running() && !game::is_open() {
            // Somebody just started it, maybe with an older build of this map.
            if let Err(e) = self.wait_for_map(None) {
                // It was not starting but closing. Then it starts again below.
                if e == STOPPED || game::is_running() {
                    return Err(e);
                }
            }
        }
        if game::is_open() {
            // The next map starts without it, so an answer can't come from this one.
            let _ = game::tell("lua_run BRUSHWORK = true", false);
            game::tell(&format!("{first}map {}", self.s.name), true)?;
        } else {
            game::play(self.s.name)?;
        }
        self.wait_for_map(Some(self.s.name))
    }

    /// Waits until the player is in this map, or in any.
    fn wait_for_map(&mut self, name: Option<&str>) -> Result<(), String> {
        let ask = format!("lua_run if not BRUSHWORK and IsValid(Entity(1)) and Entity(1):IsPlayer() then Entity(1):SendLua([[if IsValid(LocalPlayer()) then file.Write(\"{READY}\", game.GetMap() .. \" \" .. GetConVar(\"mat_hdr_level\"):GetString() .. \" \" .. GetConVar(\"mat_specular\"):GetString()) end]]) end");
        let until = Instant::now() + LOADING;
        let mut seen = game::is_running();
        let mut gone = 0;
        while Instant::now() < until {
            self.check()?;
            thread::sleep(Duration::from_millis(500));
            if !game::is_open() {
                // It may be there without a window for a while.
                let runs = game::is_running();
                seen |= runs;
                gone = if runs { 0 } else { gone + 1 };
                if seen && gone > 4 {
                    return Err(CLOSED.into());
                }
                continue;
            }
            (seen, gone) = (true, 0);
            // While it loads it may not answer. Then there is a next time.
            let _ = game::tell(&ask, false);
            thread::sleep(Duration::from_millis(300));
            let said = fs::read_to_string(self.file()).ok();
            if let Some(r) = said.as_deref().and_then(ready) {
                let _ = fs::remove_file(self.file());
                if name.is_none_or(|n| r.map.eq_ignore_ascii_case(n)) {
                    self.now = Some(r);
                    return Ok(());
                }
            }
        }
        Err("Garry's Mod did not finish loading the map.".into())
    }

    /// Takes the pictures, and waits until the map has them and is loaded again.
    fn shoot(&mut self) -> Result<(), String> {
        let stamp = || {
            let m = fs::metadata(self.map()).ok()?;
            Some((m.len(), m.modified().ok()?))
        };
        let before: Option<(u64, SystemTime)> = stamp();
        let _ = game::tell("lua_run BRUSHWORK = true", false);
        game::tell("buildcubemaps", true)?;
        let until = Instant::now() + Duration::from_secs(60 + 5 * self.s.points as u64);
        let mut last = before;
        loop {
            self.check()?;
            thread::sleep(Duration::from_millis(400));
            let now = stamp();
            // Twice the same, so it is not in the middle of writing.
            if now.is_some() && now != before && now == last {
                break;
            }
            last = now;
            if !game::is_open() {
                return Err(CLOSED.into());
            }
            if Instant::now() > until {
                return Err("Garry's Mod did not take the pictures. Make sure its window is not minimized, and try again.".into());
            }
        }
        self.wait_for_map(Some(self.s.name))
    }

    /// Sets the game as it was, and closes it or leaves it in the map.
    fn back(&mut self, close: bool) {
        let both = self.before.as_ref().zip(self.told.as_ref());
        let changed = both.filter(|(b, t)| (&b.hdr, &b.shiny) != (&t.0, &t.1));
        let old = self.before.as_ref().map(|b| b.hdr.clone());
        let mut say = changed.map_or(String::new(), |(b, _)| {
            format!("mat_hdr_level {}; mat_specular {}; ", b.hdr, b.shiny)
        });
        let was_changed = !say.is_empty();
        if close {
            say += "quit";
        } else if was_changed {
            say += &format!("map {}", self.s.name);
        }
        if !say.is_empty() && game::tell(&say, !close).is_ok() {
            return;
        }
        // Somebody closed it halfway, and then it keeps the setting it had at that moment.
        if let Some(old) = old.filter(|_| was_changed && !game::is_open()) {
            thread::sleep(Duration::from_secs(3));
            let file = self.s.gmod.join("garrysmod/cfg/config.cfg");
            if let Some(text) = fs::read(&file).ok().and_then(|t| with_level(&t, &old)) {
                let _ = fs::write(file, text);
            }
        }
    }
}

/// The game's settings with another `mat_hdr_level`. Nothing when that changes nothing. The game
/// leaves out what is as it comes, so the line may be missing.
fn with_level(settings: &[u8], level: &str) -> Option<Vec<u8>> {
    const KEY: &[u8] = b"mat_hdr_level \"";
    let Some(at) = settings.windows(KEY.len()).position(|w| w == KEY) else {
        let end: &[u8] = if settings.ends_with(b"\n") || settings.is_empty() {
            b""
        } else {
            b"\n"
        };
        return Some([settings, end, KEY, level.as_bytes(), b"\"\n"].concat());
    };
    let at = at + KEY.len();
    let end = at + settings[at..].iter().position(|b| *b == b'"')?;
    let new = [&settings[..at], level.as_bytes(), &settings[end..]].concat();
    (new != settings).then_some(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_those_of_the_compiler() {
        assert_eq!(file_name([0.0, 1256.0, 72.0]), "c0_1256_72");
        assert_eq!(file_name([-12.7, 3.9, -0.5]), "c-12_3_0");
        assert!(is_picture("c-12_3_0.vtf") && is_picture("c0_0_72.hdr.vtf"));
        for no in ["cubemapdefault.vtf", "c1_2.vtf", "c1_2_3.vmt", "c1_2_x.vtf"] {
            assert!(!is_picture(no), "{no}");
        }
    }

    #[test]
    fn only_the_light_setting_changes() {
        let cfg = b"a \"1\"\r\nmat_hdr_level \"2\"\r\nb \"2\"\r\n";
        let new = with_level(cfg, "0").unwrap();
        assert_eq!(new, b"a \"1\"\r\nmat_hdr_level \"0\"\r\nb \"2\"\r\n");
        assert_eq!(with_level(&new, "0"), None);
        // The game leaves it out when it is as it comes.
        let added = with_level(b"a \"1\"\n", "0").unwrap();
        assert_eq!(added, b"a \"1\"\nmat_hdr_level \"0\"\n");
    }

    #[test]
    fn the_games_answer_is_read() {
        let r = ready("gm_a 0 1").unwrap();
        assert_eq!((&*r.map, &*r.hdr, &*r.shiny), ("gm_a", "0", "1"));
        assert_eq!(ready("gm_a 0"), None);
    }
}

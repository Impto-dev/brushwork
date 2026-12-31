//! Remembers which maps are on the Workshop, so the next upload changes the same page.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Shared {
    pub number: String,
    pub title: String,
    pub tags: Vec<String>,
    /// Groups of files that went along.
    pub with: Vec<String>,
    /// Groups that stayed out.
    #[serde(default)]
    pub left: Vec<String>,
    /// Seconds since 1970. Nothing when the page was made but the upload failed.
    pub when: Option<u64>,
    /// What was in it, to say what is new.
    pub files: BTreeMap<String, u64>,
}

type List = BTreeMap<String, Shared>;

fn all(list: &Path) -> List {
    let data = fs::read(list).ok();
    data.and_then(|d| serde_json::from_slice(&d).ok())
        .unwrap_or_default()
}

fn name(map: &Path) -> String {
    map.to_string_lossy().to_lowercase().replace('\\', "/")
}

pub fn get(list: &Path, map: &Path) -> Option<Shared> {
    all(list).remove(&name(map))
}

/// Losing this would make the next upload a second page, so it says when it fails.
pub fn set(list: &Path, map: &Path, shared: &Shared) -> Result<(), String> {
    let mut l = all(list);
    l.insert(name(map), shared.clone());
    let data = serde_json::to_vec_pretty(&l).map_err(|e| e.to_string())?;
    let part = list.with_extension("part");
    fs::create_dir_all(list.parent().unwrap_or(list))
        .and_then(|()| fs::write(&part, data))
        .and_then(|()| fs::rename(&part, list))
        .map_err(|e| format!("Brushwork could not remember this upload. {e}"))
}

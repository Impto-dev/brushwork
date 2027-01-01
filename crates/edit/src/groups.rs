//! Hiding things, and the groups Hammer calls visgroups. A group is a name in the map's own list,
//! and everything in the map says itself which groups it is in.

use crate::{Edit, GONE};
use scene::groups_of;
use serde::Serialize;
use vmf::{Block, Document, Node};

/// Easy to tell apart on a dark panel.
const COLORS: [&str; 8] = [
    "111 168 240",
    "127 208 143",
    "224 176 80",
    "201 138 224",
    "233 138 124",
    "110 205 205",
    "240 160 190",
    "180 190 110",
];

const NO_GROUP: &str = "That group is not in the map any more.";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    pub id: u32,
    pub name: String,
    /// Red, green and blue, as the map file has it.
    pub color: String,
    /// The group this one is in.
    pub parent: Option<u32>,
}

fn id(b: &Block) -> Option<u32> {
    b.get("visgroupid")?.trim().parse().ok()
}

/// Every group in the map. Each comes after the one it is in.
pub fn groups(map: &Document) -> Vec<Group> {
    fn read(b: &Block, parent: Option<u32>, out: &mut Vec<Group>) {
        for g in b.blocks("visgroup") {
            let Some(id) = id(g) else { continue };
            out.push(Group {
                id,
                name: g.get("name").unwrap_or_default(),
                color: g.get("color").unwrap_or_default(),
                parent,
            });
            read(g, Some(id), out);
        }
    }
    let mut out = Vec::new();
    map.blocks("visgroups")
        .for_each(|b| read(b, None, &mut out));
    out
}

/// Does something with a group in the list, or says it is not there.
fn change<T>(b: &mut Block, group: u32, how: &mut dyn FnMut(&mut Block) -> T) -> Option<T> {
    for g in b.blocks_mut("visgroup") {
        if id(g) == Some(group) {
            return Some(how(g));
        }
        if let Some(done) = change(g, group, how) {
            return Some(done);
        }
    }
    None
}

/// Takes a group out of the list, with everything inside it.
fn take(b: &mut Block, group: u32) -> Option<(Block, Option<u32>)> {
    let parent = id(b);
    let at = b.children.iter().position(|n| {
        matches!(n, Node::Block(g) if g.name().eq_ignore_ascii_case("visgroup") && id(g) == Some(group))
    });
    if let Some(at) = at {
        return match b.children.remove(at) {
            Node::Block(g) => Some(((*g).clone(), parent)),
            Node::Pair { .. } => None,
        };
    }
    b.blocks_mut("visgroup").find_map(|g| take(g, group))
}

/// Says which groups a brush or entity is in.
pub fn set(b: &mut Block, groups: &[u32]) {
    let mut groups = groups.to_vec();
    groups.sort_unstable();
    groups.dedup();
    let mut now = groups_of(b);
    now.sort_unstable();
    if now == groups {
        return;
    }
    let e = b.editor_mut();
    e.remove("visgroupid");
    let shown = e.get("visgroupshown").is_some();
    groups
        .iter()
        .for_each(|g| e.add("visgroupid", &g.to_string()));
    if !shown {
        e.set("visgroupshown", "1");
    }
}

/// Parts of a brush stay in its groups, and stay hidden when it was.
pub fn inherit(part: &mut Block, old: &Block) {
    let Some(from) = old.blocks("editor").next() else {
        return;
    };
    if part.blocks("editor").next().is_none() {
        let mut copy = from.clone();
        copy.renew();
        part.push(copy);
    }
}

impl Edit {
    /// What a click on this would pick: a brush of an entity stands for all of it.
    fn whole(&self, key: u32) -> u32 {
        let owner = self.out.map.owner(key).and_then(|k| self.out.map.find(k));
        match owner {
            Some(b) if b.name().eq_ignore_ascii_case("entity") => b.key(),
            _ => key,
        }
    }

    pub(crate) fn groups_with_owner(&self, key: u32) -> Vec<u32> {
        let both = [Some(key), Some(self.whole(key))];
        let all = both
            .into_iter()
            .flatten()
            .filter_map(|k| self.out.map.find(k));
        all.flat_map(groups_of).collect()
    }

    pub(crate) fn hide(&mut self, keys: &[u32], hide: bool) -> Result<(), String> {
        for key in keys {
            let key = self.whole(*key);
            let map = &mut self.out.map;
            let changed = if hide { map.hide(key) } else { map.show(key) };
            if changed.ok_or(GONE)? {
                self.out.changed.insert(key);
            }
        }
        Ok(())
    }

    fn has_group(&self, group: u32) -> Result<(), String> {
        let all = groups(&self.out.map);
        all.iter()
            .any(|g| g.id == group)
            .then_some(())
            .ok_or(NO_GROUP.into())
    }

    pub(crate) fn add_group(
        &mut self,
        name: &str,
        keys: &[u32],
        parent: Option<u32>,
    ) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Give the group a name.".into());
        }
        let all = groups(&self.out.map);
        // Things may still be in a group that is not in the list. A new one must not get them.
        let used = scene::build(&self.out.map).items;
        let used = used.iter().flat_map(|i| i.groups.iter().copied());
        let last = all.iter().map(|g| g.id).chain(used).max().unwrap_or(0);
        let new = last
            .checked_add(1)
            .ok_or("This map has no numbers left for groups.")?;
        let mut depth = 1;
        let mut up = parent;
        while let Some(p) = up {
            let above = all.iter().find(|g| g.id == p).ok_or(NO_GROUP)?;
            depth += 1;
            up = above.parent;
        }
        let mut g = Block::new("visgroup", depth, self.line);
        g.set("name", name);
        g.set("visgroupid", &new.to_string());
        let free = COLORS.iter().find(|c| all.iter().all(|g| g.color != **c));
        g.set("color", free.unwrap_or(&COLORS[all.len() % COLORS.len()]));
        self.place(g, parent)?;
        self.put_in_group(keys, Some(new), true)
    }

    /// Puts a group in the list.
    fn place(&mut self, g: Block, parent: Option<u32>) -> Result<(), String> {
        let list = self.out.map.section_mut("visgroups");
        let mut g = Some(g);
        match parent {
            None => list.push(g.take().expect("it was just put there")),
            Some(p) => change(list, p, &mut |b| {
                b.children.extend(g.take().map(|g| Node::Block(g.into())))
            })
            .ok_or(NO_GROUP)?,
        }
        Ok(())
    }

    pub(crate) fn put_in_group(
        &mut self,
        keys: &[u32],
        group: Option<u32>,
        also: bool,
    ) -> Result<(), String> {
        if let Some(g) = group {
            self.has_group(g)?;
        }
        for key in keys {
            let key = self.whole(*key);
            let b = self.out.map.find_mut(key).ok_or(GONE)?;
            let mut all = if also { groups_of(b) } else { Vec::new() };
            all.extend(group);
            set(b, &all);
            self.out.changed.insert(key);
        }
        Ok(())
    }

    pub(crate) fn change_group(
        &mut self,
        group: u32,
        name: Option<&str>,
        color: Option<&str>,
    ) -> Result<(), String> {
        self.has_group(group)?;
        if name.is_some_and(|n| n.trim().is_empty()) {
            return Err("Give the group a name.".into());
        }
        if let Some(c) = color {
            let parts: Vec<_> = c.split(' ').map(str::parse::<u8>).collect();
            if parts.len() != 3 || parts.iter().any(Result::is_err) {
                return Err("That is not a colour.".into());
            }
        }
        let list = self.out.map.section_mut("visgroups");
        change(list, group, &mut |g| {
            if let Some(n) = name {
                g.set("name", n.trim());
            }
            if let Some(c) = color {
                g.set("color", c);
            }
        })
        .ok_or(NO_GROUP.into())
    }

    pub(crate) fn move_group(&mut self, group: u32, parent: Option<u32>) -> Result<(), String> {
        self.has_group(group)?;
        let all = groups(&self.out.map);
        let mut up = parent;
        while let Some(p) = up {
            if p == group {
                return Err("A group can't go inside itself.".into());
            }
            up = all.iter().find(|g| g.id == p).ok_or(NO_GROUP)?.parent;
        }
        let list = self.out.map.section_mut("visgroups");
        let (g, _) = take(list, group).ok_or(NO_GROUP)?;
        self.place(g, parent)
    }

    pub(crate) fn remove_group(&mut self, group: u32) -> Result<(), String> {
        self.has_group(group)?;
        let list = self.out.map.section_mut("visgroups");
        let (g, parent) = take(list, group).ok_or(NO_GROUP)?;
        // Groups inside it move up.
        for n in g.children {
            match n {
                Node::Block(b) if b.name().eq_ignore_ascii_case("visgroup") => {
                    self.place((*b).clone(), parent)?;
                }
                _ => {}
            }
        }
        let items = scene::build(&self.out.map).items;
        for i in items.iter().filter(|i| i.groups.contains(&group)) {
            let b = self.out.map.find_mut(i.key).ok_or(GONE)?;
            let left: Vec<u32> = i.groups.iter().copied().filter(|g| *g != group).collect();
            set(b, &left);
            self.out.changed.insert(i.key);
        }
        Ok(())
    }
}

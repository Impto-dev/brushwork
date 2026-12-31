//! Entity definitions (FGD): what kinds of entity there are and which settings each one has.

use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Key {
    pub name: String,
    /// `string`, `integer`, `choices`, `flags`, `color255`, `studio` and so on.
    pub kind: String,
    pub label: String,
    pub default: String,
    pub about: String,
    /// Value and name. For flags the value is a number to add up.
    pub choices: Vec<(String, String)>,
}

/// Something a class can be told to do, or something it tells others.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Signal {
    pub name: String,
    /// What goes along with it: `void` for nothing, or `float`, `string` and so on.
    pub kind: String,
    pub about: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Class {
    pub name: String,
    /// Made from brushes instead of being a point.
    pub solid: bool,
    pub about: String,
    pub keys: Vec<Key>,
    /// What it can be told to do.
    pub inputs: Vec<Signal>,
    /// What it tells others.
    pub outputs: Vec<Signal>,
    #[serde(skip)]
    base: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum Word {
    Text(String),
    Quoted(String),
    Mark(char),
}

/// Every kind of entity in the game's own definition files, sorted by name.
pub fn load(gmod: &Path) -> Vec<Class> {
    let mut found = HashMap::new();
    read(&gmod.join("bin"), "garrysmod.fgd", &mut found, 0);
    let mut out: Vec<Class> = found
        .iter()
        .filter(|((shown, _), _)| *shown)
        .map(|(_, c)| {
            let mut whole = Class {
                name: c.name.clone(),
                solid: c.solid,
                about: c.about.clone(),
                ..Default::default()
            };
            gather(&found, c, &mut whole, 0);
            whole
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// By whether you can place it, and name. The game has both a base class `Light` and an entity
/// `light`, so the name alone is not enough.
type Found = HashMap<(bool, String), Class>;

/// A class has its own settings and those of the classes it is based on. Its own win.
fn gather(found: &Found, class: &Class, whole: &mut Class, depth: usize) {
    if depth > 32 {
        return;
    }
    for k in &class.keys {
        if !whole.keys.iter().any(|have| have.name == k.name) {
            whole.keys.push(k.clone());
        }
    }
    for (from, to) in [
        (&class.inputs, &mut whole.inputs),
        (&class.outputs, &mut whole.outputs),
    ] {
        for s in from {
            if !to.iter().any(|h| h.name.eq_ignore_ascii_case(&s.name)) {
                to.push(s.clone());
            }
        }
    }
    for base in &class.base {
        let named = |shown| found.get(&(shown, base.clone()));
        if let Some(base) = named(false).or_else(|| named(true)) {
            gather(found, base, whole, depth + 1);
        }
    }
}

fn read(folder: &Path, name: &str, found: &mut Found, depth: usize) {
    let Ok(data) = fs::read(folder.join(name)) else {
        return;
    };
    let words = words(&String::from_utf8_lossy(&data));
    let mut r = Reader {
        words: &words,
        at: 0,
    };
    while let Some(w) = r.next() {
        let Word::Text(w) = w else {
            continue;
        };
        if w.eq_ignore_ascii_case("@include") && depth < 8 {
            if let Some(Word::Quoted(file)) = r.next() {
                read(folder, &file, found, depth + 1);
            }
        } else if w.to_lowercase().ends_with("class") && w.starts_with('@') {
            let kind = w.to_lowercase();
            if let Some(mut c) = r.class() {
                c.solid = kind == "@solidclass";
                found.insert((kind != "@baseclass", c.name.to_lowercase()), c);
            }
        }
    }
}

fn words(text: &str) -> Vec<Word> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c.is_whitespace() || c == '\u{feff}' {
            rest = &rest[c.len_utf8()..];
        } else if rest.starts_with("//") {
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
        } else if c == '"' {
            let end = rest[1..].find('"').map_or(rest.len(), |n| n + 1);
            out.push(Word::Quoted(rest[1..end].to_string()));
            rest = &rest[(end + 1).min(rest.len())..];
        } else if "()[]=:+,".contains(c) {
            out.push(Word::Mark(c));
            rest = &rest[1..];
        } else {
            let end = rest.find(|c: char| c.is_whitespace() || "()[]=:+,\"".contains(c));
            let (word, after) = rest.split_at(end.unwrap_or(rest.len()));
            out.push(Word::Text(word.to_string()));
            rest = after;
        }
    }
    out
}

/// Which list of a class something belongs in.
enum List {
    Keys,
    Inputs,
    Outputs,
}

impl Key {
    /// Inputs and outputs have their text where a setting has its label.
    fn signal(self) -> Signal {
        let about = if self.label == self.name {
            String::new()
        } else {
            self.label
        };
        Signal {
            name: self.name,
            kind: self.kind,
            about,
        }
    }
}

struct Reader<'a> {
    words: &'a [Word],
    at: usize,
}

impl Reader<'_> {
    fn next(&mut self) -> Option<Word> {
        self.at += 1;
        self.words.get(self.at - 1).cloned()
    }

    fn is(&self, mark: char) -> bool {
        self.words.get(self.at) == Some(&Word::Mark(mark))
    }

    fn skip(&mut self, mark: char) -> bool {
        let is = self.is(mark);
        self.at += usize::from(is);
        is
    }

    /// Text, or several texts joined with `+`. Nothing when a value was left out.
    fn value(&mut self) -> String {
        let mut out = String::new();
        loop {
            match self.words.get(self.at) {
                Some(Word::Text(t) | Word::Quoted(t)) => out += t,
                _ => return out,
            }
            self.at += 1;
            if !self.skip('+') {
                return out;
            }
        }
    }

    fn class(&mut self) -> Option<Class> {
        let mut c = Class::default();
        // base(A, B) studio("x") size(...) come before the name.
        while !self.skip('=') {
            let Word::Text(what) = self.next()? else {
                continue;
            };
            if self.skip('(') {
                while !self.skip(')') {
                    if let Word::Text(t) = self.next()? {
                        if what.eq_ignore_ascii_case("base") {
                            c.base.push(t.to_lowercase());
                        }
                    }
                }
            }
        }
        c.name = self.value();
        if self.skip(':') {
            c.about = self.value();
        }
        if self.skip('[') {
            while !self.skip(']') {
                match self.key() {
                    Some((k, list)) if !k.name.is_empty() => match list {
                        List::Keys => c.keys.push(k),
                        List::Inputs => c.inputs.push(k.signal()),
                        List::Outputs => c.outputs.push(k.signal()),
                    },
                    Some(_) => {}
                    None => self.at += 1,
                }
                if self.at >= self.words.len() {
                    break;
                }
            }
        }
        Some(c)
    }

    /// `speed(integer) : "Speed" : 100 : "How fast" = [ choices ]`.
    /// Inputs and outputs look the same with a word in front.
    fn key(&mut self) -> Option<(Key, List)> {
        let Word::Text(mut name) = self.words.get(self.at)?.clone() else {
            return None;
        };
        self.at += 1;
        let list = match name.to_lowercase().as_str() {
            "input" if !self.is('(') => List::Inputs,
            "output" if !self.is('(') => List::Outputs,
            _ => List::Keys,
        };
        name = match list {
            List::Keys => name.to_lowercase(),
            _ => match self.next()? {
                Word::Text(t) => t,
                _ => String::new(),
            },
        };
        let mut k = Key {
            name,
            ..Default::default()
        };
        if self.skip('(') {
            k.kind = self.value().to_lowercase();
            self.skip(')');
        }
        while let Some(Word::Text(t)) = self.words.get(self.at) {
            if !matches!(t.to_lowercase().as_str(), "readonly" | "report") {
                break;
            }
            self.at += 1;
        }
        for part in [&mut k.label, &mut k.default, &mut k.about] {
            if !self.skip(':') {
                break;
            }
            *part = self.value();
        }
        if self.skip('=') && self.skip('[') {
            let mut on = 0u32;
            while !self.skip(']') {
                let before = self.at;
                let value = self.value();
                let label = if self.skip(':') {
                    self.value()
                } else {
                    String::new()
                };
                if self.skip(':') && self.value() == "1" {
                    on |= value.parse().unwrap_or(0);
                }
                if self.at == before {
                    self.next()?;
                    continue;
                }
                // `"" : "None"` is a choice too.
                k.choices.push((value, label));
            }
            if k.kind == "flags" {
                k.default = on.to_string();
            }
        }
        if k.label.is_empty() {
            k.label.clone_from(&k.name);
        }
        Some((k, list))
    }
}

//! Reads and writes VMF map files.
//!
//! The one rule here: a map that was not edited is written back byte for byte.
//! Every token keeps its original bytes and the space or comments before it,
//! so unknown sections, odd formatting and non-UTF-8 names all survive.
//!
//! Copies of a document share the blocks that are the same, so keeping one for every
//! undo step costs almost nothing.

use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// Blocks nested deeper than this are refused, so a broken file cannot overflow the stack.
const MAX_DEPTH: usize = 128;

/// A word from the file: the bytes before it (spaces, comments) and the word as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    before: Vec<u8>,
    raw: Vec<u8>,
}

impl Token {
    /// The word without its quotes.
    pub fn bytes(&self) -> &[u8] {
        match self.raw.as_slice() {
            [b'"', inner @ .., b'"'] => inner,
            other => other,
        }
    }

    /// The word as text. Bytes that are not UTF-8 are shown as a replacement mark.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(self.bytes()).into_owned()
    }

    fn new(before: String, text: &str, quoted: bool) -> Token {
        let raw = if quoted {
            format!("\"{}\"", clean(text))
        } else {
            text.into()
        };
        Token {
            before: before.into(),
            raw: raw.into(),
        }
    }

    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.before);
        out.extend_from_slice(&self.raw);
    }
}

/// The format has no way to write a quote or a line break inside a value.
fn clean(text: &str) -> String {
    text.replace('"', "'").replace(['\r', '\n', '\0'], " ")
}

#[derive(Debug, Clone)]
pub enum Node {
    /// `"key" "value"`
    Pair { key: Token, value: Token },
    /// `name { ... }`
    Block(Arc<Block>),
}

#[derive(Debug, Clone)]
pub struct Block {
    /// Tells blocks apart while the map is open. It is never written to the file.
    key: u32,
    name: Token,
    open: Token,
    pub children: Vec<Node>,
    close: Token,
}

fn next_key() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Block {
    /// An empty block, laid out the way Hammer does. `depth` is how many blocks it sits in.
    pub fn new(name: &str, depth: usize, line: &str) -> Block {
        let before = format!("{line}{}", "\t".repeat(depth));
        Block {
            key: next_key(),
            name: Token::new(before.clone(), name, false),
            open: Token::new(before.clone(), "{", false),
            children: Vec::new(),
            close: Token::new(before, "}", false),
        }
    }

    pub fn key(&self) -> u32 {
        self.key
    }

    /// Gives this block and everything in it new keys. Needed after making a copy.
    pub fn renew(&mut self) {
        self.key = next_key();
        for n in &mut self.children {
            if let Node::Block(b) = n {
                Arc::make_mut(b).renew();
            }
        }
    }

    /// The line break and tabs in front of things inside this block.
    fn indent(&self) -> String {
        let close = String::from_utf8_lossy(&self.close.before);
        let at = close.rfind('\n').map_or(0, |n| n + 1);
        let start = if close[..at].ends_with("\r\n") {
            at - 2
        } else {
            at.saturating_sub(1)
        };
        let line = if at == 0 { "\n" } else { &close[start..] };
        let line = if line.trim().is_empty() { line } else { "\n" };
        format!("{line}\t")
    }

    /// Changes a value, or adds it after the other values. Everything else stays as written.
    pub fn set(&mut self, key: &str, value: &str) {
        let same = |k: &Token| k.bytes().eq_ignore_ascii_case(key.as_bytes());
        for n in &mut self.children {
            if let Node::Pair { key: k, value: v } = n {
                if same(k) {
                    if v.bytes() != clean(value).as_bytes() {
                        *v = Token {
                            before: v.before.clone(),
                            ..Token::new(String::new(), value, true)
                        };
                    }
                    return;
                }
            }
        }
        let pair = Node::Pair {
            key: Token::new(self.indent(), key, true),
            value: Token::new(" ".into(), value, true),
        };
        let at = self
            .children
            .iter()
            .rposition(|n| matches!(n, Node::Pair { .. }));
        self.children.insert(at.map_or(0, |n| n + 1), pair);
    }

    /// Adds a value at the end, even when there is one with that name. Links often have the same name.
    pub fn add(&mut self, key: &str, value: &str) {
        self.children.push(Node::Pair {
            key: Token::new(self.indent(), key, true),
            value: Token::new(" ".into(), value, true),
        });
    }

    pub fn remove(&mut self, key: &str) {
        self.children.retain(|n| match n {
            Node::Pair { key: k, .. } => !k.bytes().eq_ignore_ascii_case(key.as_bytes()),
            Node::Block(_) => true,
        });
    }

    pub fn push(&mut self, block: Block) {
        self.children.push(Node::Block(Arc::new(block)));
    }

    /// The blocks with this name, ready to change.
    pub fn blocks_mut<'a>(&'a mut self, name: &'a str) -> impl Iterator<Item = &'a mut Block> {
        self.children.iter_mut().filter_map(move |n| match n {
            Node::Block(b) if b.name.bytes().eq_ignore_ascii_case(name.as_bytes()) => {
                Some(Arc::make_mut(b))
            }
            _ => None,
        })
    }

    pub fn name(&self) -> String {
        self.name.text()
    }

    /// The first value stored under `key`. Source ignores upper and lower case in keys.
    pub fn get(&self, key: &str) -> Option<String> {
        self.children.iter().find_map(|n| match n {
            Node::Pair { key: k, value } if k.bytes().eq_ignore_ascii_case(key.as_bytes()) => {
                Some(value.text())
            }
            _ => None,
        })
    }

    /// Every `"key" "value"` directly inside this block.
    pub fn pairs(&self) -> impl Iterator<Item = (String, String)> + '_ {
        self.children.iter().filter_map(|n| match n {
            Node::Pair { key, value } => Some((key.text(), value.text())),
            Node::Block(_) => None,
        })
    }

    pub fn blocks<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Block> {
        blocks_named(&self.children, name)
    }
}

/// A whole map file.
#[derive(Debug, Clone)]
pub struct Document {
    pub nodes: Vec<Node>,
    /// Whatever follows the last block, usually a line break.
    tail: Vec<u8>,
}

/// What a map contains, for the status bar and for checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    pub brushes: usize,
    pub entities: usize,
}

impl Document {
    pub fn parse(data: &[u8]) -> Result<Document, ParseError> {
        let mut reader = Reader { data, at: 0 };
        let (nodes, end) = reader.nodes(0)?;
        match end {
            End::File(tail) => Ok(Document { nodes, tail }),
            End::Close(_) => Err(reader.error("there is a } with no matching {")),
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        write_nodes(&self.nodes, &mut out);
        out.extend_from_slice(&self.tail);
        out
    }

    pub fn blocks<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Block> {
        blocks_named(&self.nodes, name)
    }

    /// The line break this file uses.
    pub fn line(&self) -> &'static str {
        let first = self.nodes.iter().find_map(|n| match n {
            Node::Block(b) => Some(&b.open.before),
            Node::Pair { .. } => None,
        });
        if first.is_some_and(|b| b.contains(&b'\r')) {
            "\r\n"
        } else {
            "\n"
        }
    }

    /// Where a block is: its place in each list on the way down.
    fn path(&self, key: u32) -> Option<Vec<usize>> {
        fn find(nodes: &[Node], key: u32, path: &mut Vec<usize>) -> bool {
            nodes.iter().enumerate().any(|(i, n)| {
                let Node::Block(b) = n else {
                    return false;
                };
                path.push(i);
                // Only these can hold brushes and entities.
                let look = ["world", "entity", "hidden"];
                let found = b.key == key
                    || look
                        .iter()
                        .any(|n| b.name.bytes().eq_ignore_ascii_case(n.as_bytes()))
                        && find(&b.children, key, path);
                if !found {
                    path.pop();
                }
                found
            })
        }
        let mut path = Vec::new();
        find(&self.nodes, key, &mut path).then_some(path)
    }

    fn list(&mut self, path: &[usize]) -> &mut Vec<Node> {
        path.iter()
            .fold(&mut self.nodes, |list, i| match &mut list[*i] {
                Node::Block(b) => &mut Arc::make_mut(b).children,
                Node::Pair { .. } => unreachable!("paths only go through blocks"),
            })
    }

    /// The brush or entity with this key.
    pub fn find(&self, key: u32) -> Option<&Block> {
        let path = self.path(key)?;
        let mut nodes = &self.nodes;
        let mut found = None;
        for i in path {
            let Node::Block(b) = &nodes[i] else {
                return None;
            };
            found = Some(&**b);
            nodes = &b.children;
        }
        found
    }

    pub fn find_mut(&mut self, key: u32) -> Option<&mut Block> {
        let path = self.path(key)?;
        let (last, above) = path.split_last()?;
        match &mut self.list(above)[*last] {
            Node::Block(b) => Some(Arc::make_mut(b)),
            Node::Pair { .. } => None,
        }
    }

    /// The entity or world block that holds this brush.
    pub fn owner(&self, key: u32) -> Option<u32> {
        let path = self.path(key)?;
        let mut nodes = &self.nodes;
        let mut owner = None;
        for i in &path[..path.len() - 1] {
            let Node::Block(b) = &nodes[*i] else {
                return None;
            };
            if !b.name.bytes().eq_ignore_ascii_case(b"hidden") {
                owner = Some(b.key);
            }
            nodes = &b.children;
        }
        owner
    }

    /// Puts these blocks where the old one was. An empty list deletes it.
    pub fn replace(&mut self, key: u32, with: Vec<Block>) -> Option<Arc<Block>> {
        let path = self.path(key)?;
        let (last, above) = path.split_last()?;
        let with = with.into_iter().map(|b| Node::Block(Arc::new(b)));
        let old = self.list(above).splice(*last..=*last, with).next();
        // An empty `hidden` block would be left over from its only brush.
        if let [up @ .., at] = above {
            let list = self.list(up);
            if matches!(&list[*at], Node::Block(b) if b.children.is_empty() && b.name() == "hidden")
            {
                list.remove(*at);
            }
        }
        match old {
            Some(Node::Block(b)) => Some(b),
            _ => None,
        }
    }

    /// Adds an entity after the last one, before the editor's own sections.
    pub fn add_entity(&mut self, entity: Block) {
        let last = self.nodes.iter().rposition(|n| match n {
            Node::Block(b) => ["world", "entity"].contains(&b.name().to_lowercase().as_str()),
            Node::Pair { .. } => false,
        });
        let at = last.map_or(self.nodes.len(), |n| n + 1);
        self.nodes.insert(at, Node::Block(Arc::new(entity)));
    }

    /// The largest `id` in the file. New things count on from here.
    pub fn last_id(&self) -> u32 {
        fn most(nodes: &[Node]) -> u32 {
            let each = nodes.iter().map(|n| match n {
                Node::Pair { key, value } if key.bytes().eq_ignore_ascii_case(b"id") => {
                    value.text().trim().parse().unwrap_or(0)
                }
                Node::Pair { .. } => 0,
                Node::Block(b) => most(&b.children),
            });
            each.max().unwrap_or(0)
        }
        most(&self.nodes)
    }

    pub fn counts(&self) -> Counts {
        // Hidden brushes and entities sit inside an extra `hidden` block.
        fn solids(b: &Block) -> usize {
            b.blocks("solid").count()
                + b.blocks("hidden")
                    .map(|h| h.blocks("solid").count())
                    .sum::<usize>()
        }
        let entities: Vec<&Block> = self
            .blocks("entity")
            .chain(self.blocks("hidden").flat_map(|h| h.blocks("entity")))
            .collect();
        Counts {
            brushes: self
                .blocks("world")
                .chain(entities.iter().copied())
                .map(solids)
                .sum(),
            entities: entities.len(),
        }
    }
}

fn blocks_named<'a>(nodes: &'a [Node], name: &'a str) -> impl Iterator<Item = &'a Block> {
    nodes.iter().filter_map(move |n| match n {
        Node::Block(b) if b.name.bytes().eq_ignore_ascii_case(name.as_bytes()) => Some(&**b),
        _ => None,
    })
}

fn write_nodes(nodes: &[Node], out: &mut Vec<u8>) {
    for node in nodes {
        match node {
            Node::Pair { key, value } => {
                key.write(out);
                value.write(out);
            }
            Node::Block(b) => {
                b.name.write(out);
                b.open.write(out);
                write_nodes(&b.children, out);
                b.close.write(out);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub message: &'static str,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

enum End {
    File(Vec<u8>),
    Close(Token),
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn error(&self, message: &'static str) -> ParseError {
        let read = &self.data[..self.at.min(self.data.len())];
        ParseError {
            line: 1 + read.iter().filter(|b| **b == b'\n').count(),
            message,
        }
    }

    /// Skips spaces and `//` comments and returns them.
    fn trivia(&mut self) -> Vec<u8> {
        let start = self.at;
        if start == 0 && self.data.starts_with(b"\xEF\xBB\xBF") {
            self.at = 3;
        }
        loop {
            let rest = &self.data[self.at..];
            if rest.starts_with(b"//") {
                self.at += rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len());
            } else if rest.first().is_some_and(u8::is_ascii_whitespace) {
                self.at += 1;
            } else {
                return self.data[start..self.at].to_vec();
            }
        }
    }

    /// The next word, or `Err(bytes)` with what was left when the file ends.
    fn token(&mut self) -> Result<Result<Token, Vec<u8>>, ParseError> {
        let before = self.trivia();
        let rest = &self.data[self.at..];
        let len = match rest.first() {
            None => return Ok(Err(before)),
            Some(b'{' | b'}') => 1,
            Some(b'"') => match rest[1..].iter().position(|b| *b == b'"') {
                Some(n) => n + 2,
                None => return Err(self.error("this quote is never closed")),
            },
            Some(_) => rest
                .iter()
                .position(|b| b.is_ascii_whitespace() || matches!(b, b'{' | b'}' | b'"'))
                .unwrap_or(rest.len()),
        };
        let raw = rest[..len].to_vec();
        self.at += len;
        Ok(Ok(Token { before, raw }))
    }

    fn nodes(&mut self, depth: usize) -> Result<(Vec<Node>, End), ParseError> {
        if depth > MAX_DEPTH {
            return Err(self.error("blocks are nested too deeply"));
        }
        let mut nodes = Vec::new();
        loop {
            let first = match self.token()? {
                Ok(t) => t,
                Err(tail) => return Ok((nodes, End::File(tail))),
            };
            match first.raw.as_slice() {
                b"}" => return Ok((nodes, End::Close(first))),
                b"{" => return Err(self.error("this { has no name before it")),
                _ => {}
            }
            let Ok(second) = self.token()? else {
                return Err(self.error("the file ends after a name with no value"));
            };
            match second.raw.as_slice() {
                b"{" => {
                    let (children, end) = self.nodes(depth + 1)?;
                    let End::Close(close) = end else {
                        return Err(self.error("the file ends before a } that closes a block"));
                    };
                    nodes.push(Node::Block(Arc::new(Block {
                        key: next_key(),
                        name: first,
                        open: second,
                        children,
                        close,
                    })));
                }
                b"}" => return Err(self.error("this name has no value")),
                _ => nodes.push(Node::Pair {
                    key: first,
                    value: second,
                }),
            }
        }
    }
}

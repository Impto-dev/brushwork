//! Reads and writes VMF map files.
//!
//! The one rule here: a map that was not edited is written back byte for byte.
//! Every token keeps its original bytes and the space or comments before it,
//! so unknown sections, odd formatting and non-UTF-8 names all survive.

use std::fmt;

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

    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.before);
        out.extend_from_slice(&self.raw);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// `"key" "value"`
    Pair { key: Token, value: Token },
    /// `name { ... }`
    Block(Block),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    name: Token,
    open: Token,
    pub children: Vec<Node>,
    close: Token,
}

impl Block {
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
#[derive(Debug, Clone, PartialEq, Eq)]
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
        Node::Block(b) if b.name.bytes().eq_ignore_ascii_case(name.as_bytes()) => Some(b),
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
                    nodes.push(Node::Block(Block {
                        name: first,
                        open: second,
                        children,
                        close,
                    }));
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

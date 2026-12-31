//! Lets a helper work in the open editor. The editor listens on this computer only, and writes
//! the way in and a secret to a file in the user's own folder. Whoever can't read that file
//! can't get in. Every call is its own connection: closing it stops the work.
//!
//! The editor speaks first, so the secret never goes to another program that got the same port.

use crate::{Job, Reply};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use std::{fs, thread};

const FILE: &str = "open-editor.json";
const HELLO: &str = "brushwork 1";
/// Longer lines and bigger pictures than this are a mistake.
const MOST: u64 = 64 << 20;
const MOST_AT_ONCE: usize = 8;

/// How to reach an editor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Way {
    port: u16,
    secret: String,
}

#[derive(Serialize, Deserialize)]
pub struct Call {
    secret: String,
    /// The program that asks, such as "claude-code".
    pub who: String,
    pub tool: String,
    pub takes: Map<String, Value>,
}

/// What comes back, one on each line. A picture follows right after its line.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Line {
    Progress(String, f64),
    Done { text: String, picture: Option<u64> },
    Failed(String),
}

type Answer = dyn Fn(Call, &Job) -> Result<Reply, String> + Send + Sync;

struct Inside {
    way: Way,
    closed: AtomicBool,
    busy: AtomicUsize,
    /// For each call that runs now, what stops it.
    running: Mutex<Vec<Weak<AtomicBool>>>,
    answer: Box<Answer>,
}

/// An editor that lets helpers in, until this is dropped.
pub struct Door {
    file: PathBuf,
    inside: Arc<Inside>,
}

impl Door {
    pub fn open(
        folder: &Path,
        answer: impl Fn(Call, &Job) -> Result<Reply, String> + Send + Sync + 'static,
    ) -> io::Result<Door> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
        let way = Way {
            port: listener.local_addr()?.port(),
            secret: bytes.iter().map(|b| format!("{b:02x}")).collect(),
        };
        let inside = Arc::new(Inside {
            way: way.clone(),
            closed: AtomicBool::new(false),
            busy: AtomicUsize::new(0),
            running: Mutex::default(),
            answer: Box::new(answer),
        });
        let own = inside.clone();
        thread::spawn(move || {
            for guest in listener.incoming() {
                if own.closed.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(guest) = guest else {
                    continue;
                };
                if own.busy.fetch_add(1, Ordering::SeqCst) >= MOST_AT_ONCE {
                    own.busy.fetch_sub(1, Ordering::SeqCst);
                    continue;
                }
                let own = own.clone();
                thread::spawn(move || {
                    let _ = own.serve(guest);
                    own.busy.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        let file = folder.join(FILE);
        let door = Door { file, inside };
        fs::create_dir_all(folder)?;
        session::write_safely(&door.file, &serde_json::to_vec(&way)?)?;
        Ok(door)
    }

    /// Stops what helpers are doing right now.
    pub fn stop(&self) {
        let running = crate::lock(&self.inside.running);
        for stop in running.iter().filter_map(Weak::upgrade) {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.inside.closed.store(true, Ordering::SeqCst);
        self.stop();
        // A second editor may have opened its own door since.
        if read(&self.file).as_ref() == Some(&self.inside.way) {
            let _ = fs::remove_file(&self.file);
        }
        // Wakes the listener, so it can end.
        let _ = connect(self.inside.way.port);
    }
}

impl Inside {
    fn serve(&self, guest: TcpStream) -> io::Result<()> {
        guest.set_nodelay(true)?;
        guest.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut out = guest.try_clone()?;
        writeln!(out, "{HELLO}")?;
        let mut first = Vec::new();
        BufReader::new((&guest).take(MOST)).read_until(b'\n', &mut first)?;
        let Ok(call) = serde_json::from_slice::<Call>(&first) else {
            return Ok(());
        };
        if !same(&call.secret, &self.way.secret) {
            return Ok(());
        }
        guest.set_read_timeout(None)?;
        let stop = Arc::new(AtomicBool::new(self.closed.load(Ordering::SeqCst)));
        {
            let mut running = crate::lock(&self.running);
            running.retain(|r| r.strong_count() > 0);
            running.push(Arc::downgrade(&stop));
        }
        // Nothing more comes, so this ends when the helper goes away or gives up.
        let (watched, gone) = (guest.try_clone()?, stop.clone());
        let watcher = thread::spawn(move || {
            let _ = (&watched).read(&mut [0]);
            gone.store(true, Ordering::Relaxed);
        });
        let line = |line: &Line| -> io::Result<()> {
            let mut data = serde_json::to_vec(line)?;
            data.push(b'\n');
            (&guest).write_all(&data)
        };
        let progress = |text: &str, part: f64| {
            let _ = line(&Line::Progress(text.into(), part));
        };
        let job = Job {
            stop: &stop,
            progress: &progress,
        };
        let work = std::panic::AssertUnwindSafe(|| (self.answer)(call, &job));
        let done = std::panic::catch_unwind(work).unwrap_or(Err(crate::BROKE.into()));
        let sent = match done {
            Ok(reply) => {
                let size = reply.picture.as_ref().map(|p| p.len() as u64);
                let text = reply.text;
                line(&Line::Done {
                    text,
                    picture: size,
                })
                .and_then(|_| (&guest).write_all(&reply.picture.unwrap_or_default()))
            }
            Err(text) => line(&Line::Failed(text)),
        };
        let _ = guest.shutdown(Shutdown::Both);
        let _ = watcher.join();
        sent
    }
}

/// Takes equally long wherever the difference is.
fn same(a: &str, b: &str) -> bool {
    let differ = a.bytes().zip(b.bytes()).fold(0, |d, (a, b)| d | (a ^ b));
    a.len() == b.len() && differ == 0
}

fn read(file: &Path) -> Option<Way> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

fn connect(port: u16) -> io::Result<TcpStream> {
    let at = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&at, Duration::from_secs(1))
}

/// Connects and waits until the other side says it is Brushwork.
fn greet(way: &Way) -> io::Result<BufReader<TcpStream>> {
    let s = connect(way.port)?;
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut s = BufReader::new(s);
    let mut hello = Vec::new();
    s.by_ref().take(64).read_until(b'\n', &mut hello)?;
    if hello.trim_ascii_end() != HELLO.as_bytes() {
        return Err(io::Error::other("another program"));
    }
    s.get_ref().set_read_timeout(None)?;
    Ok(s)
}

/// The editor that lets helpers in right now, if there is one.
pub fn find(folder: &Path) -> Option<Way> {
    let way = read(&folder.join(FILE))?;
    greet(&way).is_ok().then_some(way)
}

/// Uses a tool in the open editor. The outer error means the editor is gone.
pub fn ask(
    way: &Way,
    who: &str,
    tool: &str,
    takes: Map<String, Value>,
    job: &Job,
) -> io::Result<Result<Reply, String>> {
    let mut s = greet(way)?;
    let call = Call {
        secret: way.secret.clone(),
        who: who.into(),
        tool: tool.into(),
        takes,
    };
    let mut data = serde_json::to_vec(&call)?;
    data.push(b'\n');
    s.get_ref().write_all(&data)?;
    let end = AtomicBool::new(false);
    let out = s.get_ref().try_clone()?;
    thread::scope(|t| {
        t.spawn(|| {
            while !end.load(Ordering::Relaxed) {
                if job.stop.load(Ordering::Relaxed) {
                    let _ = out.shutdown(Shutdown::Write);
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
        });
        let done = hear(&mut s, job);
        end.store(true, Ordering::Relaxed);
        done
    })
}

fn hear(s: &mut BufReader<TcpStream>, job: &Job) -> io::Result<Result<Reply, String>> {
    loop {
        let mut line = Vec::new();
        if s.by_ref().take(MOST).read_until(b'\n', &mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        match serde_json::from_slice(&line)? {
            Line::Progress(text, part) => (job.progress)(&text, part),
            Line::Failed(text) => return Ok(Err(text)),
            Line::Done { text, picture } => {
                let size = picture.unwrap_or(0).min(MOST);
                let mut bytes = vec![0; size as usize];
                s.read_exact(&mut bytes)?;
                return Ok(Ok(Reply {
                    text,
                    picture: picture.map(|_| bytes),
                    effect: None,
                }));
            }
        }
    }
}

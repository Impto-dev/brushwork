//! Decides where a tool works: on a map of its own, or in the editor that is open.

use desk::link::{self, Way};
use desk::{Desk, Job, Reply};
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct Route {
    pub desk: Arc<Desk>,
    /// Where the editor leaves word that a helper may come in.
    pub data: PathBuf,
    /// The editor the last call went to.
    pub last: Mutex<Option<Way>>,
}

const IN: &str = "You now work in the open Brushwork window. The person switched that on, watches you there and may change things too.";
const OUT: &str = "The open Brushwork window is closed or no longer lets you in. You now work without it, on a map of your own, and what you did there stays there. If the person wanted it in their window, ask them to switch AI on again.";

impl Route {
    pub fn call(
        &self,
        who: &str,
        tool: &str,
        takes: Map<String, Value>,
        job: &Job,
    ) -> Result<Reply, String> {
        let now = link::find(&self.data);
        let before = {
            let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::replace(&mut *last, now.clone())
        };
        let mut note = "";
        if now != before {
            note = if now.is_some() { IN } else { OUT };
            // These would hit another map than the helper has in mind.
            let mine = self.desk.map.lock().is_ok_and(|m| m.is_some());
            let surprise = before.is_some() || mine;
            if surprise && !["guide", "find_assets"].contains(&tool) {
                let own = if now.is_some() && mine {
                    " The map you had before is not there. If it was saved, open_map can open it there."
                } else {
                    ""
                };
                return Err(format!("{note}{own} So {tool} was not carried out. See what is open with describe_map, then go on."));
            }
        }
        let done = match &now {
            None => self.desk.call(tool, takes, job),
            Some(way) => link::ask(way, who, tool, takes, job).unwrap_or_else(|_| {
                Err("The Brushwork window closed in the middle of this. What was done up to here may be lost.".into())
            }),
        };
        match (done, note) {
            (done, "") => done,
            (Ok(r), note) => Ok(Reply {
                text: format!("{note}\n\n{}", r.text),
                ..r
            }),
            (Err(e), note) => Err(format!("{note}\n\n{e}")),
        }
    }
}

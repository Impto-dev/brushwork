//! Brushwork for AI helpers. It talks over its own input and output, so only the program that
//! started it can use it. It does not use the internet. It works without a window, or in the
//! open editor when that is switched on there.

mod route;

use base64::prelude::{Engine, BASE64_STANDARD};
use desk::{Desk, Job, Places, APP, INTRODUCTION};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ProgressNotificationParam, ServerCapabilities,
    ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{transport::stdio, ErrorData, RoleServer, ServerHandler, ServiceExt};
use route::Route;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::{fs, thread};

const HELP: &str = "Lets an AI helper use Brushwork without a window.
Your AI program starts this by itself. You don't need to open it.

  --maps <folder>   where maps are saved (default: Documents\\Brushwork)
  --gmod <folder>   where Garry's Mod is (default: found by itself)
  --data <folder>   where Brushwork keeps its settings (default: the usual place)";

struct Server {
    route: Arc<Route>,
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(
                Implementation::new("brushwork", env!("CARGO_PKG_VERSION")).with_title("Brushwork"),
            )
            .with_instructions(INTRODUCTION)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let tools = Desk::tools().into_iter().map(|t| {
            let notes = ToolAnnotations::with_title(t.title)
                .read_only(t.reads)
                .destructive(t.loses)
                .open_world(false);
            Tool::new(t.name, t.about, t.takes)
                .with_title(t.title)
                .with_annotations(notes)
        });
        Ok(ListToolsResult::with_all_items(tools.collect()))
    }

    async fn call_tool(
        &self,
        ask: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let stop = Arc::new(AtomicBool::new(false));
        let (say, mut said) = tokio::sync::mpsc::unbounded_channel::<(String, f64)>();
        let (route, stopped) = (self.route.clone(), stop.clone());
        let who = context.client_info().map(|c| c.name).unwrap_or_default();
        let mut work = tokio::task::spawn_blocking(move || {
            let progress = |text: &str, part: f64| {
                let _ = say.send((text.into(), part));
            };
            let job = Job {
                stop: &stopped,
                progress: &progress,
            };
            route.call(&who, &ask.name, ask.arguments.unwrap_or_default(), &job)
        });
        let token = context.meta.get_progress_token();
        let mut last = 0.0;
        let done = loop {
            tokio::select! {
                done = &mut work => break done,
                // The helper gave up. The compiler stops, and its answer goes nowhere.
                _ = context.ct.cancelled(), if !stop.load(Ordering::Relaxed) => {
                    stop.store(true, Ordering::Relaxed);
                }
                Some((text, part)) = said.recv() => {
                    if let Some(token) = token.clone().filter(|_| part > last) {
                        last = part;
                        let note = ProgressNotificationParam::new(token, part).with_total(1.0).with_message(text);
                        let _ = context.peer.notify_progress(note).await;
                    }
                }
            }
        };
        let result = match done {
            Ok(Ok(reply)) => {
                let mut blocks = vec![ContentBlock::text(reply.text)];
                if let Some(p) = reply.picture {
                    blocks.push(ContentBlock::image(BASE64_STANDARD.encode(p), "image/png"));
                }
                CallToolResult::success(blocks)
            }
            Ok(Err(text)) => CallToolResult::error(vec![ContentBlock::text(text)]),
            Err(_) => CallToolResult::error(vec![ContentBlock::text(desk::BROKE)]),
        };
        Ok(result.into())
    }
}

/// Folders from the command line: maps, the game and settings.
fn folders() -> Result<[Option<PathBuf>; 3], String> {
    let (mut maps, mut gmod, mut data) = (None, None, None);
    let mut words = std::env::args_os().skip(1);
    while let Some(word) = words.next() {
        let to = match word.to_str() {
            Some("--maps") => &mut maps,
            Some("--gmod") => &mut gmod,
            Some("--data") => &mut data,
            _ => return Err(HELP.into()),
        };
        let folder = words.next().filter(|f| !f.is_empty()).ok_or(HELP)?;
        *to = Some(PathBuf::from(folder));
    }
    let full = |f: PathBuf| std::path::absolute(&f).map_err(|e| format!("{}: {e}", f.display()));
    Ok([maps.map(full).transpose()?, gmod, data])
}

/// The folder that was picked in the editor, or the one Steam knows.
fn gmod(data: &Path) -> Option<PathBuf> {
    let file = data.join("gmod-folder.txt");
    let picked = fs::read_to_string(file).ok().map(PathBuf::from);
    picked
        .filter(|f| content::is_gmod(f))
        .or_else(content::find_gmod)
}

#[tokio::main]
async fn main() -> ExitCode {
    let [maps, game, data] = match folders() {
        Ok(f) => f,
        Err(text) => {
            eprintln!("{text}");
            return ExitCode::FAILURE;
        }
    };
    for root in [dirs::config_dir(), dirs::data_local_dir()]
        .into_iter()
        .flatten()
    {
        desk::bring_old(&root);
    }
    let maps = maps.or_else(|| Some(dirs::document_dir()?.join("Brushwork")));
    let data = data.or_else(|| Some(dirs::config_dir()?.join(APP)));
    let (Some(maps), Some(data), Some(cache)) = (maps, data, dirs::data_local_dir()) else {
        eprintln!("The Documents folder was not found. Choose one with --maps.");
        return ExitCode::FAILURE;
    };
    let desk = Arc::new(Desk::new(Places {
        maps,
        scripts: data.join("scripts"),
        cache: cache.join(APP),
    }));
    let reader = desk.clone();
    let settings = data.clone();
    thread::spawn(move || {
        let game = match game {
            Some(f) => Some(f).filter(|f| content::is_gmod(f)),
            None => gmod(&settings),
        };
        reader.load_game(game);
    });
    let served = async {
        let last = Mutex::default();
        let route = Arc::new(Route { desk, data, last });
        Server { route }
            .serve(stdio())
            .await?
            .waiting()
            .await
            .map_err(Box::<dyn std::error::Error>::from)
    };
    match served.await {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

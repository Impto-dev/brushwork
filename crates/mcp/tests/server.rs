//! Starts the real program and talks to it the way AI programs do.

use rmcp::model::{CallToolRequestParams, CallToolResult, ContentBlock, ProtocolVersion};
use rmcp::service::{ClientLifecycleMode, ClientServiceExt, RunningService};
use rmcp::transport::TokioChildProcess;
use rmcp::RoleClient;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

type Client = RunningService<RoleClient, ()>;

fn folder(name: &str) -> PathBuf {
    let f = std::env::temp_dir().join(format!("brushwork-mcp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&f);
    f
}

async fn start(maps: &Path, how: ClientLifecycleMode) -> Client {
    let mut c = tokio::process::Command::new(env!("CARGO_BIN_EXE_brushwork-mcp"));
    // A folder without the game, so the test is the same on every computer.
    c.arg("--maps").arg(maps).arg("--gmod").arg(maps);
    // Its own settings too, or it could find an editor that is really open.
    c.arg("--data").arg(maps.join("data"));
    let pipe = TokioChildProcess::new(c).unwrap();
    ().serve_with_lifecycle(pipe, how).await.unwrap()
}

async fn call(c: &Client, tool: &'static str, takes: Value) -> CallToolResult {
    let takes = takes.as_object().unwrap().clone();
    let ask = CallToolRequestParams::new(tool).with_arguments(takes);
    c.call_tool(ask).await.unwrap()
}

fn text(r: &CallToolResult) -> &str {
    &r.content[0].as_text().unwrap().text
}

async fn use_it(name: &str, how: ClientLifecycleMode) {
    let maps = folder(name);
    let c = start(&maps, how).await;
    let tools = c.list_all_tools().await.unwrap();
    assert_eq!(tools.len(), 11);
    assert!(tools.iter().all(|t| t.input_schema["type"] == "object"));
    call(&c, "new_map", json!({})).await;
    let code = "map.room { from = vec(0, 0, 0), to = vec(256, 256, 160) }";
    let made = call(&c, "run_script", json!({ "code": code })).await;
    assert!(text(&made).contains("6 blocks"));
    let wrong = call(&c, "run_script", json!({ "code": "map.nothing()" })).await;
    assert_eq!(wrong.is_error, Some(true));
    let picture = call(&c, "take_picture", json!({ "cut": 100, "width": 320 })).await;
    let ContentBlock::Image(image) = &picture.content[1] else {
        panic!("no picture");
    };
    assert_eq!(image.mime_type, "image/png");
    let saved = call(&c, "save_map", json!({ "name": "test" })).await;
    assert_ne!(saved.is_error, Some(true), "{}", text(&saved));
    assert!(maps.join("test.vmf").is_file());
    c.cancel().await.unwrap();
    std::fs::remove_dir_all(maps).unwrap();
}

#[tokio::test]
async fn works_with_programs_that_say_hello_first() {
    use_it("old", ClientLifecycleMode::Initialize).await;
}

#[tokio::test]
async fn works_with_programs_that_use_the_newest_version() {
    let preferred_versions = vec![ProtocolVersion::V_2026_07_28];
    use_it("new", ClientLifecycleMode::Discover { preferred_versions }).await;
}

#[tokio::test]
async fn follows_the_person_into_the_open_editor_and_out_again() {
    use desk::{link::Door, Desk, Places};
    let maps = folder("live");
    let c = start(&maps, ClientLifecycleMode::Initialize).await;
    call(&c, "new_map", json!({})).await;
    let editor = std::sync::Arc::new(Desk::live(Places::default()));
    editor.load_game(None);
    let answer = {
        let editor = editor.clone();
        move |call: desk::link::Call, job: &desk::Job| editor.call(&call.tool, call.takes, job)
    };
    let door = Door::open(&maps.join("data"), answer).unwrap();
    let block = json!({ "code": "map.block { from = vec(0, 0, 0), to = vec(64, 64, 64) }" });
    // The first change would land in another map than the helper thinks, so it does not happen.
    let first = call(&c, "run_script", block.clone()).await;
    assert_eq!(first.is_error, Some(true));
    assert!(
        text(&first).contains("open Brushwork window"),
        "{}",
        text(&first)
    );
    let none = call(&c, "describe_map", json!({})).await;
    assert!(text(&none).contains("No map is open"), "{}", text(&none));
    call(&c, "new_map", json!({})).await;
    let made = call(&c, "run_script", block.clone()).await;
    assert!(text(&made).starts_with("Made 1 blocks"), "{}", text(&made));
    let picture = call(&c, "take_picture", json!({ "width": 320 })).await;
    assert!(matches!(&picture.content[1], ContentBlock::Image(_)));
    assert_eq!(editor.map.lock().unwrap().as_ref().unwrap().done().len(), 1);
    drop(door);
    let out = call(&c, "run_script", block.clone()).await;
    assert!(
        out.is_error == Some(true) && text(&out).contains("no longer"),
        "{}",
        text(&out)
    );
    let made = call(&c, "run_script", block).await;
    assert!(text(&made).starts_with("Made 1 blocks"));
    c.cancel().await.unwrap();
    std::fs::remove_dir_all(maps).unwrap();
}

//! The official SDK as the client, over HTTP and through `openwarband-mcp`, with the present version of the
//! protocol and with the one that begins with `initialize`.

mod common;

use common::Program;
use rmcp::{
    RoleClient,
    model::{CallToolRequestParams, ProtocolVersion},
    service::{ClientLifecycleMode, ClientServiceExt, RunningService},
    transport::{
        StreamableHttpClientTransport, TokioChildProcess,
        streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use serde_json::{Value, json};
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
use tokio::{process::Command, time::timeout};

type Client = RunningService<RoleClient, ()>;

/// Whatever takes longer than this does not happen at all, however busy the machine is.
const LONG: Duration = Duration::from_secs(120);

fn lives() -> [ClientLifecycleMode; 2] {
    let preferred_versions = vec![ProtocolVersion::V_2026_07_28];
    [ClientLifecycleMode::Initialize, ClientLifecycleMode::Discover { preferred_versions }]
}

async fn over_http(program: &Program, life: ClientLifecycleMode) -> Client {
    let config = StreamableHttpClientTransportConfig::with_uri(program.key.url.as_str())
        .auth_header(program.key.token.as_str());
    let transport = StreamableHttpClientTransport::from_config(config);
    ().serve_with_lifecycle(transport, life).await.unwrap()
}

async fn through_the_forwarder(program: &Program, life: ClientLifecycleMode) -> Client {
    let mut command = Command::new(env!("CARGO_BIN_EXE_openwarband-mcp"));
    command.arg("--key").arg(&program.key_file);
    let transport = TokioChildProcess::new(command).unwrap();
    ().serve_with_lifecycle(transport, life).await.unwrap()
}

fn call(tool: &'static str, arguments: Value) -> CallToolRequestParams {
    CallToolRequestParams::new(tool).with_arguments(arguments.as_object().unwrap().clone())
}

async fn use_it(client: &Client) {
    let tools = client.list_all_tools().await.unwrap();
    let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_ref()).collect();
    assert_eq!(names, ["echo", "slow", "picture"]);
    let only_reads = |i: usize| tools[i].annotations.as_ref().unwrap().read_only_hint;
    assert_eq!((only_reads(0), only_reads(1)), (Some(true), Some(false)));

    let sent = json!({ "text": "走到酒馆\nüber", "number": 0.1 });
    let answer = client.call_tool(call("echo", sent.clone())).await.unwrap();
    assert_eq!(answer.structured_content, Some(sent.clone()));
    let text = &answer.content[0].as_text().unwrap().text;
    assert_eq!(serde_json::from_str::<Value>(text).unwrap(), sent);
    assert_ne!(answer.is_error, Some(true));

    let answer = client.call_tool(call("echo", json!({ "fail": 1 }))).await.unwrap();
    assert_eq!(answer.is_error, Some(true));

    let answer = client.call_tool(call("picture", json!({}))).await.unwrap();
    let picture = answer.content[1].as_image().unwrap();
    assert_eq!((picture.data.as_str(), picture.mime_type.as_str()), ("iVBORw==", "image/png"));

    client.call_tool(call("nothing", json!({}))).await.unwrap_err();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sdk_lists_and_calls_tools_in_every_way() {
    let program = Program::start("sdk");
    for life in lives() {
        for client in [
            over_http(&program, life.clone()).await,
            through_the_forwarder(&program, life.clone()).await,
        ] {
            timeout(LONG, use_it(&client)).await.unwrap();
            client.cancel().await.unwrap();
        }
    }
}

async fn reach(count: &AtomicUsize, wanted: usize) {
    while count.load(Ordering::Relaxed) < wanted {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_leaves_in_the_middle_stops_its_call() {
    let program = Program::start("leaves");
    for (i, life) in lives().into_iter().enumerate() {
        let client = through_the_forwarder(&program, life).await;
        // It gives up when the engine is in the middle of it.
        let begun = timeout(LONG, reach(&program.begun, i + 1));
        tokio::select! {
            answer = client.call_tool(call("slow", json!({}))) => panic!("{answer:?}"),
            begun = begun => begun.unwrap(),
        }
        // The forwarder ends with the client, and its connection with it.
        client.cancel().await.unwrap();
        timeout(LONG, reach(&program.left, i + 1)).await.unwrap();
        // The next client is served as before.
        let client = over_http(&program, ClientLifecycleMode::Initialize).await;
        client.call_tool(call("echo", json!({}))).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_engine_the_forwarder_says_so_at_once() {
    let mut command = Command::new(env!("CARGO_BIN_EXE_openwarband-mcp"));
    command.arg("--key").arg(std::env::temp_dir().join("openwarband-no-such-key.json"));
    let transport = TokioChildProcess::new(command).unwrap();
    let start = ().serve_with_lifecycle(transport, ClientLifecycleMode::Initialize);
    let error = timeout(LONG, start).await.unwrap().unwrap_err();
    assert!(error.to_string().contains("--agent"), "{error}");
}

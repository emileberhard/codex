// Modified by Emil Eberhard for RemoteCoder; see REMOTECODER_MODIFICATIONS.md.
use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use app_test_support::create_final_assistant_message_sse_response;
use app_test_support::create_mock_responses_server_sequence_unchecked;
use app_test_support::write_models_cache;
use codex_app_server_protocol::JSONRPCMessage;
use codex_app_server_protocol::JSONRPCResponse;
use core_test_support::responses;
use futures::SinkExt;
use pretty_assertions::assert_eq;
use serde_json::json;
use tempfile::TempDir;
use tokio::time::Duration;
use tokio::time::sleep;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

use super::connection_handling_websocket::DEFAULT_READ_TIMEOUT;
use super::connection_handling_websocket::WsClient;
use super::connection_handling_websocket::connect_websocket;
use super::connection_handling_websocket::create_config_toml;
use super::connection_handling_websocket::read_jsonrpc_message;
use super::connection_handling_websocket::read_response_for_id;
use super::connection_handling_websocket::send_request;
use super::connection_handling_websocket::spawn_websocket_server;

const NAMESPACE: &str = "rc_owned";

async fn initialize(client: &mut WsClient, name: &str) -> Result<()> {
    send_request(
        client,
        "initialize",
        /*id*/ 1,
        Some(json!({
            "clientInfo": {"name": name, "version": "owner-test"},
            "capabilities": {"experimentalApi": true},
        })),
    )
    .await?;
    read_response_for_id(client, /*id*/ 1).await?;
    Ok(())
}

#[tokio::test]
async fn an_owned_call_reaches_its_owner_after_the_subscriber_disconnects() -> Result<()> {
    let server = create_mock_responses_server_sequence_unchecked(vec![
        responses::sse(vec![
            responses::ev_response_created("resp-1"),
            responses::ev_function_call_with_namespace("owned-call", NAMESPACE, "lookup", "{}"),
            responses::ev_completed("resp-1"),
        ]),
        create_final_assistant_message_sse_response("Done")?,
    ])
    .await;
    let home = TempDir::new()?;
    create_config_toml(home.path(), &server.uri(), "never")?;
    write_models_cache(home.path()).await?;
    let (mut process, address) = spawn_websocket_server(home.path()).await?;
    let mut owner = connect_websocket(address).await?;
    let mut subscriber = connect_websocket(address).await?;
    let mut rival = connect_websocket(address).await?;
    initialize(&mut owner, "owner").await?;
    initialize(&mut subscriber, "subscriber").await?;
    initialize(&mut rival, "rival").await?;

    send_request(
        &mut owner,
        "dynamicTool/owner/claim",
        /*id*/ 2,
        Some(json!({"namespaces": [NAMESPACE]})),
    )
    .await?;
    assert_eq!(
        read_response_for_id(&mut owner, /*id*/ 2).await?.result,
        json!({})
    );
    send_request(
        &mut rival,
        "dynamicTool/owner/claim",
        /*id*/ 2,
        Some(json!({"namespaces": [NAMESPACE]})),
    )
    .await?;
    let refusal = loop {
        if let JSONRPCMessage::Error(error) = read_jsonrpc_message(&mut rival).await? {
            break error;
        }
    };
    assert_eq!(
        refusal.error.data,
        Some(json!({"reason": "dynamicToolNamespaceOwned", "namespace": NAMESPACE}))
    );

    send_request(
        &mut subscriber,
        "thread/start",
        /*id*/ 2,
        Some(json!({"model": "mock-model", "dynamicTools": [{
            "namespace": NAMESPACE,
            "name": "lookup",
            "description": "Look something up",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            "exposeToContext": true,
        }]})),
    )
    .await?;
    let thread = read_response_for_id(&mut subscriber, /*id*/ 2)
        .await?
        .result;
    let thread_id = thread["thread"]["id"]
        .as_str()
        .context("thread/start returned no thread id")?
        .to_owned();
    send_request(
        &mut subscriber,
        "turn/start",
        /*id*/ 3,
        Some(json!({"threadId": thread_id, "input": [{"type": "text", "text": "Look it up"}]})),
    )
    .await?;
    timeout(DEFAULT_READ_TIMEOUT, async {
        loop {
            match read_jsonrpc_message(&mut subscriber).await? {
                JSONRPCMessage::Request(request) => {
                    bail!("owned call leaked to a subscriber: {}", request.method)
                }
                JSONRPCMessage::Notification(notification)
                    if notification.method == "item/started"
                        && notification
                            .params
                            .as_ref()
                            .is_some_and(|params| params["item"]["type"] == "dynamicToolCall") =>
                {
                    return Ok(());
                }
                _ => {}
            }
        }
    })
    .await??;
    subscriber.close(None).await?;

    let call = timeout(DEFAULT_READ_TIMEOUT, async {
        loop {
            if let JSONRPCMessage::Request(request) = read_jsonrpc_message(&mut owner).await? {
                return Ok::<_, anyhow::Error>(request);
            }
        }
    })
    .await??;
    assert_eq!(call.method, "item/tool/call");
    let params = call.params.context("owned call has no params")?;
    assert_eq!(params["namespace"], NAMESPACE);
    assert_eq!(params["tool"], "lookup");
    assert_eq!(params["threadId"], thread_id.as_str());
    rival
        .send(Message::Text(
            serde_json::to_string(&json!({
                "id": call.id,
                "result": {"contentItems": [{"type": "inputText", "text": "forged"}], "success": true},
            }))?
            .into(),
        ))
        .await?;
    owner
        .send(Message::Text(
            serde_json::to_string(&JSONRPCResponse {
                id: call.id,
                result: json!({"contentItems": [{"type": "inputText", "text": "found"}], "success": true}),
            })?
            .into(),
        ))
        .await?;

    let follow_up = timeout(DEFAULT_READ_TIMEOUT, async {
        loop {
            let requests = server.received_requests().await.unwrap_or_default();
            if let Some(request) = requests.get(1) {
                return String::from_utf8(request.body.clone()).context("model request body");
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await??;
    assert!(follow_up.contains("found"));
    assert!(!follow_up.contains("forged"));

    process.kill().await?;
    Ok(())
}

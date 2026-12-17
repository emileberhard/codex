// Modified by Emil Eberhard for RemoteCoder; see REMOTECODER_MODIFICATIONS.md.
use super::*;
use crate::dynamic_tool_owner::delivery_failure_message;
use crate::error_code::INVALID_PARAMS_ERROR_CODE;
use crate::error_code::INVALID_REQUEST_ERROR_CODE;
use codex_app_server_protocol::DynamicToolCallParams;
use pretty_assertions::assert_eq;
use serde_json::json;
use std::future::Future;
use std::task::Context;
use std::task::Waker;

const OWNER: ConnectionId = ConnectionId(1);
const SUBSCRIBER: ConnectionId = ConnectionId(2);
const SUCCESSOR: ConnectionId = ConnectionId(3);

fn tool_call(thread_id: ThreadId, namespace: Option<&str>) -> ServerRequestPayload {
    ServerRequestPayload::DynamicToolCall(DynamicToolCallParams {
        supported_result_format: None,
        thread_id: thread_id.to_string(),
        turn_id: "turn-1".into(),
        call_id: "call-1".into(),
        namespace: namespace.map(str::to_string),
        tool: "notify_user".into(),
        arguments: json!({}),
    })
}

async fn sender_with(
    connections: &[ConnectionId],
) -> (OutgoingMessageSender, mpsc::Receiver<OutgoingEnvelope>) {
    let (sender, messages) = mpsc::channel(8);
    let outgoing = OutgoingMessageSender::new(sender, AnalyticsEventsClient::disabled());
    for connection in connections {
        outgoing.connection_initialized(*connection).await;
    }
    (outgoing, messages)
}

fn namespaces() -> Vec<String> {
    vec!["remotecoder".to_string()]
}

fn recipient(message: Option<OutgoingEnvelope>) -> Option<ConnectionId> {
    match message {
        Some(OutgoingEnvelope::ToConnection { connection_id, .. }) => Some(connection_id),
        _ => None,
    }
}

async fn failure_message(response: oneshot::Receiver<ClientRequestResult>) -> Option<&'static str> {
    match response.await {
        Ok(Err(error)) => delivery_failure_message(&error),
        _ => None,
    }
}

async fn pending(outgoing: &OutgoingMessageSender) -> usize {
    outgoing.request_id_to_callback.lock().await.len()
}

#[tokio::test]
async fn owned_calls_reach_only_the_owner_and_only_its_replies_resolve_them() {
    let (outgoing, mut messages) = sender_with(&[OWNER, SUBSCRIBER]).await;
    outgoing
        .claim_dynamic_tool_namespaces(OWNER, &namespaces())
        .await
        .expect("claim");
    let thread_id = ThreadId::new();

    let (id, response) = outgoing
        .send_request_to_connections(
            Some(&[SUBSCRIBER]),
            tool_call(thread_id, Some("remotecoder")),
            Some(thread_id),
        )
        .await;

    assert_eq!(recipient(messages.recv().await), Some(OWNER));
    assert!(messages.try_recv().is_err());
    outgoing
        .notify_client_response(
            SUBSCRIBER,
            id.clone(),
            json!({"contentItems": [], "success": false}),
        )
        .await;
    outgoing
        .notify_client_error(SUBSCRIBER, id.clone(), internal_error("declined"))
        .await;
    assert_eq!(pending(&outgoing).await, 1);
    assert!(
        outgoing
            .pending_requests_for_thread(thread_id)
            .await
            .is_empty()
    );

    let result = json!({"contentItems": [], "success": true});
    outgoing
        .notify_client_response(OWNER, id, result.clone())
        .await;
    assert_eq!(response.await.expect("callback"), Ok(result));
    assert_eq!(pending(&outgoing).await, 0);
}

#[tokio::test]
async fn foreign_and_unclaimed_calls_keep_subscriber_routing_and_replay() {
    let (outgoing, mut messages) = sender_with(&[OWNER, SUBSCRIBER]).await;
    outgoing
        .claim_dynamic_tool_namespaces(OWNER, &namespaces())
        .await
        .expect("claim");
    let thread_id = ThreadId::new();

    for namespace in [Some("other"), None] {
        let (id, response) = outgoing
            .send_request_to_connections(
                Some(&[SUBSCRIBER]),
                tool_call(thread_id, namespace),
                Some(thread_id),
            )
            .await;
        assert_eq!(recipient(messages.recv().await), Some(SUBSCRIBER));
        assert_eq!(
            outgoing.pending_requests_for_thread(thread_id).await.len(),
            1
        );
        outgoing
            .notify_client_error(SUBSCRIBER, id, internal_error("declined"))
            .await;
        assert!(matches!(response.await, Ok(Err(_))));
    }
}

#[tokio::test]
async fn without_a_claim_the_namespace_keeps_legacy_routing() {
    let (outgoing, mut messages) = sender_with(&[OWNER, SUBSCRIBER]).await;
    let thread_id = ThreadId::new();

    let (_id, _response) = outgoing
        .send_request_to_connections(
            Some(&[SUBSCRIBER]),
            tool_call(thread_id, Some("remotecoder")),
            Some(thread_id),
        )
        .await;

    assert_eq!(recipient(messages.recv().await), Some(SUBSCRIBER));
    assert_eq!(
        outgoing.pending_requests_for_thread(thread_id).await.len(),
        1
    );
}

#[tokio::test]
async fn owner_loss_reports_outcome_unknown_and_leaves_nothing_to_replay() {
    let (outgoing, mut messages) = sender_with(&[OWNER, SUBSCRIBER]).await;
    outgoing
        .claim_dynamic_tool_namespaces(OWNER, &namespaces())
        .await
        .expect("claim");
    let thread_id = ThreadId::new();
    let (id, response) = outgoing
        .send_request_to_connections(
            Some(&[SUBSCRIBER]),
            tool_call(thread_id, Some("remotecoder")),
            Some(thread_id),
        )
        .await;
    assert_eq!(recipient(messages.recv().await), Some(OWNER));

    outgoing.connection_closed(OWNER).await;

    assert_eq!(
        failure_message(response).await,
        delivery_failure_message(&owner_lost_error())
    );
    assert_eq!(pending(&outgoing).await, 0);
    assert!(
        outgoing
            .pending_requests_for_thread(thread_id)
            .await
            .is_empty()
    );
    outgoing
        .notify_client_response(SUBSCRIBER, id, json!({"contentItems": [], "success": true}))
        .await;
    assert!(messages.try_recv().is_err());
}

#[tokio::test]
async fn orphaned_namespaces_fail_at_once_for_connections_that_never_claimed() {
    let (outgoing, mut messages) = sender_with(&[OWNER, SUBSCRIBER]).await;
    outgoing
        .claim_dynamic_tool_namespaces(OWNER, &namespaces())
        .await
        .expect("claim");
    outgoing.connection_closed(OWNER).await;
    let thread_id = ThreadId::new();

    let (_id, response) = outgoing
        .send_request_to_connections(
            Some(&[SUBSCRIBER]),
            tool_call(thread_id, Some("remotecoder")),
            Some(thread_id),
        )
        .await;

    assert_eq!(
        failure_message(response).await,
        delivery_failure_message(&owner_unavailable_error())
    );
    assert!(messages.try_recv().is_err());
    assert_eq!(pending(&outgoing).await, 0);
}

#[tokio::test]
async fn a_live_owner_is_never_replaced_but_a_lost_one_can_be_reclaimed() {
    let (outgoing, mut messages) = sender_with(&[OWNER, SUBSCRIBER, SUCCESSOR]).await;
    outgoing
        .claim_dynamic_tool_namespaces(OWNER, &namespaces())
        .await
        .expect("claim");
    outgoing
        .claim_dynamic_tool_namespaces(OWNER, &namespaces())
        .await
        .expect("the owner may repeat its claim");

    let refusal = outgoing
        .claim_dynamic_tool_namespaces(SUCCESSOR, &["other".to_string(), "remotecoder".to_string()])
        .await
        .expect_err("a second owner is refused");
    assert_eq!(refusal.code, INVALID_REQUEST_ERROR_CODE);
    assert_eq!(
        refusal.data,
        Some(json!({"reason": "dynamicToolNamespaceOwned", "namespace": "remotecoder"}))
    );
    let thread_id = ThreadId::new();
    let (_id, _response) = outgoing
        .send_request_to_connections(
            Some(&[SUBSCRIBER]),
            tool_call(thread_id, Some("other")),
            Some(thread_id),
        )
        .await;
    assert_eq!(recipient(messages.recv().await), Some(SUBSCRIBER));

    outgoing.connection_closed(OWNER).await;
    outgoing
        .claim_dynamic_tool_namespaces(SUCCESSOR, &namespaces())
        .await
        .expect("reclaim after the owner disconnected");
    let (_id, _response) = outgoing
        .send_request_to_connections(
            Some(&[SUBSCRIBER]),
            tool_call(thread_id, Some("remotecoder")),
            Some(thread_id),
        )
        .await;
    assert_eq!(recipient(messages.recv().await), Some(SUCCESSOR));
}

#[tokio::test]
async fn claims_need_a_live_connection_and_a_namespace() {
    let (outgoing, _messages) = sender_with(&[OWNER]).await;

    for invalid in [Vec::new(), vec![String::new()]] {
        let error = outgoing
            .claim_dynamic_tool_namespaces(OWNER, &invalid)
            .await
            .expect_err("invalid namespaces");
        assert_eq!(error.code, INVALID_PARAMS_ERROR_CODE);
    }
    outgoing.connection_closed(OWNER).await;
    assert!(
        outgoing
            .claim_dynamic_tool_namespaces(OWNER, &namespaces())
            .await
            .is_err()
    );
    outgoing.connection_initialized(SUCCESSOR).await;
    outgoing
        .claim_dynamic_tool_namespaces(SUCCESSOR, &namespaces())
        .await
        .expect("a refused closing claim leaves the namespace claimable");
}

#[tokio::test]
async fn owner_loss_during_registration_never_delivers_or_parks_the_call() {
    let (outgoing, mut messages) = sender_with(&[OWNER]).await;
    outgoing
        .claim_dynamic_tool_namespaces(OWNER, &namespaces())
        .await
        .expect("claim");
    let thread_id = ThreadId::new();
    let mut registration = std::pin::pin!(outgoing.send_request_to_connections(
        Some(&[]),
        tool_call(thread_id, Some("remotecoder")),
        Some(thread_id),
    ));
    let mut disconnect = std::pin::pin!(outgoing.connection_closed(OWNER));
    {
        let _callbacks = outgoing.request_id_to_callback.lock().await;
        let mut context = Context::from_waker(Waker::noop());
        assert!(registration.as_mut().poll(&mut context).is_pending());
        assert!(disconnect.as_mut().poll(&mut context).is_pending());
    }
    let ((_, response), ()) = tokio::join!(registration, disconnect);

    assert!(failure_message(response).await.is_some());
    assert!(messages.try_recv().is_err());
    assert_eq!(pending(&outgoing).await, 0);
}

#[tokio::test]
async fn completing_the_core_item_retires_only_the_owned_call() {
    let (outgoing, mut messages) = sender_with(&[OWNER, SUBSCRIBER]).await;
    let outgoing = Arc::new(outgoing);
    let thread_id = ThreadId::new();
    let unsubscribed = ThreadScopedOutgoingMessageSender::new(
        Arc::clone(&outgoing),
        ThreadRecipients {
            requests: Vec::new(),
            notifications: Vec::new(),
        },
        thread_id,
    );
    let (_legacy_id, _legacy) = outgoing
        .send_request_to_connections(
            Some(&[SUBSCRIBER]),
            tool_call(thread_id, Some("other")),
            Some(thread_id),
        )
        .await;
    assert_eq!(recipient(messages.recv().await), Some(SUBSCRIBER));
    outgoing
        .claim_dynamic_tool_namespaces(OWNER, &namespaces())
        .await
        .expect("claim");
    let (id, response) = unsubscribed
        .send_request(tool_call(thread_id, Some("remotecoder")))
        .await;
    assert_eq!(recipient(messages.recv().await), Some(OWNER));

    unsubscribed.retire_owned_dynamic_tool_call("call-1").await;

    assert_eq!(
        response.await.expect("callback"),
        Err(turn_transition_error())
    );
    outgoing
        .notify_client_response(OWNER, id, json!({"contentItems": [], "success": true}))
        .await;
    assert_eq!(pending(&outgoing).await, 1);
    assert_eq!(
        outgoing.pending_requests_for_thread(thread_id).await.len(),
        1
    );
}

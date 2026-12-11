// Modified by Emil Eberhard for RemoteCoder; see REMOTECODER_MODIFICATIONS.md.
//! Voice startup, shutdown, and retry maintain one active owned session.

use super::super::session_lock::SessionLock;
use super::*;
use crate::app_event::RealtimeWebrtcStartupFailure;
use pretty_assertions::assert_eq;

#[tokio::test]
async fn voice_cannot_start_in_a_side_conversation() {
    let (mut chat, _sender, mut events, mut ops) = make_chatwidget_manual_with_sender().await;
    chat.set_side_conversation_active(/*active*/ true);

    chat.toggle_realtime_conversation();

    commit_realtime_history_events(&mut chat, &mut events);
    let Ok(AppEvent::InsertHistoryCell(cell)) = events.try_recv() else {
        panic!("voice should report that side conversations are unsupported");
    };
    assert!(
        cell.display_lines(/*width*/ 80)
            .iter()
            .any(|line| line.to_string().contains("side conversations"))
    );
    assert!(ops.try_recv().is_err());
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Inactive
    );
}

#[tokio::test]
async fn mute_during_startup_is_saved_before_the_offer_handle_exists() {
    let (mut chat, _sender, mut events, _ops) = make_chatwidget_manual_with_sender().await;
    chat.realtime_conversation.phase = RealtimeConversationPhase::Starting;
    chat.realtime_conversation.thread_id = Some(ThreadId::new());

    chat.toggle_realtime_microphone();
    assert!(chat.realtime_conversation.microphone_muted);
    assert!(events.try_recv().is_err());

    chat.toggle_realtime_microphone();
    assert!(!chat.realtime_conversation.microphone_muted);
    assert!(events.try_recv().is_err());
}

#[tokio::test]
async fn voice_cannot_start_on_a_parent_owned_thread() {
    let (mut chat, _sender, mut events, _ops) = make_chatwidget_manual_with_sender().await;
    chat.blocks_direct_input = true;

    chat.toggle_realtime_conversation();

    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Inactive
    );
    assert!(matches!(
        events.try_recv(),
        Ok(AppEvent::InsertHistoryCell(_))
    ));
}

#[tokio::test]
async fn stopping_while_the_offer_is_pending_resets_the_session() {
    let (mut chat, sender, mut events, _ops) = make_chatwidget_manual_with_sender().await;
    let (abort, _registration) = AbortHandle::new_pair();
    let observed_abort = abort.clone();
    chat.realtime_conversation.phase = RealtimeConversationPhase::Starting;
    chat.realtime_conversation.startup_abort = Some(abort);

    let (mut restored, _, _, mut ops) = make_chatwidget_manual_with_sender().await;
    let callback = chat.app_event_tx.clone();
    chat.park_voice();
    callback.send(AppEvent::ResetTranscriptForThreadSwitch);
    assert!(events.try_recv().is_err());
    callback.send(AppEvent::RefreshRateLimits {
        origin: crate::app_event::RateLimitRefreshOrigin::Recovery,
    });
    assert!(matches!(
        events.try_recv(),
        Ok(AppEvent::RefreshRateLimits {
            origin: crate::app_event::RateLimitRefreshOrigin::Recovery
        })
    ));
    sender.send(AppEvent::ResetTranscriptForThreadSwitch);
    assert!(events.try_recv().is_ok());
    restored.resume_background_voice(&mut chat);
    drop(chat);
    assert!(!observed_abort.is_aborted());
    restored.stop_realtime_conversation();

    assert_eq!(
        (
            restored.realtime_conversation.phase,
            ops.try_recv().ok(),
            observed_abort.is_aborted(),
        ),
        (RealtimeConversationPhase::Inactive, None, true)
    );
}

#[tokio::test]
async fn resetting_pending_voice_aborts_without_reporting_a_backend_session() {
    let (mut chat, _sender, _events, _ops) = make_chatwidget_manual_with_sender().await;
    let (abort, _registration) = AbortHandle::new_pair();
    let observed_abort = abort.clone();
    chat.realtime_conversation.phase = RealtimeConversationPhase::Starting;
    chat.realtime_conversation.thread_id = Some(ThreadId::new());
    chat.realtime_conversation.startup_abort = Some(abort);

    assert_eq!(
        (
            chat.reset_realtime_conversation(),
            chat.realtime_conversation.phase,
            observed_abort.is_aborted(),
        ),
        (None, RealtimeConversationPhase::Inactive, true)
    );
}

#[tokio::test]
async fn audio_failure_cancels_pending_voice_and_reports_the_device_error() {
    let (mut chat, _sender, mut events, _ops) = make_chatwidget_manual_with_sender().await;
    let (abort, _registration) = AbortHandle::new_pair();
    let observed_abort = abort.clone();
    chat.realtime_conversation.phase = RealtimeConversationPhase::Starting;
    chat.realtime_conversation.startup_abort = Some(abort);

    chat.on_realtime_error(
        "speaker stream failed: device disconnected".to_string(),
        RealtimeFailureCause::AudioSession,
    );

    commit_realtime_history_events(&mut chat, &mut events);
    let cell = std::iter::from_fn(|| events.try_recv().ok())
        .find_map(|event| match event {
            AppEvent::InsertHistoryCell(cell) => Some(cell),
            _ => None,
        })
        .expect("voice should report the speaker failure");
    assert!(
        cell.display_lines(/*width*/ 80)
            .iter()
            .any(|line| line.to_string().contains("device disconnected"))
    );
    assert_eq!(
        (
            chat.realtime_conversation.phase,
            observed_abort.is_aborted()
        ),
        (RealtimeConversationPhase::Inactive, true)
    );
}

#[tokio::test]
async fn voice_waits_for_the_previous_session_to_close_before_restarting() {
    let (mut chat, _sender, _events, _ops) = make_chatwidget_manual_with_sender().await;
    chat.realtime_conversation.phase = RealtimeConversationPhase::Stopping;

    chat.toggle_realtime_conversation();
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Stopping
    );

    chat.on_realtime_conversation_closed(/*reason*/ Some("requested".into()), false);
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Inactive
    );
}

#[tokio::test]
async fn canceled_offer_is_ignored_after_a_new_start_attempt() {
    let (mut chat, _sender, mut events, _ops) = make_chatwidget_manual_with_sender().await;
    chat.realtime_conversation.phase = RealtimeConversationPhase::Starting;
    chat.realtime_conversation.attempt_id = 2;

    chat.on_realtime_webrtc_offer_created(
        ThreadId::new(),
        /*attempt_id*/ 1,
        Err(RealtimeWebrtcStartupFailure {
            message: "superseded failure".into(),
            cause: codex_realtime_webrtc::ConnectionError::Failed,
        }),
    );

    assert_eq!(
        (
            chat.realtime_conversation.phase,
            chat.realtime_conversation.attempt_id,
            events.try_recv().is_err()
        ),
        (RealtimeConversationPhase::Starting, 2, true)
    );
}

#[tokio::test]
async fn voice_startup_failure_preserves_the_specific_error() {
    let (mut chat, _sender, mut events, _ops) = make_chatwidget_manual_with_sender().await;
    chat.realtime_conversation.phase = RealtimeConversationPhase::Starting;
    chat.realtime_conversation.attempt_id = 1;

    chat.on_realtime_webrtc_offer_created(
        ThreadId::new(),
        /*attempt_id*/ 1,
        Err(RealtimeWebrtcStartupFailure {
            message: "voice package unavailable".into(),
            cause: codex_realtime_webrtc::ConnectionError::Failed,
        }),
    );

    commit_realtime_history_events(&mut chat, &mut events);
    let cell = std::iter::from_fn(|| events.try_recv().ok())
        .find_map(|event| match event {
            AppEvent::InsertHistoryCell(cell) => Some(cell),
            _ => None,
        })
        .expect("voice should report the startup failure");
    insta::assert_snapshot!(
        cell.display_lines(/*width*/ 80)
            .into_iter()
            .map(|line| line.to_string())
            .collect::<Vec<_>>()
            .join("\n"),
        @"■ Failed to start voice mode: voice package unavailable"
    );
}

#[tokio::test]
async fn voice_becomes_active_only_after_backend_and_current_peer_are_ready() {
    let (mut chat, _sender, mut events, _ops) = make_chatwidget_manual_with_sender().await;
    chat.realtime_conversation.phase = RealtimeConversationPhase::Starting;
    chat.realtime_conversation.attempt_id = 2;

    chat.on_realtime_webrtc_connected(/*attempt_id*/ 1, Ok(()));
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Starting
    );

    chat.on_realtime_webrtc_connected(/*attempt_id*/ 2, Ok(()));
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Starting
    );

    chat.on_realtime_conversation_started();
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Active
    );
    commit_realtime_history_events(&mut chat, &mut events);
    let Ok(AppEvent::InsertHistoryCell(cell)) = events.try_recv() else {
        panic!("voice start should insert its history banner");
    };
    insta::assert_snapshot!(
        "voice_start_banner",
        cell.display_lines(/*width*/ 80)
            .into_iter()
            .map(|line| line.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[tokio::test]
async fn normal_voice_close_renders_the_ended_message() {
    let (mut chat, _sender, mut events, _ops) = make_chatwidget_manual_with_sender().await;
    activate_voice(&mut chat);
    while events.try_recv().is_ok() {}

    chat.on_realtime_conversation_closed(Some("transport_closed".into()), false);

    commit_realtime_history_events(&mut chat, &mut events);
    let rendered = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            AppEvent::InsertHistoryCell(cell) => Some(
                cell.display_lines(/*width*/ 80)
                    .into_iter()
                    .map(|line| line.to_string())
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!("voice_ended_message", rendered);
}

#[tokio::test]
async fn voice_waits_for_peer_when_backend_starts_first() {
    let (mut chat, _sender, _events, _ops) = make_chatwidget_manual_with_sender().await;
    chat.realtime_conversation.phase = RealtimeConversationPhase::Starting;
    chat.realtime_conversation.attempt_id = 2;

    chat.on_realtime_conversation_started();
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Starting
    );

    chat.on_realtime_webrtc_connected(/*attempt_id*/ 2, Ok(()));
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Active
    );
}

#[tokio::test]
async fn startup_retry_waits_for_closed_then_uses_a_fresh_attempt_and_preserves_mute() {
    let (mut chat, _sender, mut events, mut ops) = make_chatwidget_manual_with_sender().await;
    let thread_id = activate_voice(&mut chat);
    chat.realtime_conversation.phase = RealtimeConversationPhase::Starting;
    chat.realtime_conversation.attempt_id = 0;
    chat.realtime_conversation.microphone_muted = true;
    chat.on_realtime_webrtc_connected(
        /*attempt_id*/ 0,
        Err(codex_realtime_webrtc::ConnectionError::NegotiationTimedOut),
    );
    assert!(
        matches!(ops.try_recv().unwrap(), AppCommand::RealtimeConversationStop { thread_id: id } if id == thread_id)
    );
    assert_eq!(
        (
            chat.realtime_conversation.phase,
            chat.realtime_conversation.startup_retry
        ),
        (
            RealtimeConversationPhase::Stopping,
            super::super::StartupRetry::WaitingForStop
        )
    );
    assert!(ops.try_recv().is_err());
    let mut rendered = Vec::new();
    commit_realtime_history_events(&mut chat, &mut events);
    while let Ok(event) = events.try_recv() {
        if let AppEvent::InsertHistoryCell(cell) = event {
            rendered.extend(
                cell.display_lines(/*width*/ 80)
                    .into_iter()
                    .map(|line| line.to_string()),
            );
        }
    }
    insta::assert_snapshot!("voice_startup_retry", rendered.join("\n"));
    chat.on_realtime_conversation_closed(Some("transport_closed".into()), false);
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Stopping
    );
    assert_eq!(chat.realtime_conversation.attempt_id, 0);
    chat.on_realtime_conversation_closed(Some("requested".into()), false);
    let new_attempt = chat.realtime_conversation.attempt_id;
    assert_ne!(new_attempt, 0);
    assert_eq!(
        (
            chat.realtime_conversation.phase,
            chat.realtime_conversation.startup_retry,
            chat.realtime_conversation.microphone_muted
        ),
        (
            RealtimeConversationPhase::Starting,
            super::super::StartupRetry::Used,
            true
        )
    );
    // A completion from the first attempt cannot finish or fail the retry.
    chat.on_realtime_webrtc_connected(
        /*attempt_id*/ 0,
        Err(codex_realtime_webrtc::ConnectionError::NegotiationTimedOut),
    );
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Starting
    );
    chat.on_realtime_webrtc_connected(new_attempt, Ok(()));
    chat.on_realtime_conversation_started();
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Active
    );
    chat.reset_realtime_conversation();
}

#[tokio::test]
async fn startup_retry_is_cancelled_while_waiting_for_backend_close() {
    let (mut chat, _sender, _events, _ops) = make_chatwidget_manual_with_sender().await;
    activate_voice(&mut chat);
    chat.realtime_conversation.phase = RealtimeConversationPhase::Starting;
    chat.on_realtime_webrtc_connected(
        /*attempt_id*/ 0,
        Err(codex_realtime_webrtc::ConnectionError::NegotiationTimedOut),
    );
    chat.toggle_realtime_conversation();
    chat.on_realtime_conversation_closed(Some("transport_closed".into()), false);
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Stopping
    );
    chat.on_realtime_conversation_closed(Some("requested".into()), false);
    assert_eq!(
        (
            chat.realtime_conversation.phase,
            chat.realtime_conversation.attempt_id
        ),
        (RealtimeConversationPhase::Inactive, 0)
    );
}

fn watch_session_lock(
    chat: &ChatWidget,
    thread_id: ThreadId,
) -> (SessionLock, tokio::sync::oneshot::Sender<()>) {
    let (activate, activated) = tokio::sync::oneshot::channel();
    let observer = SessionLock::observe(thread_id, chat.app_event_tx.clone(), async {
        Ok(Box::pin(async { Ok(activated.await?) }) as crate::session_lock::Activation)
    });
    (observer, activate)
}

#[tokio::test]
async fn already_locked_session_prevents_microphone_startup() {
    let (chat, _, _events, _ops) = make_chatwidget_manual_with_sender().await;
    let observer = SessionLock::observe(ThreadId::new(), chat.app_event_tx.clone(), async {
        Ok(Box::pin(async { Ok(()) }) as crate::session_lock::Activation)
    });
    let (opened, microphone) = tokio::sync::oneshot::channel();
    let abort = observer.start_media(move |_| {
        let _ = opened.send(());
    });
    assert!(microphone.await.is_err());
    assert!(abort.is_aborted());
}

#[tokio::test]
async fn session_lock_stops_a_parked_call_and_ignores_its_late_notice_after_restart() {
    let (mut chat, _, mut events, mut ops) = make_chatwidget_manual_with_sender().await;
    let thread_id = activate_voice(&mut chat);
    let (observer, activate) = watch_session_lock(&chat, thread_id);
    let (opened, microphone) = tokio::sync::oneshot::channel();
    observer.start_media(move |registration| {
        let _ = opened.send(registration);
    });
    chat.realtime_conversation.session_lock = Some(observer);
    let microphone =
        futures::future::Abortable::new(std::future::pending::<()>(), microphone.await.unwrap());
    chat.park_voice();
    activate.send(()).unwrap();
    // Media shuts down even before the UI dispatches the notice to the parked widget.
    assert!(microphone.await.is_err());
    let event = events.recv().await.unwrap();
    assert!(
        matches!(event, AppEvent::RealtimeSessionLockStopped { thread_id: owner } if owner == thread_id)
    );
    chat.stop_if_session_locked();
    assert_eq!(
        (chat.realtime_conversation.phase, ops.try_recv().ok()),
        (
            RealtimeConversationPhase::Inactive,
            Some(AppCommand::RealtimeConversationStop { thread_id })
        )
    );
    assert!(
        std::iter::from_fn(|| events.try_recv().ok()).any(|event| matches!(
            event, AppEvent::BackgroundVoiceError { thread_id: owner, message: reason }
            if owner == thread_id && reason.contains("session locked")
        ))
    );

    chat.start_realtime_conversation(thread_id);
    chat.stop_if_session_locked();
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Starting
    );
    chat.reset_realtime_conversation();
}

#[tokio::test]
async fn session_lock_during_retry_cleanup_keeps_the_microphone_off() {
    let (mut chat, _, mut events, mut ops) = make_chatwidget_manual_with_sender().await;
    let thread_id = activate_voice(&mut chat);
    let first_attempt = chat.realtime_conversation.attempt_id;
    let (observer, activate) = watch_session_lock(&chat, thread_id);
    chat.realtime_conversation.session_lock = Some(observer);
    chat.realtime_conversation.phase = RealtimeConversationPhase::Starting;
    chat.on_realtime_webrtc_connected(
        first_attempt,
        Err(codex_realtime_webrtc::ConnectionError::NegotiationTimedOut),
    );
    assert_eq!(
        ops.try_recv().unwrap(),
        AppCommand::RealtimeConversationStop { thread_id }
    );
    activate.send(()).unwrap();
    while !matches!(
        events.recv().await.unwrap(),
        AppEvent::RealtimeSessionLockStopped { .. }
    ) {}
    // The close response can overtake dispatch of the queued session-lock event.
    chat.on_realtime_conversation_closed(Some("requested".into()), false);
    chat.stop_if_session_locked();
    assert_eq!(
        (
            chat.realtime_conversation.phase,
            chat.realtime_conversation.attempt_id
        ),
        (RealtimeConversationPhase::Inactive, first_attempt)
    );
    assert!(ops.try_recv().is_err());
    commit_realtime_history_events(&mut chat, &mut events);
    let rendered = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            AppEvent::InsertHistoryCell(cell) => Some(cell.display_lines(/*width*/ 80)),
            _ => None,
        })
        .flatten()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!("voice_session_lock_stop", rendered);
}

#[tokio::test]
async fn startup_transport_close_before_peer_timeout_retries_once_and_ignores_old_result() {
    let (mut chat, _sender, mut events, mut ops) = make_chatwidget_manual_with_sender().await;
    activate_voice(&mut chat);
    chat.realtime_conversation.phase = RealtimeConversationPhase::Starting;
    chat.realtime_conversation.attempt_id = 0;
    // The close can also overtake the backend's started notification.
    chat.realtime_conversation.backend_started = false;
    chat.realtime_conversation.microphone_muted = true;

    chat.on_realtime_conversation_closed(Some("transport_closed".into()), false);
    let retry_attempt = chat.realtime_conversation.attempt_id;
    assert_ne!(retry_attempt, 0);
    assert_eq!(
        (
            chat.realtime_conversation.phase,
            chat.realtime_conversation.startup_retry,
            chat.realtime_conversation.microphone_muted,
        ),
        (
            RealtimeConversationPhase::Starting,
            super::super::StartupRetry::Used,
            true,
        )
    );
    assert!(
        ops.try_recv().is_err(),
        "closed backend needs no extra stop"
    );
    commit_realtime_history_events(&mut chat, &mut events);
    let rendered = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            AppEvent::InsertHistoryCell(cell) => Some(
                cell.display_lines(/*width*/ 80)
                    .into_iter()
                    .map(|line| line.to_string())
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!("voice_startup_transport_close_retry", rendered);

    chat.on_realtime_webrtc_connected(
        /*attempt_id*/ 0,
        Err(codex_realtime_webrtc::ConnectionError::NegotiationTimedOut),
    );
    assert_eq!(
        (
            chat.realtime_conversation.phase,
            chat.realtime_conversation.attempt_id
        ),
        (RealtimeConversationPhase::Starting, retry_attempt)
    );
    chat.on_realtime_conversation_started();
    chat.on_realtime_webrtc_connected(retry_attempt, Ok(()));
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Active
    );
    chat.on_realtime_conversation_closed(Some("transport_closed".into()), false);
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Inactive
    );
    assert!(ops.try_recv().is_err(), "retry budget must be used");
}

#[tokio::test]
async fn startup_retry_never_retries_twice_or_retries_other_errors_or_active_sessions() {
    for (phase, budget, error) in [
        (
            RealtimeConversationPhase::Starting,
            super::super::StartupRetry::Used,
            codex_realtime_webrtc::ConnectionError::NegotiationTimedOut,
        ),
        (
            RealtimeConversationPhase::Starting,
            super::super::StartupRetry::Available,
            codex_realtime_webrtc::ConnectionError::Failed,
        ),
        (
            RealtimeConversationPhase::Active,
            super::super::StartupRetry::Available,
            codex_realtime_webrtc::ConnectionError::NegotiationTimedOut,
        ),
    ] {
        let (mut chat, _sender, _events, mut ops) = make_chatwidget_manual_with_sender().await;
        let thread_id = activate_voice(&mut chat);
        chat.realtime_conversation.phase = phase;
        chat.realtime_conversation.startup_retry = budget;
        chat.on_realtime_webrtc_connected(/*attempt_id*/ 0, Err(error));
        assert_ne!(
            chat.realtime_conversation.startup_retry,
            super::super::StartupRetry::WaitingForStop
        );
        if phase == RealtimeConversationPhase::Starting {
            assert!(matches!(
                ops.try_recv(),
                Ok(AppCommand::RealtimeConversationStop { thread_id: stopped }) if stopped == thread_id
            ));
        }
        assert!(ops.try_recv().is_err(), "no retry may be queued");
    }
}

#[tokio::test]
async fn failure_cleanup_does_not_attribute_stop_to_the_user() {
    let (mut chat, _sender, mut events, _ops) = make_chatwidget_manual_with_sender().await;
    // A local failure initiates backend cleanup; its acknowledgement is still "requested".
    chat.realtime_conversation.phase = RealtimeConversationPhase::Stopping;
    chat.realtime_conversation.failure_recorded = true;
    chat.on_realtime_error(
        format!(
            "Failed to connect voice mode: {}",
            codex_realtime_webrtc::ConnectionError::AudioDevices
        ),
        RealtimeFailureCause::AudioDevices,
    );
    chat.on_realtime_conversation_closed(Some("requested".into()), false);
    assert_eq!(
        chat.realtime_conversation.phase,
        RealtimeConversationPhase::Inactive
    );
    commit_realtime_history_events(&mut chat, &mut events);
    let rendered = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            AppEvent::InsertHistoryCell(cell) => Some(
                cell.display_lines(/*width*/ 80)
                    .into_iter()
                    .map(|line| line.to_string())
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!("voice_device_failure_cleanup", rendered);
}

#[tokio::test]
async fn provider_error_keeps_voice_active_and_does_not_finish_the_caller() {
    for assistant_first in [true, false] {
        let (mut chat, _sender, _events, mut ops) = make_chatwidget_manual_with_sender().await;
        activate_voice(&mut chat);
        let parts = if assistant_first {
            [("assistant", "interrupted"), ("user", "caller continues")]
        } else {
            [("user", "caller continues"), ("assistant", "interrupted")]
        };
        for (role, text) in parts {
            chat.on_realtime_transcript_delta(role.into(), text.into());
        }
        chat.realtime_conversation
            .pending_speech
            .push_back(super::super::PendingRealtimeSpeech {
                state: super::super::PendingSpeechState::Accepted,
                captioned: false,
                input_generation: chat.realtime_conversation.input_generation,
                thread_id: chat.thread_id().unwrap(),
                turn_id: "interrupted-turn".to_string(),
                item: agent_item(
                    "interrupted-answer",
                    "interrupted",
                    Some(MessagePhase::FinalAnswer),
                ),
            });
        chat.realtime_conversation.assistant_transcript_generation =
            Some(chat.realtime_conversation.input_generation);
        chat.realtime_conversation
            .assistant_caption_started_after_speech_queue = true;
        chat.handle_server_notification(
            ServerNotification::ThreadRealtimeError(
                codex_app_server_protocol::ThreadRealtimeErrorNotification {
                    thread_id: chat.thread_id().unwrap().to_string(),
                    message: "provider declined output".into(),
                    terminal: Some(false),
                    provider_error: None,
                },
            ),
            None,
        );
        assert_eq!(
            chat.realtime_conversation.phase,
            RealtimeConversationPhase::Active
        );
        assert!(!chat.realtime_conversation.failure_recorded);
        assert_eq!(
            chat.realtime_conversation.transcript_role.as_deref(),
            Some("user")
        );
        assert_eq!(chat.realtime_conversation.transcript, "caller continues");
        assert!(chat.realtime_conversation.interleaved_transcript.is_none());
        assert!(
            chat.realtime_conversation
                .accepted_transcripts
                .iter()
                .any(|record| record.role == "assistant" && record.text == "interrupted")
        );
        assert_eq!(chat.realtime_conversation.pending_speech.len(), 1);
        assert!(!chat.realtime_conversation.pending_speech[0].captioned);
        assert!(ops.try_recv().is_err());
        chat.on_realtime_transcript_done("assistant".into(), "a different final".into());
        assert_eq!(chat.realtime_conversation.accepted_transcripts.len(), 1);
        assert_eq!(chat.realtime_conversation.transcript, "caller continues");
        assert_eq!(chat.realtime_conversation.pending_speech.len(), 1);
        assert!(!chat.realtime_conversation.pending_speech[0].captioned);
        chat.on_realtime_transcript_delta("assistant".into(), "independent answer".into());
        assert_eq!(chat.realtime_conversation.transcript, "independent answer");
        assert_eq!(
            chat.realtime_conversation.interleaved_transcript,
            Some(("user".into(), "caller continues".into()))
        );
        chat.on_realtime_transcript_done("assistant".into(), "independent answer".into());
        assert_eq!(chat.realtime_conversation.accepted_transcripts.len(), 2);
        assert!(!chat.realtime_conversation.pending_speech[0].captioned);
        chat.reset_realtime_conversation();
    }
}

#[tokio::test]
async fn provider_close_during_startup_cleanup_cancels_retry() {
    for phase in [
        RealtimeConversationPhase::Starting,
        RealtimeConversationPhase::Stopping,
    ] {
        for reason in [
            Some("content"),
            Some("future_reason"),
            Some("requested"),
            Some("transport_closed"),
            Some("error"),
            None,
        ] {
            let (mut chat, _sender, _events, mut ops) = make_chatwidget_manual_with_sender().await;
            activate_voice(&mut chat);
            chat.realtime_conversation.phase = phase;
            chat.realtime_conversation.startup_retry =
                if phase == RealtimeConversationPhase::Starting {
                    super::super::StartupRetry::Available
                } else {
                    super::super::StartupRetry::WaitingForStop
                };
            chat.handle_server_notification(
                ServerNotification::ThreadRealtimeClosed(
                    codex_app_server_protocol::ThreadRealtimeClosedNotification {
                        thread_id: chat.thread_id().unwrap().to_string(),
                        reason: reason.map(str::to_owned),
                        provider_closed: Some(true),
                    },
                ),
                None,
            );
            assert_eq!(
                chat.realtime_conversation.phase,
                RealtimeConversationPhase::Inactive
            );
            assert!(ops.try_recv().is_err());
        }
    }
}

#[tokio::test]
async fn provider_error_late_final_is_absorbed_after_reset_and_widget_replay() {
    for replay_widget in [false, true] {
        let (mut chat, _sender, _events, mut ops) = make_chatwidget_manual_with_sender().await;
        activate_voice(&mut chat);
        chat.on_realtime_transcript_delta("assistant".into(), "Hello".into());
        chat.on_realtime_provider_error("invalid request".into());
        chat.reset_realtime_conversation();
        let records = chat.take_realtime_transcript_cells_for_replay();
        if replay_widget {
            let (replacement, _, _, _) = make_chatwidget_manual_with_sender().await;
            chat = replacement;
        }
        chat.restore_realtime_transcript_cells(records);
        chat.on_realtime_transcript_delta("assistant".into(), String::new());
        chat.on_realtime_transcript_done("assistant".into(), "a different final".into());
        assert_eq!(chat.realtime_conversation.accepted_transcripts.len(), 1);
        assert_eq!(
            chat.realtime_conversation.accepted_transcripts[0].text,
            "Hello"
        );
        chat.on_realtime_transcript_delta("assistant".into(), "Hello".into());
        chat.on_realtime_transcript_done("assistant".into(), "Hello".into());
        assert_eq!(chat.realtime_conversation.accepted_transcripts.len(), 2);
        assert!(
            chat.realtime_conversation
                .accepted_transcripts
                .iter()
                .all(|record| record.text == "Hello")
        );
        assert!(ops.try_recv().is_err());
    }
}

#[tokio::test]
async fn provider_error_delta_only_policy_preserves_deltas_for_both_final_orderings() {
    for old_final in [0, 1, 2] {
        let (mut chat, _, _, _) = make_chatwidget_manual_with_sender().await;
        activate_voice(&mut chat);
        chat.on_realtime_transcript_delta("user".into(), "caller continues".into());
        chat.on_realtime_transcript_delta("assistant".into(), "old".into());
        chat.on_realtime_provider_error("invalid request".into());
        chat.on_realtime_provider_error("repeated error".into());
        chat.on_realtime_transcript_delta("assistant".into(), String::new());
        if old_final == 0 {
            chat.on_realtime_transcript_done("assistant".into(), "old".into());
        }
        chat.on_realtime_transcript_delta("assistant".into(), "new".into());
        if old_final == 1 {
            chat.on_realtime_transcript_done("assistant".into(), "old".into());
        }
        for text in [
            "new with final-only revision",
            "new",
            "unavailable final-only output",
        ] {
            chat.on_realtime_transcript_done("assistant".into(), text.into());
        }
        chat.on_realtime_transcript_delta("assistant".into(), "new".into());
        chat.on_realtime_transcript_done("assistant".into(), String::new());
        assert_eq!(
            chat.realtime_conversation
                .accepted_transcripts
                .iter()
                .map(|record| record.text.as_str())
                .collect::<Vec<_>>(),
            vec!["old", "new", "new"]
        );
        assert_eq!(
            chat.realtime_conversation.transcript_role.as_deref(),
            Some("user")
        );
        assert_eq!(chat.realtime_conversation.transcript, "caller continues");
        chat.on_realtime_transcript_delta("assistant".into(), "pending at local stop".into());
        chat.finish_realtime_partial_transcripts();
        assert_eq!(
            chat.realtime_conversation
                .accepted_transcripts
                .iter()
                .filter(|record| record.role == "assistant")
                .map(|record| record.text.as_str())
                .collect::<Vec<_>>(),
            vec!["old", "new", "new", "pending at local stop"]
        );
        chat.reset_realtime_conversation();
    }
}

#[tokio::test]
async fn provider_error_policy_survives_committed_output_replay_and_caption_eviction() {
    let (mut chat, _, _, _) = make_chatwidget_manual_with_sender().await;
    activate_voice(&mut chat);
    chat.on_realtime_transcript_delta("assistant".into(), "old".into());
    chat.finish_realtime_partial_transcripts();
    chat.reset_realtime_conversation();
    let mut replay = chat.take_realtime_transcript_cells_for_replay();
    replay.records.clear();
    let (mut replacement, _, _, _) = make_chatwidget_manual_with_sender().await;
    replacement.restore_realtime_transcript_cells(replay);
    replacement.on_realtime_provider_error("invalid request".into());
    replacement
        .on_realtime_transcript_done("assistant".into(), "unavailable final-only output".into());
    assert!(
        replacement
            .realtime_conversation
            .accepted_transcripts
            .is_empty()
    );
    for _ in 0..(super::super::MAX_PENDING_TRANSCRIPT_CELLS + 2) {
        replacement.on_realtime_transcript_delta("assistant".into(), "new".into());
        replacement.on_realtime_transcript_done("assistant".into(), "uncorrelated final".into());
    }
    assert_eq!(
        replacement.realtime_conversation.accepted_transcripts.len(),
        super::super::MAX_PENDING_TRANSCRIPT_CELLS
    );
    let mut replay = replacement.take_realtime_transcript_cells_for_replay();
    replay.records.clear();
    chat.restore_realtime_transcript_cells(replay);
    chat.on_realtime_transcript_done("assistant".into(), "unavailable final-only output".into());
    assert!(chat.realtime_conversation.accepted_transcripts.is_empty());
    chat.on_realtime_transcript_delta("assistant".into(), "old session partial".into());
    chat.on_realtime_conversation_started();
    chat.on_realtime_transcript_done("assistant".into(), "fresh final-only output".into());
    assert_eq!(
        chat.realtime_conversation
            .accepted_transcripts
            .iter()
            .map(|record| record.text.as_str())
            .collect::<Vec<_>>(),
        vec!["old session partial", "fresh final-only output"]
    );
}

#[tokio::test]
async fn provider_error_without_open_partial_keeps_final_only_captions() {
    let (mut chat, _, _, _) = make_chatwidget_manual_with_sender().await;
    activate_voice(&mut chat);
    for _ in 0..2 {
        chat.on_realtime_transcript_delta("assistant".into(), String::new());
        chat.on_realtime_provider_error("invalid request".into());
        chat.on_realtime_transcript_done("assistant".into(), "final-only output".into());
    }
    assert_eq!(chat.realtime_conversation.accepted_transcripts.len(), 2);
    chat.reset_realtime_conversation();
}

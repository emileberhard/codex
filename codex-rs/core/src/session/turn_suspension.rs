// Modified by Emil Eberhard for RemoteCoder; see REMOTECODER_MODIFICATIONS.md.
use super::handlers;
use super::input_queue::PendingInputInFlight;
use super::session::Session;
use super::turn_recording::Recording;
use super::turn_recording::run_hooks_and_record_input_entries;
use crate::state::RunningTask;
use crate::state::TaskKind;
use crate::thread_manager::AgentTreeShutdownFailure;
use codex_protocol::error::CodexErr;
use codex_protocol::error::Result as CodexResult;
use codex_protocol::protocol::Event;
use codex_protocol::protocol::EventMsg;
use codex_protocol::protocol::MultiAgentVersion;
use codex_protocol::turn_input::SuspendTurnOutcome;
use codex_thread_store::PersistContext;
use std::sync::Arc;
use std::time::Duration;
use tracing::warn;

pub(super) async fn suspend_turn_and_shutdown(
    session: &Arc<Session>,
    submission_id: String,
    expected_turn_id: &str,
) -> CodexResult<SuspendTurnOutcome> {
    let runtime = &session.services.local_agent_runtime;
    // Only the hosted root can defer. Tree suspension already fenced its members.
    let hosted_root = |task: &RunningTask| {
        task.turn_context.config.multi_agent_v2.disable_native_tools
            && runtime.suspension_root().is_none()
    };
    let ready = |task: &RunningTask| {
        if !hosted_root(task) {
            return task.kind == TaskKind::Regular;
        }
        // A graceful handoff must also preserve mail the sampler took off the queue.
        task.is_recovery_candidate()
            && task
                .turn_context
                .extension_data
                .get::<PendingInputInFlight>()
                .is_none()
    };
    let hosted_context = {
        let active = session.active_turn.lock().await;
        let Some(task) = active.as_ref().and_then(|turn| turn.task.as_ref()) else {
            return Ok(SuspendTurnOutcome::NotActive);
        };
        if !ready(task) {
            return Ok(SuspendTurnOutcome::UnsupportedTask);
        }
        if task.turn_context.sub_id != expected_turn_id {
            return Ok(SuspendTurnOutcome::TurnChanged {
                actual_turn_id: task.turn_context.sub_id.clone(),
            });
        }
        hosted_root(task).then(|| Arc::clone(&task.turn_context))
    };

    // The process-wide restart fence prevents new descendants. Refuse a parent
    // until every currently active child has been suspended leaf-first.
    if session
        .services
        .local_agent_runtime
        .suspension_root()
        .is_none()
        && session
            .services
            .local_agent_runtime
            .list_active_agent_subtree_thread_ids(session.thread_id)
            .await?
            .len()
            > 1
    {
        return Ok(SuspendTurnOutcome::HasLiveDescendants);
    }

    let live_thread = session
        .live_thread_for_persistence("suspend an unfinished turn")
        .map_err(|error| CodexErr::Fatal(error.to_string()))?;
    // Flush before canceling execution so a persistence failure leaves the original turn running.
    live_thread.flush().await.map_err(|error| {
        CodexErr::Fatal(format!("flush before turn suspension failed: {error}"))
    })?;

    session
        .prepare_accepted_input_restart(expected_turn_id)
        .await?;

    // The flush can yield while the active turn completes or changes. Recheck its
    // kind under the same lock used to remove it.
    let mut turn = {
        let mut active = session.active_turn.lock().await;
        let Some(active_turn) = active.as_ref() else {
            return Ok(SuspendTurnOutcome::NotActive);
        };
        let Some(task) = active_turn.task.as_ref() else {
            return Ok(SuspendTurnOutcome::NotActive);
        };
        if !ready(task)
            || hosted_context
                .as_ref()
                .is_some_and(|context| !Arc::ptr_eq(&task.turn_context, context))
        {
            return Ok(SuspendTurnOutcome::UnsupportedTask);
        }
        if task.turn_context.sub_id != expected_turn_id {
            return Ok(SuspendTurnOutcome::TurnChanged {
                actual_turn_id: task.turn_context.sub_id.clone(),
            });
        }
        let turn = active.take().ok_or_else(|| {
            CodexErr::Fatal("accepted root turn suspension had no running turn".to_string())
        })?;
        // A late reply can wake an idle root while we save the suspended prompt.
        // Close admission before anyone can observe the empty slot.
        session.shutting_down.cancel();
        turn
    };

    let task = turn.task.take().ok_or_else(|| {
        CodexErr::Fatal("accepted turn suspension had no running task".to_string())
    })?;
    let turn_id = task.turn_context.sub_id.clone();
    // A suspended task emits no terminal outcome.
    drop(task.outcome_handoff);
    // Normal shutdown records a terminal turn event, preventing another worker from
    // recovering this turn under its original ID. Cancel the task without that event.
    task.cancellation_token.cancel();
    task.turn_context
        .turn_metadata_state
        .cancel_git_enrichment_task();
    let mut task_handle = task.handle.detach();
    match tokio::time::timeout(
        Duration::from_millis(crate::tasks::GRACEFULL_INTERRUPTION_TIMEOUT_MS),
        &mut task_handle,
    )
    .await
    {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            warn!(thread_id = %session.thread_id, %error, "suspended turn task exited abnormally");
        }
        Err(_) => {
            warn!(
                thread_id = %session.thread_id,
                "suspended turn task did not stop gracefully; aborting it"
            );
            task_handle.abort();
            let _ = task_handle.await;
        }
    }
    session.reconcile_mailbox_before_consumption().await?;
    // Save any initial input the task had not claimed so a new worker can recover the turn.
    let recorded = session
        .record_pending_initial_input(
            &task.turn_context,
            &turn.turn_state,
            /*abort_reason*/ None,
        )
        .await;
    let pending_input = session.input_queue.take_restart_input(&turn).await?;
    run_hooks_and_record_input_entries(
        session,
        &task.turn_context,
        &task.turn_context.capture_current_model_info(),
        /*initial_input*/ None,
        &pending_input,
        Recording::Live(PersistContext::Standard),
    )
    .await?;
    session.input_queue.clear_pending(&turn).await;

    // Stop all producers before flushing their final history and closing its writer.
    // If either persistence step fails, do not report success: the current worker
    // retains ownership until worker-failure recovery can take responsibility.
    handlers::shutdown_session_runtime(session).await;
    live_thread.flush().await.map_err(|error| {
        CodexErr::Fatal(format!("flush after root turn suspension failed: {error}"))
    })?;
    live_thread.shutdown().await.map_err(|error| {
        CodexErr::Fatal(format!("close suspended root turn writer failed: {error}"))
    })?;
    recorded?;
    crate::agent::turn_metrics::record_suspension(&task.turn_context);
    // Announce completion only after extension cleanup and writer closure so a
    // replacement worker cannot write the same thread concurrently.
    session
        .deliver_event_raw(Event {
            id: submission_id,
            msg: EventMsg::ShutdownComplete,
        })
        .await;
    Ok(SuspendTurnOutcome::Suspended { turn_id })
}

pub(super) async fn stop_tree_member(session: &Arc<Session>) -> bool {
    let runtime = &session.services.local_agent_runtime;
    let submission_id = super::new_submission_id();
    if let Some(root) = runtime.suspension_root()
        && session.live_thread().is_some()
        && (root == session.thread_id
            || session
                .multi_agent_version()
                .is_some_and(MultiAgentVersion::uses_v2_runtime)
                && session
                    .state
                    .lock()
                    .await
                    .session_configuration
                    .session_source
                    .get_agent_path()
                    .is_some())
    {
        let active_turn_id = session
            .active_turn
            .lock()
            .await
            .as_ref()
            .and_then(|turn| turn.task.as_ref())
            .map(|task| task.turn_context.sub_id.clone());
        let outcome = match active_turn_id {
            Some(turn_id) => {
                suspend_turn_and_shutdown(session, submission_id.clone(), &turn_id).await
            }
            None => Ok(SuspendTurnOutcome::NotActive),
        };
        match outcome {
            Ok(SuspendTurnOutcome::Suspended { turn_id }) => {
                runtime.record_suspended_turn(session.thread_id, turn_id);
                return true;
            }
            Ok(
                SuspendTurnOutcome::NotActive
                | SuspendTurnOutcome::UnsupportedTask
                | SuspendTurnOutcome::TurnChanged { .. }
                | SuspendTurnOutcome::HasLiveDescendants,
            ) => {}
            Err(error) => {
                runtime.record_shutdown_failure(AgentTreeShutdownFailure::operation_failed(
                    "tree_suspension",
                    "suspend_regular_turn",
                    Some(session.thread_id),
                    "suspension_failed",
                ));
                warn!(thread_id = %session.thread_id, %error, "failed to suspend agent turn");
            }
        }
    }
    handlers::shutdown(session, submission_id).await
}

# RemoteCoder modifications

Copyright 2026 Emil Eberhard. These modifications remain under Apache-2.0.
The following upstream files contain changes for shared app-server lifecycle,
exact recovery, passive history, native agent mail, realtime provider lifecycle,
connection-owned external authentication, captured viewed image snapshots, and
per-thread provider model catalogs. The upstream LICENSE and NOTICE remain
unchanged. Non-comment formats carry the modification notice in a sibling
`.license` file. The listed SQL migrations and generated protocol and config
schema files and test snapshots carry their modification notice here to preserve
deployed migration checksums and generator-owned output bytes.

The managed runtime omits AWS SDK browser-login credentials until its optional
DPoP private-signing dependency has an approved constant-time implementation.
Environment, profile, SSO and credential-process providers remain available.

- `codex-rs/aws-auth/Cargo.toml`

Viewed images are snapshots of the prepared model input, stored once by content
hash under Codex home. The process serializes admissions and evicts by modification
time to stay within 1 GiB and 4,096 snapshots, refreshing dedupe hits and removing
temporary files older than one hour. Forks and copied histories share these paths;
aggregate eviction owns retention, so thread deletion does not remove snapshots.
Capture failures warn and omit the path without changing model-visible output.

A thread may set `provider_model_catalog_json` to a model catalog for its
selected provider. Loading it fills upstream's per-thread `model_catalog`, so
that thread resolves model metadata only from the catalog through its own
provider's catalog factory; models that omit instructions use Codex's default
instructions. A fork that omits its provider keeps the source thread's
provider. A provider's `capabilities.web_search = false` withholds only the
hosted web search tool.
`thread/restart/recover` may carry `config` with only model provider definitions
and `provider_model_catalog_json`, so a fenced replacement can recover a cold
thread whose provider was defined for that thread. It applies only while loading
the thread from storage; the persisted model, provider and permissions stay
authoritative, and any other key is rejected. Input, resume, queue and goal
admission validate the retained route against current managed requirements.
They do not compare it with the host's default provider; request-defined and
retained per-thread routes remain authoritative, including during recovery.
An undefined provider fails rather than falling back to the host default.


Identified inputs use thread-local durable acceptance and exact reserved turn
bindings before execution. The experimental `thread/input/acceptance/read`
reports positive custody and lifecycle evidence; absence is not proof of failed
submission. `thread/input/stop` commits an input-ID fence before acknowledging,
including when the input has not yet been accepted or the thread is unloaded.
`thread/persist` checkpoints the thread's current settings with the empty
rollout, so a thread persisted before its first input resumes with them.
A successful null response can also prove that the durable identified-input
ledger is permanently full, so the absent ID can never be accepted. Queue replay
and history replacement retain those fences and the full ledger. Planned
suspension preserves exact restart authority instead of turning interruption into user Stop.
`daemon/toolContext` resolves current local tool descendants from PID and process
birth identity, without treating provider environment variables as authority.

Local thread lists retain the recorded thread source through both SQLite
and rollout conversion. The shared server uses upstream live projection for
active turns and keeps the bounded observer checkpoint for passive clients.
The interactive terminal uses upstream realtime replay. The fork still needs
exact restart validation and leaf-first suspension, frozen history cursors,
durable unloaded mail, selected service tiers, and provider-specific catalogs
until upstream provides those semantics to existing clients.

Paginated reads project the current rollout before paging and materialize imported
ancestor prefixes when the pager reaches them. Pages satisfied by newer segments
remain available without opening unrelated ancestors. Turn metadata counts only
completed items and uses the completion ordinal to exclude the final answer.

Native agent mail for an unloaded recipient, including a child's result for an
evicted parent, is committed to the recipient's rollout as pending
`InterAgentCommunication` and counts as consumed at that commitment. Upstream
tests that expect such mail to stay unconsumed in memory read the durable record.
An interrupt for a turn Core is running, or one that already ended, takes
upstream's path, which replies when the turn ends or reports no active turn. The
durable accepted-turn stop applies only to accepted turns that are neither
running nor ended.
`thread.extra.serviceTier` reports the thread's selected service tier on every
response and list row, including an intent the current model cannot use until
upstream's catalog normalization resets it. Top-level `serviceTier` keeps
upstream's effective tier.
Durable input acceptances omit unset turn-start options, so an acceptance written
by an older runtime keeps its fingerprint across an upgrade.
Request copies of model-owned instructions replace upstream's file-link guidance
with absolute `file:///` Markdown links; persisted and caller-authored
instructions are unchanged. Context snapshots recognize the rewritten bundled
prompts as model instructions. Snapshots reflect the file-link guidance, including
the switch to an explicit catalog on resume, and the placement of checkpointed
mail before the next environment update.

- `.gitignore`
- `.gitignore.license`
- `AGENTS.md`
- `MODULE.bazel.lock`
- `MODULE.bazel.lock.license`
- `README.md`
- `THIRD_PARTY_NOTICES.md`
- `codex-rs/Cargo.lock`
- `codex-rs/Cargo.lock.license`
- `codex-rs/Cargo.toml`
- `codex-rs/analytics/src/client_tests.rs`
- `codex-rs/analytics/src/tests/suite/reducer_ordering_tests.rs`
- `codex-rs/app-server-client/src/cloud_backend/events.rs`
- `codex-rs/app-server-client/src/cloud_backend/events_tests.rs`
- `codex-rs/app-server-client/src/cloud_backend/realtime_closes.rs`
- `codex-rs/app-server-client/src/cloud_backend/realtime_closes_tests.rs`
- `codex-rs/app-server-client/src/cloud_backend/requests.rs`
- `codex-rs/app-server-daemon/Cargo.toml`
- `codex-rs/app-server-daemon/README.md`
- `codex-rs/app-server-daemon/src/backend/pid.rs`
- `codex-rs/app-server-daemon/src/backend/pid_tests.rs`
- `codex-rs/app-server-daemon/src/client.rs`
- `codex-rs/app-server-daemon/src/lib.rs`
- `codex-rs/app-server-daemon/src/stdio_proxy.rs`
- `codex-rs/app-server-protocol/schema/json/ClientRequest.json`
- `codex-rs/app-server-protocol/schema/json/ServerNotification.json`
- `codex-rs/app-server-protocol/schema/json/codex_app_server_protocol.schemas.json`
- `codex-rs/app-server-protocol/schema/json/codex_app_server_protocol.v2.schemas.json`
- `codex-rs/app-server-protocol/schema/json/v1/InitializeResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/ItemCompletedNotification.json`
- `codex-rs/app-server-protocol/schema/json/v2/ItemDiscardedNotification.json`
- `codex-rs/app-server-protocol/schema/json/v2/ItemStartedNotification.json`
- `codex-rs/app-server-protocol/schema/json/v2/ReviewStartResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadCompactStartIfIdleParams.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadCompactStartIfIdleResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadForkResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadItemsListResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadListResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadMetadataUpdateResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadReadResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadRealtimeClosedNotification.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadRealtimeErrorNotification.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadResumeResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadRevertResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadSearchPartialNotification.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadStartResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadStartedNotification.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadTurnsListResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/ThreadUnarchiveResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/TurnCompletedNotification.json`
- `codex-rs/app-server-protocol/schema/json/v2/TurnStartParams.json`
- `codex-rs/app-server-protocol/schema/json/v2/TurnStartResponse.json`
- `codex-rs/app-server-protocol/schema/json/v2/TurnStartedNotification.json`
- `codex-rs/app-server-protocol/schema/json/v2/TurnSteerParams.json`
- `codex-rs/app-server-protocol/schema/precomputed/app-server-exports-experimental.json.zst`
- `codex-rs/app-server-protocol/schema/precomputed/app-server-exports-experimental.json.zst.license`
- `codex-rs/app-server-protocol/schema/precomputed/app-server-exports-stable.json.zst`
- `codex-rs/app-server-protocol/schema/precomputed/app-server-exports-stable.json.zst.license`
- `codex-rs/app-server-protocol/schema/typescript/ClientRequest.ts`
- `codex-rs/app-server-protocol/schema/typescript/InitializeResponse.ts`
- `codex-rs/app-server-protocol/schema/typescript/ServerNotification.ts`
- `codex-rs/app-server-protocol/schema/typescript/ServerNotificationEnvelope.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/DaemonToolContext.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/DictationAudio.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/DictationDelivery.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/DictationDeliveryMode.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/InputAcceptanceFact.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ItemCompletedNotification.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ItemDiscardedNotification.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ItemStartedNotification.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/LinuxProcessBirth.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/LocalProcessIdentity.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ServerDiagnosticsFileDescriptorLimits.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ServerDiagnosticsProcess.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ServerDiagnosticsResourceLimit.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ThreadCompactStartIfIdleParams.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ThreadCompactStartIfIdleResponse.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ThreadExtra.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ThreadInputAcceptance.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ThreadItem.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ThreadItemEntry.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ThreadListResponse.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ThreadObservationCheckpoint.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ThreadRealtimeClosedNotification.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ThreadRealtimeErrorNotification.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ThreadRealtimeHandoffOwner.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ThreadRealtimeProviderError.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/ThreadRestartSuspendOutcome.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/UserInput.ts`
- `codex-rs/app-server-protocol/schema/typescript/v2/index.ts`
- `codex-rs/app-server-protocol/src/protocol/common.rs`
- `codex-rs/app-server-protocol/src/protocol/event_mapping.rs`
- `codex-rs/app-server-protocol/src/protocol/legacy_thread_history_projection.rs`
- `codex-rs/app-server-protocol/src/protocol/live_thread_projection.rs`
- `codex-rs/app-server-protocol/src/protocol/live_thread_projection_tests.rs`
- `codex-rs/app-server-protocol/src/protocol/thread_history.rs`
- `codex-rs/app-server-protocol/src/protocol/thread_history_projection.rs`
- `codex-rs/app-server-protocol/src/protocol/thread_history_projection_tests.rs`
- `codex-rs/app-server-protocol/src/protocol/thread_history_tests.rs`
- `codex-rs/app-server-protocol/src/protocol/v1.rs`
- `codex-rs/app-server-protocol/src/protocol/v2/diagnostics.rs`
- `codex-rs/app-server-protocol/src/protocol/v2/diagnostics_tests.rs`
- `codex-rs/app-server-protocol/src/protocol/v2/item.rs`
- `codex-rs/app-server-protocol/src/protocol/v2/mod.rs`
- `codex-rs/app-server-protocol/src/protocol/v2/realtime.rs`
- `codex-rs/app-server-protocol/src/protocol/v2/tests.rs`
- `codex-rs/app-server-protocol/src/protocol/v2/thread.rs`
- `codex-rs/app-server-protocol/src/protocol/v2/thread_data.rs`
- `codex-rs/app-server-protocol/src/protocol/v2/thread_list.rs`
- `codex-rs/app-server-protocol/src/protocol/v2/tool_context.rs`
- `codex-rs/app-server-protocol/src/protocol/v2/turn.rs`
- `codex-rs/app-server-test-client/src/lib.rs`
- `codex-rs/app-server-transport/src/transport/mod.rs`
- `codex-rs/app-server-transport/src/transport/remote_control/segment_tests.rs`
- `codex-rs/app-server-transport/src/transport/remote_control/tests.rs`
- `codex-rs/app-server/Cargo.toml`
- `codex-rs/app-server/README.md`
- `codex-rs/app-server/src/bespoke_event_handling.rs`
- `codex-rs/app-server/src/dynamic_tools.rs`
- `codex-rs/app-server/src/extensions.rs`
- `codex-rs/app-server/src/external_auth.rs`
- `codex-rs/app-server/src/external_auth_registration_tests.rs`
- `codex-rs/app-server/src/in_process.rs`
- `codex-rs/app-server/src/item_position.rs`
- `codex-rs/app-server/src/lib.rs`
- `codex-rs/app-server/src/main.rs`
- `codex-rs/app-server/src/message_processor.rs`
- `codex-rs/app-server/src/message_processor_tracing_tests.rs`
- `codex-rs/app-server/src/message_processor_workspace_routing_tests.rs`
- `codex-rs/app-server/src/notification_media.rs`
- `codex-rs/app-server/src/outgoing_message.rs`
- `codex-rs/app-server/src/request_processors.rs`
- `codex-rs/app-server/src/request_processors/account_processor.rs`
- `codex-rs/app-server/src/request_processors/daemon_snapshot.rs`
- `codex-rs/app-server/src/request_processors/diagnostics.rs`
- `codex-rs/app-server/src/request_processors/initialize_processor.rs`
- `codex-rs/app-server/src/request_processors/input_acceptance_processor.rs`
- `codex-rs/app-server/src/request_processors/persisted_resume_settings.rs`
- `codex-rs/app-server/src/request_processors/persisted_resume_settings_tests.rs`
- `codex-rs/app-server/src/request_processors/restart_recovery_processor.rs`
- `codex-rs/app-server/src/request_processors/restart_recovery_settings.rs`
- `codex-rs/app-server/src/request_processors/restart_recovery_settings_tests.rs`
- `codex-rs/app-server/src/request_processors/thread_enrichment.rs`
- `codex-rs/app-server/src/request_processors/thread_lifecycle.rs`
- `codex-rs/app-server/src/request_processors/thread_observation.rs`
- `codex-rs/app-server/src/request_processors/thread_persist_processor.rs`
- `codex-rs/app-server/src/request_processors/thread_processor.rs`
- `codex-rs/app-server/src/request_processors/thread_processor_tests.rs`
- `codex-rs/app-server/src/request_processors/thread_queue_processor.rs`
- `codex-rs/app-server/src/request_processors/token_usage_replay.rs`
- `codex-rs/app-server/src/request_processors/tool_context_processor.rs`
- `codex-rs/app-server/src/request_processors/turn_interrupt_tests.rs`
- `codex-rs/app-server/src/request_processors/turn_processor.rs`
- `codex-rs/app-server/src/resources.rs`
- `codex-rs/app-server/src/resources_tests.rs`
- `codex-rs/app-server/src/restart_recovery.rs`
- `codex-rs/app-server/src/restart_recovery_tests.rs`
- `codex-rs/app-server/src/thread_image_references.rs`
- `codex-rs/app-server/src/thread_observation.rs`
- `codex-rs/app-server/src/thread_observation/text.rs`
- `codex-rs/app-server/src/thread_observation/text_tests.rs`
- `codex-rs/app-server/src/thread_state.rs`
- `codex-rs/app-server/src/turn_metadata/cache_tests.rs`
- `codex-rs/app-server/src/turn_metadata/worker.rs`
- `codex-rs/app-server/src/user_verification_auth.rs`
- `codex-rs/app-server/src/user_verification_test_support.rs`
- `codex-rs/app-server/tests/common/test_app_server.rs`
- `codex-rs/app-server/tests/nofile_startup.rs`
- `codex-rs/app-server/tests/suite/v2/compaction.rs`
- `codex-rs/app-server/tests/suite/v2/connection_handling_websocket_unix.rs`
- `codex-rs/app-server/tests/suite/v2/dynamic_tool_audio_tests.rs`
- `codex-rs/app-server/tests/suite/v2/experimental_api.rs`
- `codex-rs/app-server/tests/suite/v2/external_agent_config.rs`
- `codex-rs/app-server/tests/suite/v2/external_auth_ownership_tests.rs`
- `codex-rs/app-server/tests/suite/v2/file_descriptor_pressure.rs`
- `codex-rs/app-server/tests/suite/v2/initialize.rs`
- `codex-rs/app-server/tests/suite/v2/input_acceptance_stop.rs`
- `codex-rs/app-server/tests/suite/v2/mod.rs`
- `codex-rs/app-server/tests/suite/v2/projects.rs`
- `codex-rs/app-server/tests/suite/v2/realtime_conversation.rs`
- `codex-rs/app-server/tests/suite/v2/realtime_transcript_tests.rs`
- `codex-rs/app-server/tests/suite/v2/remote_thread_store.rs`
- `codex-rs/app-server/tests/suite/v2/restart_recovery_provider.rs`
- `codex-rs/app-server/tests/suite/v2/review.rs`
- `codex-rs/app-server/tests/suite/v2/server_diagnostics.rs`
- `codex-rs/app-server/tests/suite/v2/sqlite_recovery.rs`
- `codex-rs/app-server/tests/suite/v2/thread_fork.rs`
- `codex-rs/app-server/tests/suite/v2/thread_fork_through_item_tests.rs`
- `codex-rs/app-server/tests/suite/v2/thread_list.rs`
- `codex-rs/app-server/tests/suite/v2/thread_metadata_update.rs`
- `codex-rs/app-server/tests/suite/v2/thread_queue.rs`
- `codex-rs/app-server/tests/suite/v2/thread_read.rs`
- `codex-rs/app-server/tests/suite/v2/thread_resume.rs`
- `codex-rs/app-server/tests/suite/v2/thread_start.rs`
- `codex-rs/app-server/tests/suite/v2/thread_subscribe.rs`
- `codex-rs/app-server/tests/suite/v2/thread_timeline.rs`
- `codex-rs/app-server/tests/suite/v2/tool_context.rs`
- `codex-rs/app-server/tests/suite/v2/turn_start.rs`
- `codex-rs/app-server/tests/suite/v2/view_image.rs`
- `codex-rs/cli/src/main.rs`
- `codex-rs/cli/tests/app_server_daemon.rs`
- `codex-rs/cli/tests/app_server_daemon/support.rs`
- `codex-rs/cli/tests/queue.rs`
- `codex-rs/codex-api/src/endpoint/realtime_websocket/methods.rs`
- `codex-rs/codex-api/src/endpoint/realtime_websocket/protocol_frameless_bidi.rs`
- `codex-rs/codex-api/src/endpoint/realtime_websocket/protocol_frameless_bidi_tests.rs`
- `codex-rs/codex-api/src/endpoint/realtime_websocket/transcript_tests.rs`
- `codex-rs/codex-api/tests/realtime_websocket_e2e.rs`
- `codex-rs/config/src/config_toml.rs`
- `codex-rs/core-plugins/src/startup_sync.rs`
- `codex-rs/core-plugins/src/startup_sync_tests.rs`
- `codex-rs/core/Cargo.toml`
- `codex-rs/core/Cargo.toml.license`
- `codex-rs/core/config.schema.json`
- `codex-rs/core/src/agent/control.rs`
- `codex-rs/core/src/agent/control/api.rs`
- `codex-rs/core/src/agent/control/legacy.rs`
- `codex-rs/core/src/agent/control/mailbox_fixture_export.rs`
- `codex-rs/core/src/agent/control/mailbox_restart_tests.rs`
- `codex-rs/core/src/agent/control/residency.rs`
- `codex-rs/core/src/agent/control/residency_tests.rs`
- `codex-rs/core/src/agent/control/runtime.rs`
- `codex-rs/core/src/agent/control/runtime_tests.rs`
- `codex-rs/core/src/agent/control/spawn.rs`
- `codex-rs/core/src/agent/control_tests.rs`
- `codex-rs/core/src/agent/history.rs`
- `codex-rs/core/src/agent/registry.rs`
- `codex-rs/core/src/agent_communication.rs`
- `codex-rs/core/src/client.rs`
- `codex-rs/core/src/client_tests.rs`
- `codex-rs/core/src/codex_delegate.rs`
- `codex-rs/core/src/codex_delegate_tests.rs`
- `codex-rs/core/src/codex_thread.rs`
- `codex-rs/core/src/compact.rs`
- `codex-rs/core/src/compact_audio.rs`
- `codex-rs/core/src/compact_audio_tests.rs`
- `codex-rs/core/src/compact_remote_v2.rs`
- `codex-rs/core/src/compact_remote_v2_attempt.rs`
- `codex-rs/core/src/compact_remote_v2_media.rs`
- `codex-rs/core/src/config/mod.rs`
- `codex-rs/core/src/context/dictation_guidance.rs`
- `codex-rs/core/src/context/file_reference_instructions.rs`
- `codex-rs/core/src/context/file_reference_instructions_tests.rs`
- `codex-rs/core/src/context/mod.rs`
- `codex-rs/core/src/context_manager/history.rs`
- `codex-rs/core/src/context_manager/history_rejected_audio.rs`
- `codex-rs/core/src/context_manager/normalize.rs`
- `codex-rs/core/src/dictation.rs`
- `codex-rs/core/src/guardian/input_budget_tests.rs`
- `codex-rs/core/src/guardian/review_session.rs`
- `codex-rs/core/src/image_preparation.rs`
- `codex-rs/core/src/lib.rs`
- `codex-rs/core/src/realtime_conversation.rs`
- `codex-rs/core/src/realtime_conversation/sideband.rs`
- `codex-rs/core/src/realtime_conversation/transcript_tail.rs`
- `codex-rs/core/src/realtime_conversation_tests.rs`
- `codex-rs/core/src/realtime_history.rs`
- `codex-rs/core/src/realtime_history_tests.rs`
- `codex-rs/core/src/session/audio_transcript_capture.rs`
- `codex-rs/core/src/session/environment_attach.rs`
- `codex-rs/core/src/session/extension_interruption_tests.rs`
- `codex-rs/core/src/session/handlers.rs`
- `codex-rs/core/src/session/input_acceptance.rs`
- `codex-rs/core/src/session/input_acceptance/control.rs`
- `codex-rs/core/src/session/input_acceptance/control_tests.rs`
- `codex-rs/core/src/session/input_acceptance/request.rs`
- `codex-rs/core/src/session/input_acceptance/request_tests.rs`
- `codex-rs/core/src/session/input_queue.rs`
- `codex-rs/core/src/session/input_queue/mailbox_checkpoint.rs`
- `codex-rs/core/src/session/input_queue/mailbox_submission_tests.rs`
- `codex-rs/core/src/session/mailbox_checkpoint_tests.rs`
- `codex-rs/core/src/session/mod.rs`
- `codex-rs/core/src/session/notification_tests.rs`
- `codex-rs/core/src/session/patch_approval_tests.rs`
- `codex-rs/core/src/session/prompts.rs`
- `codex-rs/core/src/session/review.rs`
- `codex-rs/core/src/session/rollout_reconstruction.rs`
- `codex-rs/core/src/session/session.rs`
- `codex-rs/core/src/session/step_activation_tests.rs`
- `codex-rs/core/src/session/submission.rs`
- `codex-rs/core/src/session/tests.rs`
- `codex-rs/core/src/session/tests/guardian_tests.rs`
- `codex-rs/core/src/session/thread_settings.rs`
- `codex-rs/core/src/session/turn.rs`
- `codex-rs/core/src/session/turn_context/prediction_source_tests.rs`
- `codex-rs/core/src/session/turn_input.rs`
- `codex-rs/core/src/session/turn_input_tests.rs`
- `codex-rs/core/src/session/turn_recording.rs`
- `codex-rs/core/src/session/turn_start_mcp_tests.rs`
- `codex-rs/core/src/session/turn_suspension.rs`
- `codex-rs/core/src/session/worker_stop.rs`
- `codex-rs/core/src/session/world_state.rs`
- `codex-rs/core/src/shell_snapshot_tests.rs`
- `codex-rs/core/src/state/session.rs`
- `codex-rs/core/src/state/turn.rs`
- `codex-rs/core/src/tasks/mod.rs`
- `codex-rs/core/src/tasks/mod_tests.rs`
- `codex-rs/core/src/thread_manager.rs`
- `codex-rs/core/src/thread_manager/shutdown.rs`
- `codex-rs/core/src/thread_manager_tests.rs`
- `codex-rs/core/src/thread_rollout_truncation_tests.rs`
- `codex-rs/core/src/tools/handlers/view_image.rs`
- `codex-rs/core/src/tools/handlers/view_image_snapshot.rs`
- `codex-rs/core/src/tools/handlers/view_image_snapshot_tests.rs`
- `codex-rs/core/src/tools/network_approval_tests.rs`
- `codex-rs/core/src/unified_exec/mod.rs`
- `codex-rs/core/src/unified_exec/mod_tests.rs`
- `codex-rs/core/src/unified_exec/process.rs`
- `codex-rs/core/src/unified_exec/process_manager.rs`
- `codex-rs/core/src/unified_exec/process_manager_tests.rs`
- `codex-rs/core/tests/common/context_snapshot/normalize.rs`
- `codex-rs/core/tests/suite/abort_tasks.rs`
- `codex-rs/core/tests/suite/agent_eviction_tests.rs`
- `codex-rs/core/tests/suite/agent_execution.rs`
- `codex-rs/core/tests/suite/agent_mailbox.rs`
- `codex-rs/core/tests/suite/client.rs`
- `codex-rs/core/tests/suite/guardian_history.rs`
- `codex-rs/core/tests/suite/host_turn_admission.rs`
- `codex-rs/core/tests/suite/input_acceptance.rs`
- `codex-rs/core/tests/suite/mod.rs`
- `codex-rs/core/tests/suite/model_switching.rs`
- `codex-rs/core/tests/suite/pending_input_persistence.rs`
- `codex-rs/core/tests/suite/realtime_conversation.rs`
- `codex-rs/core/tests/suite/reasoning_effort_override.rs`
- `codex-rs/core/tests/suite/remote_models.rs`
- `codex-rs/core/tests/suite/resume_warning.rs`
- `codex-rs/core/tests/suite/snapshots/all__suite__executor_discovery_v2__v2_discovery_invalidation.snap`
- `codex-rs/core/tests/suite/snapshots/all__suite__executor_discovery_v2__v2_discovery_readiness.snap`
- `codex-rs/core/tests/suite/snapshots/all__suite__executor_discovery_v2__v2_discovery_readiness_failure.snap`
- `codex-rs/core/tests/suite/snapshots/all__suite__model_visible_layout__model_visible_layout_resume_override_matches_rollout_model.snap`
- `codex-rs/core/tests/suite/snapshots/all__suite__model_visible_layout__model_visible_layout_resume_with_personality_change.snap`
- `codex-rs/core/tests/suite/snapshots/all__suite__scenarios__agent_eviction__idle_eviction_followup.snap`
- `codex-rs/core/tests/suite/snapshots/all__suite__scenarios__indexed_search_rollout_request_context.snap`
- `codex-rs/core/tests/suite/snapshots/all__suite__scenarios__injected_agent_mail__injected_agent_message_interrupting_sampling_survives_mid_turn_compaction.snap`
- `codex-rs/core/tests/suite/snapshots/all__suite__scenarios__mxc__preferred_mxc_permissions.snap`
- `codex-rs/core/tests/suite/snapshots/all__suite__scenarios__shared_instructions__shared_instructions_update_running_descendants.snap`
- `codex-rs/core/tests/suite/sqlite_state.rs`
- `codex-rs/core/tests/suite/turn_input_submission.rs`
- `codex-rs/core/tests/suite/view_image.rs`
- `codex-rs/diagnostics/src/lib.rs`
- `codex-rs/diagnostics/src/tests.rs`
- `codex-rs/exec-server/src/local_process.rs`
- `codex-rs/exec-server/src/process.rs`
- `codex-rs/exec/src/lib.rs`
- `codex-rs/ext/guardian-v2/src/async_scorer/startup.rs`
- `codex-rs/ext/guardian-v3/src/evidence.rs`
- `codex-rs/ext/queue/src/service.rs`
- `codex-rs/ext/queue/tests/queue_service.rs`
- `codex-rs/external-agent-migration/src/sessions/append.rs`
- `codex-rs/external-agent-migration/src/sessions/export.rs`
- `codex-rs/history/src/compaction_resume_metadata.rs`
- `codex-rs/history/src/input_acceptance.rs`
- `codex-rs/history/src/lib.rs`
- `codex-rs/history/src/model_id_ordinals.rs`
- `codex-rs/history/src/rollout_payload.rs`
- `codex-rs/history/src/tests.rs`
- `codex-rs/memories/write/src/phase1.rs`
- `codex-rs/memories/write/src/rollout_input.rs`
- `codex-rs/memories/write/src/runtime.rs`
- `codex-rs/memories/write/src/startup_tests.rs`
- `codex-rs/model-provider-info/src/capabilities.rs`
- `codex-rs/model-provider/src/capabilities.rs`
- `codex-rs/model-provider/src/capabilities_tests.rs`
- `codex-rs/models-manager/src/model_info.rs`
- `codex-rs/models-manager/src/model_info_tests.rs`
- `codex-rs/mxc-sandbox/README.md`
- `codex-rs/protocol/src/items.rs`
- `codex-rs/protocol/src/legacy_events.rs`
- `codex-rs/protocol/src/protocol.rs`
- `codex-rs/protocol/src/turn_input.rs`
- `codex-rs/protocol/src/user_input.rs`
- `codex-rs/rollout-trace/src/protocol_event.rs`
- `codex-rs/rollout/src/compression_tests.rs`
- `codex-rs/rollout/src/lib.rs`
- `codex-rs/rollout/src/list.rs`
- `codex-rs/rollout/src/metadata.rs`
- `codex-rs/rollout/src/persistence_metrics.rs`
- `codex-rs/rollout/src/persistence_metrics_tests.rs`
- `codex-rs/rollout/src/policy.rs`
- `codex-rs/rollout/src/recorder.rs`
- `codex-rs/rollout/src/recorder_tests.rs`
- `codex-rs/rollout/src/search.rs`
- `codex-rs/rollout/src/state_db_tests.rs`
- `codex-rs/rollout/src/tests.rs`
- `codex-rs/state/BUILD.bazel`
- `codex-rs/state/src/extract.rs`
- `codex-rs/state/src/lib.rs`
- `codex-rs/state/src/migrations_tests.rs`
- `codex-rs/state/src/runtime/queued_items.rs`
- `codex-rs/state/src/runtime/queued_items_tests.rs`
- `codex-rs/state/src/runtime/threads.rs`
- `codex-rs/state/src/sqlite.rs`
- `codex-rs/state/src/thread_history_migration_repair.rs`
- `codex-rs/state/src/thread_history_migration_repair_tests.rs`
- `codex-rs/state/thread_history_migrations/1000001_thread_item_lifecycle.sql`
- `codex-rs/state/thread_history_migrations/1000002_thread_observation_versions.sql`
- `codex-rs/state/thread_history_migrations/1000003_legacy_projection_state.sql`
- `codex-rs/state/thread_history_migrations/1000004_observation_lineage.sql`
- `codex-rs/thread-store/BUILD.bazel`
- `codex-rs/thread-store/Cargo.toml`
- `codex-rs/thread-store/src/in_memory.rs`
- `codex-rs/thread-store/src/lib.rs`
- `codex-rs/thread-store/src/live_thread.rs`
- `codex-rs/thread-store/src/local/helpers.rs`
- `codex-rs/thread-store/src/local/item_lifecycle_tests.rs`
- `codex-rs/thread-store/src/local/legacy_history_materialization.rs`
- `codex-rs/thread-store/src/local/live_writer.rs`
- `codex-rs/thread-store/src/local/mid_turn_fork.rs`
- `codex-rs/thread-store/src/local/mid_turn_fork_tests.rs`
- `codex-rs/thread-store/src/local/mod.rs`
- `codex-rs/thread-store/src/local/model_context_tests.rs`
- `codex-rs/thread-store/src/local/observation_lineage_tests.rs`
- `codex-rs/thread-store/src/local/paginated_fork.rs`
- `codex-rs/thread-store/src/local/pending_thread_metadata_tests.rs`
- `codex-rs/thread-store/src/local/revert_thread.rs`
- `codex-rs/thread-store/src/local/revert_thread_tests.rs`
- `codex-rs/thread-store/src/local/rollout_lineage.rs`
- `codex-rs/thread-store/src/local/rollout_lineage/walk.rs`
- `codex-rs/thread-store/src/local/rollout_migration/canonicalizer.rs`
- `codex-rs/thread-store/src/local/rollout_migration/legacy_event.rs`
- `codex-rs/thread-store/src/local/rollout_migration/rollback_plan.rs`
- `codex-rs/thread-store/src/local/rollout_migration/rollback_replay.rs`
- `codex-rs/thread-store/src/local/rollout_migration/startup_tests.rs`
- `codex-rs/thread-store/src/local/rollout_migration_tests.rs`
- `codex-rs/thread-store/src/local/thread_history.rs`
- `codex-rs/thread-store/src/local/thread_history/read.rs`
- `codex-rs/thread-store/src/local/thread_history/read_tests.rs`
- `codex-rs/thread-store/src/local/thread_history/realtime_stream.rs`
- `codex-rs/thread-store/src/local/thread_history/segment_paging.rs`
- `codex-rs/thread-store/src/local/thread_history/turn_lookup.rs`
- `codex-rs/thread-store/src/local/thread_history/turn_sources.rs`
- `codex-rs/thread-store/src/local/thread_history_materialization.rs`
- `codex-rs/thread-store/src/local/thread_history_materialization_pipeline.rs`
- `codex-rs/thread-store/src/local/thread_history_materialization_tests.rs`
- `codex-rs/thread-store/src/queue_store.rs`
- `codex-rs/thread-store/src/store.rs`
- `codex-rs/thread-store/src/thread_metadata_sync.rs`
- `codex-rs/thread-store/src/types.rs`
- `codex-rs/tui/src/analytics/chats.rs`
- `codex-rs/tui/src/app/agent_center_tests.rs`
- `codex-rs/tui/src/app/agent_picker.rs`
- `codex-rs/tui/src/app/agents_overview_discovery.rs`
- `codex-rs/tui/src/app/agents_overview_tests.rs`
- `codex-rs/tui/src/app/app_server_event_targets.rs`
- `codex-rs/tui/src/app/history_completion_tests.rs`
- `codex-rs/tui/src/app/history_pagination_tests.rs`
- `codex-rs/tui/src/app/sidebar_files_tests.rs`
- `codex-rs/tui/src/app/tests.rs`
- `codex-rs/tui/src/app/tests/active_reconnect_tests.rs`
- `codex-rs/tui/src/app/tests/backend_ownership_tests.rs`
- `codex-rs/tui/src/app/tests/buffered_replay.rs`
- `codex-rs/tui/src/app/tests/history_hydration_tests.rs`
- `codex-rs/tui/src/app/tests/pagination_completion_tests.rs`
- `codex-rs/tui/src/app/tests/realtime_requests.rs`
- `codex-rs/tui/src/app/tests/realtime_start.rs`
- `codex-rs/tui/src/app/tests/session_lifecycle_requests.rs`
- `codex-rs/tui/src/app/tests/turn_submission.rs`
- `codex-rs/tui/src/app/thread_events.rs`
- `codex-rs/tui/src/app/thread_title_tests.rs`
- `codex-rs/tui/src/app/transcript_export_tests.rs`
- `codex-rs/tui/src/app_backtrack.rs`
- `codex-rs/tui/src/app_server_session.rs`
- `codex-rs/tui/src/app_server_session/realtime.rs`
- `codex-rs/tui/src/app_server_session/side_chat_history.rs`
- `codex-rs/tui/src/bottom_pane/AGENTS.md`
- `codex-rs/tui/src/bottom_pane/CLAUDE.md`
- `codex-rs/tui/src/chatwidget/protocol.rs`
- `codex-rs/tui/src/chatwidget/realtime/session_metrics_tests.rs`
- `codex-rs/tui/src/chatwidget/realtime_tests.rs`
- `codex-rs/tui/src/chatwidget/realtime_tests/lifecycle.rs`
- `codex-rs/tui/src/chatwidget/replay.rs`
- `codex-rs/tui/src/chatwidget/tests/app_server.rs`
- `codex-rs/tui/src/chatwidget/tests/composer_submission.rs`
- `codex-rs/tui/src/chatwidget/tests/helpers.rs`
- `codex-rs/tui/src/chatwidget/tests/history_replay.rs`
- `codex-rs/tui/src/chatwidget/tests/questions_tests.rs`
- `codex-rs/tui/src/chatwidget/tests/review_mode.rs`
- `codex-rs/tui/src/dynamic_tools.rs`
- `codex-rs/tui/src/lib.rs`
- `codex-rs/tui/src/named_session_lookup.rs`
- `codex-rs/tui/src/resume_picker.rs`
- `codex-rs/tui/src/resume_picker_transcript_preview_tests.rs`
- `codex-rs/tui/src/task_mentions.rs`
- `codex-rs/tui/src/thread_transcript.rs`
- `codex-rs/tui/src/thread_transcript/other_items.rs`
- `codex-rs/tui/src/thread_transcript/other_items_tests.rs`
- `codex-rs/tui/tests/suite/daemon_compatibility.rs`
- `codex-rs/user-input/src/local_media.rs`
- `codex-rs/user-input/src/local_media_tests.rs`
- `codex-rs/user-input/src/message_tests.rs`
- `codex-rs/user-input/src/resolved_user_input.rs`
- `codex-rs/user-input/src/resolved_user_input_tests.rs`
- `codex-rs/utils/audio/src/lib.rs`
- `codex-rs/utils/pty/src/lib.rs`
- `codex-rs/utils/pty/src/pipe.rs`
- `codex-rs/utils/pty/src/process.rs`
- `codex-rs/utils/pty/src/process_identity.rs`
- `codex-rs/utils/pty/src/pty.rs`
- `codex-rs/utils/pty/src/tests.rs`
- `scripts/codex_package/cargo.py`
- `scripts/codex_package/cli.py`
- `scripts/codex_package/layout.py`
- `scripts/codex_package/test_cargo.py`
- `scripts/codex_package/test_cli.py`
- `scripts/codex_package/test_layout.py`
- `sdk/python/src/openai_codex/generated/notification_registry.py`
- `sdk/python/src/openai_codex/generated/v2_all.py`

## Late user final after a realtime handoff

The private V3 transcript accumulator retains `delegation.created.item.user_bidi_turn_id` and `turn.done.turn.id` at the wire boundary. A matching late final consumes that forwarded identity without recreating a caller line in the next handoff; the ordinary transcript event remains unchanged for canonical history and listeners. A new turn with identical text stays new speech. This bookkeeping shares the existing transcript-state lifetime across sideband reconnects. Pending identities are bounded to 8 KiB including their string storage slots, oldest first on overflow, with one visible warning per session; eviction can allow a repeated context line but never terminates the call. No public app-server schema changes.

Owned files: `codex-rs/codex-api/src/endpoint/realtime_websocket/{methods.rs,protocol_frameless_bidi.rs,transcript_tests.rs}`. The focused tests replay raw V3 frames across a reconnect, retain canonical final observations and identical new speech, and exercise missing-final eviction without ending the stream. No upstream issue or PR has been submitted.

## Fork through an item

`thread/fork` accepts the experimental `lastItemId` together with `lastTurnId` on paginated threads. The store resolves the item's first completed version in the visible lineage and requires the model-visible assistant `ResponseItem` with the same ID on the very next rollout ordinal; the fork boundary ends after that record, so nothing later is inherited. Anything else is an invalid request, never a substituted boundary: missing `lastTurnId`, legacy history, unknown or non-assistant items, unfinished messages, tool-produced messages and providers that omit or change response IDs. The running source turn is only read under the existing writer guard. Every paginated fork whose boundary falls inside an open turn also re-prepends that turn's persisted `TurnStarted` when the model-context scan started after it at a compaction, so the cut turn always reads as interrupted. No stored history or SQLite schema changes.

Owned files: `codex-rs/thread-store/src/local/{mid_turn_fork.rs,mid_turn_fork_tests.rs}` and `codex-rs/app-server/tests/suite/v2/thread_fork_through_item_tests.rs`; `paginated_fork.rs` carries the boundary arm and the shared turn-start fix. No upstream issue or PR has been submitted.

## Paired dictation input

The app-server advertises `dictationAudioV1` for the matched gateway. Local
dictation inputs retain their path, display text and digest through queueing
and accepted-input recovery. Queue rows with pairs use the `DictatedUserInput`
storage discriminator. Older runtimes reject these rows and may discard them
during queue drain. Before rollback, resolve all queued and in-flight accepted
dictations. An executing turn verifies its local file and chooses one
representation for each clip. Transcript alternatives remain in harness
history and replace the clip when prompt projection omits its audio. User
history records joined text and initial delivery without carrying clip bytes.

The runtime implementation is under `codex-rs/core/src/dictation.rs` and
`codex-rs/core/src/context/dictation_guidance.rs`. Companion changes update typed
user inputs, durable queue handling, history and compaction projection, and
generated app-server protocol fixtures. No upstream issue or PR has been filed.

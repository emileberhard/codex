// Modified by Emil Eberhard for RemoteCoder; see REMOTECODER_MODIFICATIONS.md.
use super::*;

#[test]
fn restored_settings_reject_multiple_nested_optional_values() {
    for field in ["effort", "serviceTier"] {
        let mut settings =
            settings_fingerprint(&codex_protocol::protocol::ThreadSettingsOverrides::default())
                .unwrap();
        settings[field] = json!([null, null]);
        assert!(
            restore_settings(&settings)
                .unwrap_err()
                .to_string()
                .contains("multiple effort or service tier values")
        );
    }
}

#[test]
fn legacy_durable_request_keeps_its_fingerprint_shape() {
    let legacy = json!({
        "input": {"UserInput": {
            "content": [{"type": "text", "text": "accepted before the upgrade", "text_elements": []}],
            "client_id": "legacy-input",
        }},
        "settings": {
            "activePermissionProfile": null,
            "approvalPolicy": "never",
            "approvalsReviewer": null,
            "collaborationMode": null,
            "disabledPluginIds": null,
            "effort": ["high"],
            "environments": {
                "cwd": "/workspace",
                "requests": [{
                    "id": "local",
                    "cwd": "file:///workspace",
                    "roots": ["file:///workspace"],
                    "config": "fromThread",
                }],
            },
            "model": "legacy-model",
            "permissionProfile": null,
            "personality": null,
            "profileWorkspaceRoots": null,
            "runtimeWorkspaceRoots": ["/workspace"],
            "sandboxPolicy": {"type": "danger-full-access"},
            "serviceTier": [null],
            "summary": null,
            "windowsSandboxLevel": null,
        },
        "start": {
            "turn_trigger": null,
            "final_output_json_schema": null,
            "service_tier": null,
            "parent_turn_id": null,
            "initiating_agent_path": null,
            "root_turn_id": null,
            "cyber_access_program": null,
        },
        "additional_context": {"app": {"value": "context", "kind": "Application"}},
        "responsesapi_client_metadata": null,
    });
    let request: DurableInputRequest = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(serde_json::to_value(&request).unwrap(), legacy);
    assert_eq!(
        settings_fingerprint(&restore_settings(&legacy["settings"]).unwrap()).unwrap(),
        legacy["settings"]
    );
    assert_eq!(request.into_request().unwrap().user_item_uuid, None);
}

#[test]
fn durable_request_recovers_user_identity_and_metadata_patch() {
    let id = uuid::Uuid::from_u128(42);
    let request = DurableInputRequest {
        input: codex_protocol::turn_input::TurnInput::UserInput {
            content: Vec::new(),
            client_id: Some("input".into()),
        },
        user_item_uuid: Some(id),
        settings: settings_fingerprint(
            &codex_protocol::protocol::ThreadSettingsOverrides::default(),
        )
        .unwrap(),
        start: Default::default(),
        additional_context: Default::default(),
        clears_additional_context: false,
        responsesapi_client_metadata: Some(HashMap::from([("old".into(), "kept".into())])),
        responsesapi_client_metadata_patch: Some(HashMap::from([("new".into(), "added".into())])),
    };
    let recovered: DurableInputRequest =
        serde_json::from_value(serde_json::to_value(request).unwrap()).unwrap();
    let recovered = recovered.into_request().unwrap();
    assert_eq!(recovered.user_item_uuid, Some(id));
    assert_eq!(
        recovered.responsesapi_client_metadata.replacement,
        Some(HashMap::from([("old".into(), "kept".into())]))
    );
    assert_eq!(
        recovered.responsesapi_client_metadata.patch,
        Some(HashMap::from([("new".into(), "added".into())]))
    );
}

#[test]
fn resolved_input_projects_back_to_the_submitted_client_form() {
    use codex_protocol::user_input::UserInput;
    let submitted = vec![
        UserInput::Text {
            text: "accepted before the upgrade".into(),
            text_elements: Vec::new(),
        },
        UserInput::LocalImage {
            path: "/nonexistent/remotecoder/attachment.png".into(),
            detail: None,
        },
        UserInput::LocalAudio {
            path: "/nonexistent/remotecoder/dictation.wav".into(),
            dictation: None,
        },
        UserInput::Skill {
            name: "review".into(),
            path: "/skills/review/SKILL.md".into(),
        },
        UserInput::Mention {
            name: "repo".into(),
            path: "app://repo".into(),
        },
    ];
    let projected = submitted
        .iter()
        .cloned()
        .map(codex_user_input::ResolvedUserInput::from_client)
        .map(|input| input.to_user_input())
        .collect::<Vec<_>>();
    assert_eq!(
        serde_json::to_value(projected).unwrap(),
        serde_json::to_value(submitted).unwrap()
    );
}

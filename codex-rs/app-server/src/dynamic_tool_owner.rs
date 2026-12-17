// Modified by Emil Eberhard for RemoteCoder; see REMOTECODER_MODIFICATIONS.md.
use std::collections::HashMap;

use codex_app_server_protocol::JSONRPCErrorError;
use codex_app_server_protocol::ServerRequest;
use serde_json::json;

use crate::error_code::internal_error;
use crate::error_code::invalid_params;
use crate::error_code::invalid_request;
use crate::outgoing_message::ConnectionId;

const OWNER_UNAVAILABLE_REASON: &str = "dynamicToolOwnerUnavailable";
const OWNER_LOST_REASON: &str = "dynamicToolOwnerLost";
const NAMESPACE_OWNED_REASON: &str = "dynamicToolNamespaceOwned";
const OWNER_UNAVAILABLE_MESSAGE: &str =
    "dynamic tool was not delivered because its owner is unavailable; it is safe to retry";
const OWNER_LOST_MESSAGE: &str =
    "dynamic tool owner disconnected after delivery; its outcome is unknown, check before retrying";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Namespace {
    Owned(ConnectionId),
    Orphaned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Route {
    Subscribers,
    Owner(ConnectionId),
    Unavailable,
}

#[derive(Default)]
pub(crate) struct DynamicToolOwners {
    namespaces: HashMap<String, Namespace>,
}

impl DynamicToolOwners {
    pub(crate) fn claim(
        &mut self,
        owner: ConnectionId,
        namespaces: &[String],
    ) -> Result<(), JSONRPCErrorError> {
        if namespaces.is_empty() || namespaces.iter().any(String::is_empty) {
            return Err(invalid_params(
                "dynamic tool owner claims need at least one non-empty namespace",
            ));
        }
        if let Some(namespace) = namespaces.iter().find(|namespace| {
            matches!(self.namespaces.get(*namespace), Some(Namespace::Owned(current)) if *current != owner)
        }) {
            let mut error =
                invalid_request(format!("dynamic tool namespace {namespace} already has an owner"));
            error.data = Some(json!({
                "reason": NAMESPACE_OWNED_REASON,
                "namespace": namespace,
            }));
            return Err(error);
        }
        for namespace in namespaces {
            self.namespaces
                .insert(namespace.clone(), Namespace::Owned(owner));
        }
        Ok(())
    }

    pub(crate) fn route(&self, request: &ServerRequest) -> Route {
        let ServerRequest::DynamicToolCall { params, .. } = request else {
            return Route::Subscribers;
        };
        match params
            .namespace
            .as_ref()
            .and_then(|namespace| self.namespaces.get(namespace))
        {
            None => Route::Subscribers,
            Some(Namespace::Owned(owner)) => Route::Owner(*owner),
            Some(Namespace::Orphaned) => Route::Unavailable,
        }
    }

    pub(crate) fn orphan(&mut self, connection_id: ConnectionId) {
        for namespace in self.namespaces.values_mut() {
            if *namespace == Namespace::Owned(connection_id) {
                *namespace = Namespace::Orphaned;
            }
        }
    }
}

pub(crate) fn owner_unavailable_error() -> JSONRPCErrorError {
    let mut error = internal_error(OWNER_UNAVAILABLE_MESSAGE);
    error.data = Some(json!({ "reason": OWNER_UNAVAILABLE_REASON }));
    error
}

pub(crate) fn owner_lost_error() -> JSONRPCErrorError {
    let mut error = internal_error(OWNER_LOST_MESSAGE);
    error.data = Some(json!({ "reason": OWNER_LOST_REASON }));
    error
}

pub(crate) fn delivery_failure_message(error: &JSONRPCErrorError) -> Option<&'static str> {
    match error
        .data
        .as_ref()
        .and_then(|data| data.get("reason"))
        .and_then(serde_json::Value::as_str)?
    {
        OWNER_UNAVAILABLE_REASON => Some(OWNER_UNAVAILABLE_MESSAGE),
        OWNER_LOST_REASON => Some(OWNER_LOST_MESSAGE),
        _ => None,
    }
}

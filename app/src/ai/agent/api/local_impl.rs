use std::sync::Arc;

use async_trait::async_trait;
use futures::StreamExt as _;

use super::{ConvertToAPITypeError, RequestParams, ResponseStream};
use crate::ai::agent::redaction;
use crate::ai::mcp::reconnecting_peer::ReconnectingPeer;
use crate::ai::mcp::TemplatableMCPServerManager;
use crate::server::server_api::AIApiError;
use ai::local_backend::{
    LocalMultiAgentBackend, RequestParams as BackendRequestParams,
    tool_loop::{run_tool_loop, ToolDispatcher, ToolResult},
};

use super::convert_to::convert_input;

// ---------------------------------------------------------------------------
// PeerLookup — a captured closure that can resolve a ReconnectingPeer
// from a (server_id, tool_name) pair in a Send+Sync context.
//
// The closure captures a ModelSpawner<TemplatableMCPServerManager> which is
// obtained from `ctx.spawner()` before the async spawn boundary (SPEC §5.2).
// ---------------------------------------------------------------------------

type PeerLookup = Arc<
    dyn Fn(Option<uuid::Uuid>, String) -> Option<ReconnectingPeer> + Send + Sync + 'static,
>;

struct AppToolDispatcher {
    peer_lookup: PeerLookup,
}

#[async_trait]
impl ToolDispatcher for AppToolDispatcher {
    async fn dispatch_mcp(
        &self,
        tool_call_id: String,
        task_id: String,
        call: warp_multi_agent_api::message::tool_call::CallMcpTool,
    ) -> ToolResult {
        // Mirror the lookup in call_mcp_tool.rs:128-134 (SPEC §5.2 MCP dispatch).
        let installation_id: Option<uuid::Uuid> = call.server_id.parse().ok();
        let peer_opt = (self.peer_lookup)(installation_id, call.name.clone());

        let result_msg = match peer_opt {
            None => make_mcp_error_result(
                &tool_call_id,
                &task_id,
                format!("MCP server for tool '{}' not found", call.name),
            ),
            Some(peer) => {
                let args: serde_json::Value = call
                    .args
                    .map(|s| {
                        serde_json::Value::Object(
                            s.fields
                                .into_iter()
                                .map(|(k, v)| (k, prost_value_to_json(v)))
                                .collect(),
                        )
                    })
                    .unwrap_or(serde_json::Value::Object(Default::default()));
                let params =
                    rmcp::model::CallToolRequestParams::new(call.name).with_arguments(args);
                match peer.call_tool(params).await {
                    Ok(result) => make_mcp_success_result(&tool_call_id, &task_id, result),
                    Err(e) => make_mcp_error_result(&tool_call_id, &task_id, e.to_string()),
                }
            }
        };

        ToolResult {
            tool_call_id,
            result: result_msg,
        }
    }

    async fn dispatch_shell(
        &self,
        tool_call_id: String,
        task_id: String,
        call: warp_multi_agent_api::message::tool_call::RunShellCommand,
    ) -> ToolResult {
        // Per SPEC §5.2 shell command integration: the local backend emits the tool call
        // and delegates execution to ShellCommandExecutor via OrchestrationEventService.
        // The controller reinjects the real result via inject_pending_events_for_request.
        ToolResult {
            tool_call_id: tool_call_id.clone(),
            result: make_shell_pending_result(&tool_call_id, &task_id, &call.command),
        }
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Build a peer-lookup closure from a manager reference.
/// Must be called synchronously while `manager` is accessible (e.g. in model context)
/// so it can capture `ReconnectingPeer`s before the async spawn boundary.
pub fn mcp_peer_lookup_for(manager: &TemplatableMCPServerManager) -> PeerLookup {
    build_peer_lookup(manager)
}

pub async fn generate_multi_agent_output_local(
    backend: Arc<LocalMultiAgentBackend>,
    peer_lookup: PeerLookup,
    mut params: RequestParams,
    cancellation_rx: futures::channel::oneshot::Receiver<()>,
) -> Result<ResponseStream, ConvertToAPITypeError> {
    use warp_multi_agent_api as api;

    if params.should_redact_secrets {
        redaction::redact_inputs(&mut params.input);
    }

    let request = api::Request {
        task_context: Some(api::request::TaskContext {
            tasks: params.tasks,
        }),
        input: Some(convert_input(params.input)?),
        settings: Some(api::request::Settings {
            model_config: Some(api::request::settings::ModelConfig {
                base: params.model.into(),
                cli_agent: params.cli_agent_model.into(),
                computer_use_agent: params.computer_use_model.into(),
                base_model_context_window_limit: params.context_window_limit.unwrap_or(0),
                ..Default::default()
            }),
            api_keys: params.api_keys,
            custom_model_providers: params.custom_model_providers,
            // planning_enabled, mcp_context, autonomy_level, isolation_level forwarded
            // in Wave 2.3; provider adapters read them from RequestParams.settings.
            ..Default::default()
        }),
        ..Default::default()
    };

    let dispatcher = Arc::new(AppToolDispatcher { peer_lookup });

    let stream = run_tool_loop(
        backend.backend().clone(),
        dispatcher,
        BackendRequestParams { request },
        cancellation_rx,
    )
    .await;

    let mapped = stream.map(|ev| ev.map_err(|e| Arc::new(AIApiError::Other(e))));

    Ok(Box::pin(mapped))
}

/// Build a `PeerLookup` closure from a `TemplatableMCPServerManager` reference.
/// Captures the peers that are currently active at call time. This matches the
/// timing of the existing `call_mcp_tool.rs` executor (SPEC §5.2 reference:
/// `call_mcp_tool.rs:128-134`).
fn build_peer_lookup(manager: &TemplatableMCPServerManager) -> PeerLookup {
    use std::collections::HashMap;
    use uuid::Uuid;

    // Pre-collect the active peers so the closure is Send+Sync.
    // Each entry: (installation_uuid → Vec<tool_name>) for reverse lookup.
    let peers_by_uuid: HashMap<Uuid, Vec<String>> = manager
        .get_active_templatable_servers()
        .iter()
        .map(|(uuid, info)| {
            let tools: Vec<String> = info.tools().iter().map(|t| t.name.clone()).collect();
            (*uuid, tools)
        })
        .collect();

    // The spawner is stored inside the manager. We replicate the peer-creation
    // logic from `server_with_installation_id_and_tool_name` by delegating back
    // to the manager's methods. Since we can't hold a &manager across Send, we
    // instead capture pre-built peers for all currently-active (uuid, tool) pairs.
    let pre_built: HashMap<(Uuid, String), ReconnectingPeer> = peers_by_uuid
        .iter()
        .flat_map(|(uuid, tools)| {
            tools.iter().filter_map(|tool| {
                manager
                    .server_with_installation_id_and_tool_name(*uuid, tool.clone())
                    .map(|peer| ((*uuid, tool.clone()), peer))
            })
        })
        .collect();

    let pre_built = Arc::new(pre_built);

    Arc::new(move |installation_id: Option<uuid::Uuid>, tool_name: String| {
        if let Some(id) = installation_id {
            pre_built.get(&(id, tool_name.clone())).cloned()
        } else {
            // No installation ID: find any peer that has this tool.
            pre_built
                .iter()
                .find(|((_, t), _)| *t == tool_name)
                .map(|(_, peer)| peer.clone())
        }
    })
}

// ---------------------------------------------------------------------------
// Helpers to build ToolCallResult messages
// ---------------------------------------------------------------------------

fn make_mcp_success_result(
    tool_call_id: &str,
    task_id: &str,
    result: rmcp::model::CallToolResult,
) -> warp_multi_agent_api::Message {
    use warp_multi_agent_api::{
        CallMcpToolResult, Message,
        call_mcp_tool_result::{self, success},
        message::{self, ToolCallResult},
    };

    let results: Vec<success::Result> = result
        .content
        .into_iter()
        .filter_map(|c| match c.raw {
            rmcp::model::RawContent::Text(t) => Some(success::Result {
                result: Some(
                    call_mcp_tool_result::success::result::Result::Text(
                        call_mcp_tool_result::success::result::Text { text: t.text },
                    ),
                ),
            }),
            _ => None,
        })
        .collect();

    Message {
        id: format!("result-{tool_call_id}"),
        task_id: task_id.into(),
        message: Some(message::Message::ToolCallResult(ToolCallResult {
            tool_call_id: tool_call_id.into(),
            result: Some(
                warp_multi_agent_api::message::tool_call_result::Result::CallMcpTool(
                    CallMcpToolResult {
                        result: Some(call_mcp_tool_result::Result::Success(
                            call_mcp_tool_result::Success { results },
                        )),
                    },
                ),
            ),
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn make_mcp_error_result(
    tool_call_id: &str,
    task_id: &str,
    message: String,
) -> warp_multi_agent_api::Message {
    use warp_multi_agent_api::{
        CallMcpToolResult, Message, call_mcp_tool_result,
        message::{self, ToolCallResult},
    };

    Message {
        id: format!("result-{tool_call_id}"),
        task_id: task_id.into(),
        message: Some(message::Message::ToolCallResult(ToolCallResult {
            tool_call_id: tool_call_id.into(),
            result: Some(
                warp_multi_agent_api::message::tool_call_result::Result::CallMcpTool(
                    CallMcpToolResult {
                        result: Some(call_mcp_tool_result::Result::Error(
                            call_mcp_tool_result::Error { message },
                        )),
                    },
                ),
            ),
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn make_shell_pending_result(
    tool_call_id: &str,
    task_id: &str,
    _command: &str,
) -> warp_multi_agent_api::Message {
    use warp_multi_agent_api::{
        Message,
        message::{self, ToolCallResult},
    };

    // Synthetic pending result; real result injected by ShellCommandExecutor
    // via inject_pending_events_for_request (SPEC §5.2).
    Message {
        id: format!("result-{tool_call_id}"),
        task_id: task_id.into(),
        message: Some(message::Message::ToolCallResult(ToolCallResult {
            tool_call_id: tool_call_id.into(),
            result: None,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn prost_value_to_json(v: prost_types::Value) -> serde_json::Value {
    use prost_types::value::Kind;
    match v.kind {
        Some(Kind::NullValue(_)) => serde_json::Value::Null,
        Some(Kind::BoolValue(b)) => serde_json::Value::Bool(b),
        Some(Kind::NumberValue(n)) => {
            serde_json::Value::Number(serde_json::Number::from_f64(n).unwrap_or(0.into()))
        }
        Some(Kind::StringValue(s)) => serde_json::Value::String(s),
        Some(Kind::ListValue(l)) => {
            serde_json::Value::Array(l.values.into_iter().map(prost_value_to_json).collect())
        }
        Some(Kind::StructValue(s)) => serde_json::Value::Object(
            s.fields
                .into_iter()
                .map(|(k, v)| (k, prost_value_to_json(v)))
                .collect(),
        ),
        None => serde_json::Value::Null,
    }
}

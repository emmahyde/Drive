#[cfg(test)]
#[path = "tool_loop_tests.rs"]
mod tool_loop_tests;

// Loop runs inside `generate_multi_agent_output_local` — controller cannot re-enter the future (response_stream.rs:85-98).
use std::sync::Arc;

use async_trait::async_trait;
use futures::StreamExt as _;
use uuid::Uuid;
use warp_multi_agent_api::{
    ClientAction, Message, ResponseEvent, Task,
    client_action::{
        self, BeginTransaction, CommitTransaction, MoveMessagesToNewTask, RollbackTransaction,
        UpdateTaskDescription, UpdateTaskSummary,
    },
    message::{self, ToolCall},
    response_event::{self, StreamInit},
};

use super::{LocalProviderBackend, RequestParams};

/// Max tool-dispatch round-trips per request. SPEC §5.2.
pub const MAX_TOOL_LOOP_TURNS: usize = 32;

pub struct ToolResult {
    pub tool_call_id: String,
    pub result: warp_multi_agent_api::Message,
}

/// Pluggable dispatcher for MCP tool calls and shell commands; tests supply a scripted stub.
#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
pub trait ToolDispatcher: Send + Sync + 'static {
    /// Dispatch a `CallMCPTool` call and return the result message.
    /// A service error should produce an error-content result — not a loop
    /// abort (SPEC §5.2 "Tool error, non-fatal").
    async fn dispatch_mcp(
        &self,
        tool_call_id: String,
        task_id: String,
        call: warp_multi_agent_api::message::tool_call::CallMcpTool,
    ) -> ToolResult;

    /// Dispatch a `RunShellCommand` call.
    /// Wave 2.4: real execution delegated to `ShellCommandExecutor`; stub returns pending result
    /// until integration is complete.
    async fn dispatch_shell(
        &self,
        tool_call_id: String,
        task_id: String,
        call: warp_multi_agent_api::message::tool_call::RunShellCommand,
    ) -> ToolResult;
}

fn client_actions_event(actions: Vec<ClientAction>) -> ResponseEvent {
    ResponseEvent {
        r#type: Some(response_event::Type::ClientActions(
            response_event::ClientActions { actions },
        )),
    }
}

fn make_action(action: client_action::Action) -> ClientAction {
    ClientAction {
        action: Some(action),
    }
}

/// Run the agentic tool-call loop.
///
/// Yields `ResponseEvent`s per the SPEC §5.2 stream contract:
/// `Init → BeginTransaction → (tool calls + content chunks)* → CommitTransaction
///  → UpdateTaskSummary → UpdateTaskDescription → Finished(Done)`.
///
/// `cancellation_rx`: fires to abort the loop. Per SPEC §5.2 the controller's
/// `ResponseStream::cancel` path handles the `Finished` emission after
/// cancellation — this function emits nothing further once cancelled.
pub async fn run_tool_loop<B, D>(
    backend: Arc<B>,
    dispatcher: Arc<D>,
    params: RequestParams,
    mut cancellation_rx: futures::channel::oneshot::Receiver<()>,
) -> impl futures::Stream<Item = Result<ResponseEvent, anyhow::Error>>
where
    B: LocalProviderBackend + ?Sized,
    D: ToolDispatcher,
{
    use futures::channel::mpsc;

    let (tx, rx) = mpsc::unbounded();

    tokio::spawn(async move {
        // task_id must come from the caller; synthesizing one here would target a phantom ID the persistence layer has never seen.
        let task_id = params
            .request
            .task_context
            .as_ref()
            .and_then(|c| c.tasks.first())
            .map(|t| t.id.clone())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let conversation_id = Uuid::new_v4().to_string();
        let request_id = Uuid::new_v4().to_string();
        let run_id = Uuid::new_v4().to_string();

        macro_rules! send_or_return {
            ($ev:expr) => {
                if tx.unbounded_send(Ok($ev)).is_err() {
                    return;
                }
            };
        }

        send_or_return!(ResponseEvent {
            r#type: Some(response_event::Type::Init(StreamInit {
                conversation_id: conversation_id.clone(),
                request_id: request_id.clone(),
                run_id: run_id.clone(),
            })),
        });

        send_or_return!(client_actions_event(vec![make_action(
            client_action::Action::BeginTransaction(BeginTransaction {}),
        )]));

        let original_query = extract_first_user_query(&params.request);
        let mut current_params = params;
        let mut tool_results: Vec<Message> = Vec::new();
        let mut turn_count = 0usize;
        let mut last_assistant_content = String::new();
        let mut fatal_reason: Option<response_event::stream_finished::Reason> = None;

        'turns: loop {
            if !tool_results.is_empty() {
                if let Some(ctx) = current_params.request.task_context.as_mut() {
                    if let Some(task) = ctx.tasks.first_mut() {
                        task.messages.extend(tool_results.drain(..));
                    }
                }
            }

            let turn_stream = backend.stream_request(current_params.clone()).await;
            futures::pin_mut!(turn_stream);

            let mut pending_tool_calls: Vec<PendingToolCall> = Vec::new();
            last_assistant_content.clear();

            loop {
                if matches!(cancellation_rx.try_recv(), Ok(Some(_))) {
                    return;
                }

                let Some(ev_result) = turn_stream.next().await else {
                    break; // turn stream exhausted — treat as natural stop
                };

                match ev_result {
                    Err(e) => {
                        fatal_reason = Some(
                            response_event::stream_finished::Reason::InternalError(
                                response_event::stream_finished::InternalError {
                                    message: e.to_string(),
                                },
                            ),
                        );
                        let _ = tx.unbounded_send(Err(e.into()));
                        break;
                    }
                    Ok(ev) => {
                        if let Some(response_event::Type::Finished(ref f)) = ev.r#type {
                            if let Some(ref reason) = f.reason {
                                match reason {
                                    response_event::stream_finished::Reason::Done(_) => {}
                                    other => {
                                        fatal_reason = Some(other.clone());
                                    }
                                }
                            }
                            break; // exit inner loop; outer decides what to do
                        }

                        if let Some(response_event::Type::ClientActions(ref ca)) = ev.r#type {
                            for action in &ca.actions {
                                match &action.action {
                                    Some(client_action::Action::AppendToMessageContent(ref a)) => {
                                        if let Some(ref msg) = a.message {
                                            if let Some(message::Message::AgentOutput(ref out)) =
                                                msg.message
                                            {
                                                last_assistant_content.push_str(&out.text);
                                            }
                                        }
                                    }
                                    Some(client_action::Action::AddMessagesToTask(ref add)) => {
                                        for msg in &add.messages {
                                            if let Some(message::Message::ToolCall(ref tc)) =
                                                msg.message
                                            {
                                                collect_tool_call(
                                                    &mut pending_tool_calls,
                                                    add.task_id.clone(),
                                                    tc,
                                                );
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }

                        if tx.unbounded_send(Ok(ev)).is_err() {
                            return;
                        }
                    }
                }
            }

            // SPEC §5.2 loop termination condition 3: ContextWindowExceeded on an intermediate
            // turn means we must move accumulated messages into a new task and retry, rather than
            // rolling back. If this is the very first turn (turn_count == 0) there are no prior
            // messages to move, so we fall through to the fatal-reason path below.
            let is_context_window_exceeded = matches!(
                fatal_reason,
                Some(response_event::stream_finished::Reason::ContextWindowExceeded(_))
            );
            if is_context_window_exceeded && turn_count > 0 {
                // Collect all messages from the current task to move into a fresh task.
                let source_task_id = current_params
                    .request
                    .task_context
                    .as_ref()
                    .and_then(|c| c.tasks.first())
                    .map(|t| t.id.clone())
                    .unwrap_or_default();
                let new_task_id = Uuid::new_v4().to_string();
                let accumulated_messages: Vec<Message> = current_params
                    .request
                    .task_context
                    .as_ref()
                    .and_then(|c| c.tasks.first())
                    .map(|t| t.messages.clone())
                    .unwrap_or_default();
                let first_message_id = accumulated_messages.first().map(|m| m.id.clone()).unwrap_or_default();
                let last_message_id = accumulated_messages.last().map(|m| m.id.clone()).unwrap_or_default();
                let expected_count = accumulated_messages.len() as u32;
                let _ = tx.unbounded_send(Ok(client_actions_event(vec![make_action(
                    client_action::Action::MoveMessagesToNewTask(MoveMessagesToNewTask {
                        source_task_id: source_task_id.clone(),
                        new_task: Some(Task {
                            id: new_task_id.clone(),
                            messages: accumulated_messages,
                            ..Default::default()
                        }),
                        first_message_id,
                        last_message_id,
                        expected_message_count: expected_count,
                        ..Default::default()
                    }),
                )])));
                // Reset params with a fresh task carrying no prior messages; tool_results cleared.
                if let Some(ctx) = current_params.request.task_context.as_mut() {
                    if let Some(task) = ctx.tasks.first_mut() {
                        task.id = new_task_id.clone();
                        task.messages.clear();
                    }
                }
                tool_results.clear();
                fatal_reason = None;
                // Reset turn_count for the new task so that a brand-new ContextWindowExceeded
                // (turn_count == 0 after the reset) falls through to the fatal-reason path,
                // preventing an infinite move loop.
                turn_count = 0;
                continue 'turns;
            }
            if fatal_reason.is_some() {
                break 'turns;
            }

            if pending_tool_calls.is_empty() {
                break 'turns;
            }

            for ptc in pending_tool_calls {
                let result_msg = match ptc.kind {
                    ToolCallKind::Mcp(call) => {
                        dispatcher
                            .dispatch_mcp(ptc.tool_call_id, ptc.task_id, call)
                            .await
                            .result
                    }
                    ToolCallKind::Shell(call) => {
                        dispatcher
                            .dispatch_shell(ptc.tool_call_id, ptc.task_id, call)
                            .await
                            .result
                    }
                };
                tool_results.push(result_msg);
            }

            turn_count += 1;
            if turn_count >= MAX_TOOL_LOOP_TURNS {
                fatal_reason = Some(response_event::stream_finished::Reason::InternalError(
                    response_event::stream_finished::InternalError {
                        message: format!("tool loop exceeded max turns ({})", MAX_TOOL_LOOP_TURNS),
                    },
                ));
                break 'turns;
            }
        } // 'turns

        if let Some(reason) = fatal_reason {
            // RollbackTransaction pairs with the BeginTransaction emitted above.
            let _ = tx.unbounded_send(Ok(client_actions_event(vec![make_action(
                client_action::Action::RollbackTransaction(RollbackTransaction {}),
            )])));
            let _ = tx.unbounded_send(Ok(ResponseEvent {
                r#type: Some(response_event::Type::Finished(
                    response_event::StreamFinished {
                        reason: Some(reason),
                        ..Default::default()
                    },
                )),
            }));
            return;
        }

        send_or_return!(client_actions_event(vec![make_action(
            client_action::Action::CommitTransaction(CommitTransaction {}),
        )]));

        // Deterministic truncation — no secondary LLM call (SPEC §5.2 table).
        let summary: String = last_assistant_content.chars().take(120).collect();
        send_or_return!(client_actions_event(vec![make_action(
            client_action::Action::UpdateTaskSummary(UpdateTaskSummary {
                task_id: task_id.clone(),
                summary,
            }),
        )]));
        send_or_return!(client_actions_event(vec![make_action(
            client_action::Action::UpdateTaskDescription(UpdateTaskDescription {
                task_id,
                description: original_query,
            }),
        )]));

        send_or_return!(ResponseEvent {
            r#type: Some(response_event::Type::Finished(
                response_event::StreamFinished {
                    reason: Some(response_event::stream_finished::Reason::Done(
                        response_event::stream_finished::Done {},
                    )),
                    ..Default::default()
                },
            )),
        });
    });

    rx
}

struct PendingToolCall {
    tool_call_id: String,
    task_id: String,
    kind: ToolCallKind,
}

enum ToolCallKind {
    Mcp(warp_multi_agent_api::message::tool_call::CallMcpTool),
    Shell(warp_multi_agent_api::message::tool_call::RunShellCommand),
}

fn collect_tool_call(out: &mut Vec<PendingToolCall>, task_id: String, tc: &ToolCall) {
    match &tc.tool {
        Some(warp_multi_agent_api::message::tool_call::Tool::CallMcpTool(call)) => {
            out.push(PendingToolCall {
                tool_call_id: tc.tool_call_id.clone(),
                task_id,
                kind: ToolCallKind::Mcp(call.clone()),
            });
        }
        Some(warp_multi_agent_api::message::tool_call::Tool::RunShellCommand(call)) => {
            out.push(PendingToolCall {
                tool_call_id: tc.tool_call_id.clone(),
                task_id,
                kind: ToolCallKind::Shell(call.clone()),
            });
        }
        _ => {
            // Other tool types are not dispatched by the local backend in Wave 2.3.
        }
    }
}

fn extract_first_user_query(request: &warp_multi_agent_api::Request) -> String {
    request
        .task_context
        .as_ref()
        .and_then(|ctx| ctx.tasks.first())
        .and_then(|task| {
            task.messages.iter().find_map(|m| {
                if let Some(message::Message::UserQuery(ref q)) = m.message {
                    Some(q.query.clone())
                } else {
                    None
                }
            })
        })
        .unwrap_or_default()
}

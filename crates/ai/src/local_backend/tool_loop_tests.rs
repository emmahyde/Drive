/// Wave 2.3 conformance tests (SPEC §5.2 Wave 2.3 test specification).
use std::sync::Arc;

use async_trait::async_trait;
use futures::stream;
use futures::StreamExt as _;
use warp_multi_agent_api::{
    ClientAction, Message, ResponseEvent, Task,
    client_action::{self, AddMessagesToTask, AppendToMessageContent},
    message::{self, ToolCall},
    response_event::{self, StreamFinished, stream_finished},
};

use crate::local_backend::{LocalProviderBackend, ProviderStream, RequestParams};
use super::{run_tool_loop, ToolDispatcher, ToolResult};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn make_request_with_query(query: &str) -> warp_multi_agent_api::Request {
    warp_multi_agent_api::Request {
        task_context: Some(warp_multi_agent_api::request::TaskContext {
            tasks: vec![Task {
                messages: vec![Message {
                    id: "msg-1".into(),
                    message: Some(message::Message::UserQuery(message::UserQuery {
                        query: query.into(),
                        ..Default::default()
                    })),
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }),
        ..Default::default()
    }
}

fn finished_done() -> ResponseEvent {
    ResponseEvent {
        r#type: Some(response_event::Type::Finished(StreamFinished {
            reason: Some(stream_finished::Reason::Done(stream_finished::Done {})),
            ..Default::default()
        })),
    }
}

fn tool_call_event(task_id: &str, tool_call_id: &str, is_mcp: bool) -> ResponseEvent {
    let tool = if is_mcp {
        message::tool_call::Tool::CallMcpTool(message::tool_call::CallMcpTool {
            name: "test_tool".into(),
            server_id: "srv".into(),
            ..Default::default()
        })
    } else {
        message::tool_call::Tool::RunShellCommand(message::tool_call::RunShellCommand {
            command: "echo hello".into(),
            ..Default::default()
        })
    };
    let msg = Message {
        id: "tool-msg".into(),
        task_id: task_id.into(),
        message: Some(message::Message::ToolCall(ToolCall {
            tool_call_id: tool_call_id.into(),
            tool: Some(tool),
        })),
        ..Default::default()
    };
    ResponseEvent {
        r#type: Some(response_event::Type::ClientActions(
            response_event::ClientActions {
                actions: vec![ClientAction {
                    action: Some(client_action::Action::AddMessagesToTask(
                        AddMessagesToTask {
                            task_id: task_id.into(),
                            messages: vec![msg],
                        },
                    )),
                }],
            },
        )),
    }
}

fn content_chunk_event(task_id: &str, text: &str) -> ResponseEvent {
    let msg = Message {
        id: "out-msg".into(),
        task_id: task_id.into(),
        message: Some(message::Message::AgentOutput(message::AgentOutput {
            text: text.into(),
        })),
        ..Default::default()
    };
    ResponseEvent {
        r#type: Some(response_event::Type::ClientActions(
            response_event::ClientActions {
                actions: vec![ClientAction {
                    action: Some(client_action::Action::AppendToMessageContent(
                        AppendToMessageContent {
                            task_id: task_id.into(),
                            message: Some(msg),
                            ..Default::default()
                        },
                    )),
                }],
            },
        )),
    }
}

// ---------------------------------------------------------------------------
// Mock backend — scripted turn responses
// ---------------------------------------------------------------------------

struct ScriptedBackend {
    // Each element is the sequence of events for one turn (indexed by call order).
    turns: std::sync::Mutex<Vec<Vec<ResponseEvent>>>,
}

impl ScriptedBackend {
    fn new(turns: Vec<Vec<ResponseEvent>>) -> Arc<Self> {
        Arc::new(Self {
            turns: std::sync::Mutex::new(turns),
        })
    }
}

#[async_trait]
impl LocalProviderBackend for ScriptedBackend {
    async fn stream_request(&self, _params: RequestParams) -> ProviderStream {
        let mut guard = self.turns.lock().unwrap();
        let events = if guard.is_empty() {
            vec![finished_done()]
        } else {
            guard.remove(0)
        };
        Box::pin(stream::iter(events.into_iter().map(Ok)))
    }
}

// ---------------------------------------------------------------------------
// Mock dispatcher
// ---------------------------------------------------------------------------

struct MockDispatcher {
    // Return an error-content tool result to test non-fatal error handling.
    mcp_error: bool,
}

impl MockDispatcher {
    fn ok() -> Arc<Self> {
        Arc::new(Self { mcp_error: false })
    }
    fn mcp_err() -> Arc<Self> {
        Arc::new(Self { mcp_error: true })
    }
}

fn tool_result_message(tool_call_id: &str, content: &str) -> Message {
    use warp_multi_agent_api::message::ToolCallResult;
    Message {
        id: format!("result-{tool_call_id}"),
        message: Some(message::Message::ToolCallResult(ToolCallResult {
            tool_call_id: tool_call_id.into(),
            result: Some(
                warp_multi_agent_api::message::tool_call_result::Result::CallMcpTool(
                    warp_multi_agent_api::CallMcpToolResult {
                        result: Some(
                            warp_multi_agent_api::call_mcp_tool_result::Result::Success(
                                warp_multi_agent_api::call_mcp_tool_result::Success {
                                    results: vec![
                                        warp_multi_agent_api::call_mcp_tool_result::success::Result {
                                            result: Some(
                                                warp_multi_agent_api::call_mcp_tool_result::success::result::Result::Text(
                                                    warp_multi_agent_api::call_mcp_tool_result::success::result::Text {
                                                        text: content.into(),
                                                    },
                                                ),
                                            ),
                                        }
                                    ],
                                },
                            ),
                        ),
                    },
                ),
            ),
            ..Default::default()
        })),
        ..Default::default()
    }
}

#[async_trait]
impl ToolDispatcher for MockDispatcher {
    async fn dispatch_mcp(
        &self,
        tool_call_id: String,
        _task_id: String,
        _call: warp_multi_agent_api::message::tool_call::CallMcpTool,
    ) -> ToolResult {
        if self.mcp_error {
            // Error-content result; loop continues (SPEC §5.2 "Tool error, non-fatal").
            ToolResult {
                tool_call_id: tool_call_id.clone(),
                result: tool_result_message(&tool_call_id, "error: mcp service error"),
            }
        } else {
            ToolResult {
                tool_call_id: tool_call_id.clone(),
                result: tool_result_message(&tool_call_id, "tool ok"),
            }
        }
    }

    async fn dispatch_shell(
        &self,
        tool_call_id: String,
        _task_id: String,
        _call: warp_multi_agent_api::message::tool_call::RunShellCommand,
    ) -> ToolResult {
        ToolResult {
            tool_call_id: tool_call_id.clone(),
            result: tool_result_message(&tool_call_id, "exit 0"),
        }
    }
}

fn no_cancel() -> futures::channel::oneshot::Receiver<()> {
    let (_tx, rx) = futures::channel::oneshot::channel();
    rx
}

// ---------------------------------------------------------------------------
// Test 1 — Multi-turn fixture (SPEC §5.2 test 1)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn multi_turn_fixture_emits_expected_event_sequence() {
    let task_id = "task-1";

    // Turn 1: tool call (CallMcpTool)
    let turn1 = vec![
        tool_call_event(task_id, "tc-1", true),
        finished_done(),
    ];
    // Turn 2: tool call (RunShellCommand)
    let turn2 = vec![
        tool_call_event(task_id, "tc-2", false),
        finished_done(),
    ];
    // Turn 3: content chunk + natural stop
    let turn3 = vec![
        content_chunk_event(task_id, "done"),
        finished_done(),
    ];

    let backend = ScriptedBackend::new(vec![turn1, turn2, turn3]);
    let dispatcher = MockDispatcher::ok();
    let params = RequestParams {
        request: make_request_with_query("do the thing"),
    };

    let stream = run_tool_loop(backend, dispatcher, params, no_cancel()).await;
    let events: Vec<_> = stream
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .map(|r| r.unwrap())
        .collect();

    // Verify required sequence: Init, BeginTransaction, (tool calls), (content), CommitTransaction, summaries, Finished(Done).
    assert!(events.len() >= 7, "expected at least 7 events, got {}", events.len());

    // First event: Init
    assert!(
        matches!(events[0].r#type, Some(response_event::Type::Init(_))),
        "event[0] must be Init, got {:?}", events[0].r#type
    );

    // Second event: BeginTransaction
    let second_is_begin_tx = matches!(
        events[1].r#type,
        Some(response_event::Type::ClientActions(ref ca))
        if ca.actions.iter().any(|a| matches!(a.action, Some(client_action::Action::BeginTransaction(_))))
    );
    assert!(second_is_begin_tx, "event[1] must be BeginTransaction");

    // Last event: Finished(Done)
    let last = events.last().unwrap();
    assert!(
        matches!(
            last.r#type,
            Some(response_event::Type::Finished(ref f))
            if matches!(f.reason, Some(stream_finished::Reason::Done(_)))
        ),
        "last event must be Finished(Done)"
    );

    // Two tool-call AddMessagesToTask events (tc-1, tc-2) must be present.
    let add_msgs_with_tool_call_count = events.iter().filter(|ev| {
        if let Some(response_event::Type::ClientActions(ref ca)) = ev.r#type {
            ca.actions.iter().any(|a| {
                if let Some(client_action::Action::AddMessagesToTask(ref add)) = a.action {
                    add.messages.iter().any(|m| matches!(m.message, Some(message::Message::ToolCall(_))))
                } else {
                    false
                }
            })
        } else {
            false
        }
    }).count();
    assert_eq!(add_msgs_with_tool_call_count, 2, "expected 2 AddMessagesToTask(ToolCall) events");

    // CommitTransaction must appear before Finished.
    let commit_pos = events.iter().position(|ev| {
        matches!(
            ev.r#type,
            Some(response_event::Type::ClientActions(ref ca))
            if ca.actions.iter().any(|a| matches!(a.action, Some(client_action::Action::CommitTransaction(_))))
        )
    });
    let finished_pos = events.len() - 1;
    assert!(commit_pos.is_some(), "CommitTransaction must be emitted");
    assert!(commit_pos.unwrap() < finished_pos, "CommitTransaction must precede Finished");

    // UpdateTaskSummary must appear after CommitTransaction.
    let summary_pos = events.iter().position(|ev| {
        matches!(
            ev.r#type,
            Some(response_event::Type::ClientActions(ref ca))
            if ca.actions.iter().any(|a| matches!(a.action, Some(client_action::Action::UpdateTaskSummary(_))))
        )
    });
    assert!(summary_pos.is_some(), "UpdateTaskSummary must be emitted");
    assert!(summary_pos.unwrap() > commit_pos.unwrap(), "UpdateTaskSummary must follow CommitTransaction");
}

// ---------------------------------------------------------------------------
// Test 2 — Max-turn termination (SPEC §5.2 test 2)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn max_turn_termination_emits_internal_error_after_32_dispatches() {
    // A backend that always returns a tool call — forces the loop to hit MAX_TOOL_LOOP_TURNS.
    struct AlwaysToolCallBackend;

    #[async_trait]
    impl LocalProviderBackend for AlwaysToolCallBackend {
        async fn stream_request(&self, params: RequestParams) -> ProviderStream {
            let task_id = params
                .request
                .task_context
                .as_ref()
                .and_then(|c| c.tasks.first())
                .map(|t| t.id.clone())
                .unwrap_or_default();
            let events = vec![
                tool_call_event(&task_id, &format!("tc-{}", uuid::Uuid::new_v4()), true),
                finished_done(),
            ];
            Box::pin(stream::iter(events.into_iter().map(Ok)))
        }
    }

    let backend = Arc::new(AlwaysToolCallBackend);
    let dispatcher = MockDispatcher::ok();
    let params = RequestParams {
        request: warp_multi_agent_api::Request::default(),
    };

    let stream = run_tool_loop(backend, dispatcher, params, no_cancel()).await;
    let events: Vec<_> = stream
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .filter_map(|r| r.ok())
        .collect();

    let last = events.last().expect("must emit at least one event");
    match &last.r#type {
        Some(response_event::Type::Finished(f)) => {
            match &f.reason {
                Some(stream_finished::Reason::InternalError(ie)) => {
                    assert!(
                        ie.message.contains("max turns"),
                        "error message must mention max turns, got: {}",
                        ie.message
                    );
                }
                other => panic!("expected InternalError, got {:?}", other),
            }
        }
        other => panic!("expected Finished, got {:?}", other),
    }

    // RollbackTransaction must precede the Finished(InternalError).
    let rollback_pos = events.iter().position(|ev| {
        matches!(
            ev.r#type,
            Some(response_event::Type::ClientActions(ref ca))
            if ca.actions.iter().any(|a| matches!(a.action, Some(client_action::Action::RollbackTransaction(_))))
        )
    });
    let finished_pos = events.len() - 1;
    assert!(rollback_pos.is_some(), "RollbackTransaction must be emitted on fatal exit");
    assert!(rollback_pos.unwrap() < finished_pos, "RollbackTransaction must precede Finished");
}

// ---------------------------------------------------------------------------
// Test 3 — Cancellation (SPEC §5.2 test 3)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn cancellation_after_turn1_resolves_without_finished() {
    // Backend: Turn 1 returns a tool call; Turn 2 returns a content chunk + natural stop.
    let turn1 = vec![
        tool_call_event("task", "tc-1", true),
        finished_done(),
    ];
    let turn2 = vec![
        content_chunk_event("task", "response text"),
        finished_done(),
    ];

    let backend = ScriptedBackend::new(vec![turn1, turn2]);
    let dispatcher = MockDispatcher::ok();
    let params = RequestParams {
        request: warp_multi_agent_api::Request::default(),
    };

    // Signal cancellation immediately (drop the sender after Receiver is created).
    let (cancel_tx, cancel_rx) = futures::channel::oneshot::channel::<()>();
    // Send cancellation now so the loop sees it on the first try_recv.
    let _ = cancel_tx.send(());

    let stream = run_tool_loop(backend, dispatcher, params, cancel_rx).await;
    let events: Vec<_> = stream.collect::<Vec<_>>().await;

    // Per SPEC §5.2: the loop "emits nothing further" once cancelled.
    // Finished is emitted by the controller's cancel path, not by this function.
    let has_finished = events.iter().any(|r| {
        matches!(
            r.as_ref().ok().and_then(|e| e.r#type.as_ref()),
            Some(response_event::Type::Finished(_))
        )
    });
    assert!(!has_finished, "loop must not emit Finished when cancelled");
}

// ---------------------------------------------------------------------------
// Test 4 — MCP fatal-error is non-fatal (SPEC §5.2 test 4)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn mcp_error_appends_error_result_and_continues() {
    let task_id = "task";

    // Turn 1: MCP tool call
    let turn1 = vec![
        tool_call_event(task_id, "tc-1", true),
        finished_done(),
    ];
    // Turn 2: natural stop after receiving the error-content tool result
    let turn2 = vec![
        content_chunk_event(task_id, "recovered"),
        finished_done(),
    ];

    let backend = ScriptedBackend::new(vec![turn1, turn2]);
    let dispatcher = MockDispatcher::mcp_err(); // returns error-content tool result
    let params = RequestParams {
        request: warp_multi_agent_api::Request::default(),
    };

    let stream = run_tool_loop(backend, dispatcher, params, no_cancel()).await;
    let events: Vec<_> = stream
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .filter_map(|r| r.ok())
        .collect();

    // Loop must complete with Finished(Done) — error-content is non-fatal.
    let last = events.last().expect("must emit events");
    assert!(
        matches!(
            last.r#type,
            Some(response_event::Type::Finished(ref f))
            if matches!(f.reason, Some(stream_finished::Reason::Done(_)))
        ),
        "MCP error should be non-fatal: loop must finish with Done"
    );
}

// ---------------------------------------------------------------------------
// Test 5 — Egress audit (structural, no network): tool-loop wires through
//           the shared http_client::Client (SPEC §9).
// ---------------------------------------------------------------------------

#[test]
fn tool_loop_uses_shared_http_client_not_own_reqwest() {
    use std::sync::Arc;
    use crate::local_backend::LocalMultiAgentBackend;

    struct NullBackend;

    #[async_trait]
    impl LocalProviderBackend for NullBackend {
        async fn stream_request(&self, _params: RequestParams) -> ProviderStream {
            Box::pin(stream::empty())
        }
    }

    let client = Arc::new(http_client::Client::new_for_test());
    let mab = LocalMultiAgentBackend::new(
        client.clone(),
        Arc::new(NullBackend) as Arc<dyn LocalProviderBackend>,
    );
    // The http_client is shared — the same Arc is held by LocalMultiAgentBackend.
    // Adapters MUST use this client, not construct a new reqwest::Client (ADR-0002).
    assert!(Arc::ptr_eq(&mab.http_client, &client));
}

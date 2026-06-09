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

struct ScriptedBackend {
    // Each element is the event sequence for one turn; popped in call order.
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

struct MockDispatcher {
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

    assert!(events.len() >= 7, "expected at least 7 events, got {}", events.len());

    // (a) Init is first, BeginTransaction is second.
    assert!(
        matches!(events[0].r#type, Some(response_event::Type::Init(_))),
        "event[0] must be Init, got {:?}", events[0].r#type
    );
    let second_is_begin_tx = matches!(
        events[1].r#type,
        Some(response_event::Type::ClientActions(ref ca))
        if ca.actions.iter().any(|a| matches!(a.action, Some(client_action::Action::BeginTransaction(_))))
    );
    assert!(second_is_begin_tx, "event[1] must be BeginTransaction");

    // (b) Finished(Done) is last.
    let last = events.last().unwrap();
    assert!(
        matches!(
            last.r#type,
            Some(response_event::Type::Finished(ref f))
            if matches!(f.reason, Some(stream_finished::Reason::Done(_)))
        ),
        "last event must be Finished(Done)"
    );

    // Collect positions of key events for ordered-sequence checks.
    let begin_tx_pos: usize = 1; // asserted above

    let add_msgs_positions: Vec<usize> = events.iter().enumerate().filter_map(|(i, ev)| {
        if let Some(response_event::Type::ClientActions(ref ca)) = ev.r#type {
            if ca.actions.iter().any(|a| {
                if let Some(client_action::Action::AddMessagesToTask(ref add)) = a.action {
                    add.messages.iter().any(|m| matches!(m.message, Some(message::Message::ToolCall(_))))
                } else {
                    false
                }
            }) { Some(i) } else { None }
        } else { None }
    }).collect();
    assert_eq!(add_msgs_positions.len(), 2, "expected 2 AddMessagesToTask(ToolCall) events");

    // (b) BeginTransaction precedes any tool-call events.
    for &pos in &add_msgs_positions {
        assert!(
            begin_tx_pos < pos,
            "BeginTransaction (pos {begin_tx_pos}) must precede AddMessagesToTask(ToolCall) (pos {pos})"
        );
    }

    let commit_pos = events.iter().position(|ev| {
        matches!(
            ev.r#type,
            Some(response_event::Type::ClientActions(ref ca))
            if ca.actions.iter().any(|a| matches!(a.action, Some(client_action::Action::CommitTransaction(_))))
        )
    }).expect("CommitTransaction must be emitted");
    let finished_pos = events.len() - 1;
    assert!(commit_pos < finished_pos, "CommitTransaction must precede Finished");

    let summary_pos = events.iter().position(|ev| {
        matches!(
            ev.r#type,
            Some(response_event::Type::ClientActions(ref ca))
            if ca.actions.iter().any(|a| matches!(a.action, Some(client_action::Action::UpdateTaskSummary(_))))
        )
    }).expect("UpdateTaskSummary must be emitted");
    assert!(summary_pos > commit_pos, "UpdateTaskSummary must follow CommitTransaction");

    let description_pos = events.iter().position(|ev| {
        matches!(
            ev.r#type,
            Some(response_event::Type::ClientActions(ref ca))
            if ca.actions.iter().any(|a| matches!(a.action, Some(client_action::Action::UpdateTaskDescription(_))))
        )
    }).expect("UpdateTaskDescription must be emitted");
    // (c) UpdateTaskDescription follows UpdateTaskSummary.
    assert!(
        description_pos > summary_pos,
        "UpdateTaskDescription (pos {description_pos}) must follow UpdateTaskSummary (pos {summary_pos})"
    );

    // (d) No RollbackTransaction on a clean run.
    let has_rollback = events.iter().any(|ev| {
        matches!(
            ev.r#type,
            Some(response_event::Type::ClientActions(ref ca))
            if ca.actions.iter().any(|a| matches!(a.action, Some(client_action::Action::RollbackTransaction(_))))
        )
    });
    assert!(!has_rollback, "RollbackTransaction must NOT be emitted on a clean run");
}

#[tokio::test]
async fn max_turn_termination_emits_internal_error_after_32_dispatches() {
    use std::sync::atomic::{AtomicUsize, Ordering};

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

    struct CountingDispatcher {
        dispatch_count: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl ToolDispatcher for CountingDispatcher {
        async fn dispatch_mcp(
            &self,
            tool_call_id: String,
            _task_id: String,
            _call: warp_multi_agent_api::message::tool_call::CallMcpTool,
        ) -> ToolResult {
            self.dispatch_count.fetch_add(1, Ordering::SeqCst);
            ToolResult {
                tool_call_id: tool_call_id.clone(),
                result: tool_result_message(&tool_call_id, "ok"),
            }
        }

        async fn dispatch_shell(
            &self,
            tool_call_id: String,
            _task_id: String,
            _call: warp_multi_agent_api::message::tool_call::RunShellCommand,
        ) -> ToolResult {
            self.dispatch_count.fetch_add(1, Ordering::SeqCst);
            ToolResult {
                tool_call_id: tool_call_id.clone(),
                result: tool_result_message(&tool_call_id, "ok"),
            }
        }
    }

    let dispatch_count = Arc::new(AtomicUsize::new(0));
    let backend = Arc::new(AlwaysToolCallBackend);
    let dispatcher = Arc::new(CountingDispatcher { dispatch_count: dispatch_count.clone() });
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

    let actual_dispatches = dispatch_count.load(Ordering::SeqCst);
    assert_eq!(
        actual_dispatches,
        super::MAX_TOOL_LOOP_TURNS,
        "loop must dispatch exactly MAX_TOOL_LOOP_TURNS ({}) times before stopping, got {}",
        super::MAX_TOOL_LOOP_TURNS,
        actual_dispatches,
    );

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

#[tokio::test]
async fn cancellation_after_turn1_resolves_without_finished() {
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

    let (cancel_tx, cancel_rx) = futures::channel::oneshot::channel::<()>();
    let _ = cancel_tx.send(());

    let stream = run_tool_loop(backend, dispatcher, params, cancel_rx).await;
    let events: Vec<_> = stream.collect::<Vec<_>>().await;

    let has_finished = events.iter().any(|r| {
        matches!(
            r.as_ref().ok().and_then(|e| e.r#type.as_ref()),
            Some(response_event::Type::Finished(_))
        )
    });
    assert!(!has_finished, "loop must not emit Finished when cancelled");
}

#[tokio::test]
async fn mcp_error_appends_error_result_and_continues() {
    let task_id = "task";

    let turn1 = vec![
        tool_call_event(task_id, "tc-1", true),
        finished_done(),
    ];
    let turn2 = vec![
        content_chunk_event(task_id, "recovered"),
        finished_done(),
    ];

    let backend = ScriptedBackend::new(vec![turn1, turn2]);
    let dispatcher = MockDispatcher::mcp_err();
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

#[tokio::test]
async fn update_task_actions_use_caller_task_id_not_phantom() {
    // Regression test: UpdateTaskSummary/UpdateTaskDescription must carry the task ID
    // from the incoming request, not a freshly-generated UUID that the persistence
    // layer has never seen.
    let caller_task_id = "caller-task-99";

    let request = warp_multi_agent_api::Request {
        task_context: Some(warp_multi_agent_api::request::TaskContext {
            tasks: vec![warp_multi_agent_api::Task {
                id: caller_task_id.into(),
                messages: vec![Message {
                    id: "msg-1".into(),
                    message: Some(message::Message::UserQuery(message::UserQuery {
                        query: "test".into(),
                        ..Default::default()
                    })),
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }),
        ..Default::default()
    };

    let backend = ScriptedBackend::new(vec![vec![
        content_chunk_event(caller_task_id, "answer"),
        finished_done(),
    ]]);
    let dispatcher = MockDispatcher::ok();
    let params = RequestParams { request };

    let stream = run_tool_loop(backend, dispatcher, params, no_cancel()).await;
    let events: Vec<_> = stream
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .filter_map(|r| r.ok())
        .collect();

    let summary_task_ids: Vec<String> = events.iter().filter_map(|ev| {
        if let Some(response_event::Type::ClientActions(ref ca)) = ev.r#type {
            ca.actions.iter().find_map(|a| {
                if let Some(client_action::Action::UpdateTaskSummary(ref u)) = a.action {
                    Some(u.task_id.clone())
                } else {
                    None
                }
            })
        } else {
            None
        }
    }).collect();

    let description_task_ids: Vec<String> = events.iter().filter_map(|ev| {
        if let Some(response_event::Type::ClientActions(ref ca)) = ev.r#type {
            ca.actions.iter().find_map(|a| {
                if let Some(client_action::Action::UpdateTaskDescription(ref u)) = a.action {
                    Some(u.task_id.clone())
                } else {
                    None
                }
            })
        } else {
            None
        }
    }).collect();

    assert_eq!(summary_task_ids, vec![caller_task_id], "UpdateTaskSummary must use caller task ID");
    assert_eq!(description_task_ids, vec![caller_task_id], "UpdateTaskDescription must use caller task ID");
}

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
    // Adapters must reuse this client, not construct a new reqwest::Client (ADR-0002).
    assert!(Arc::ptr_eq(&mab.http_client, &client));
}

/// Fixture: emits ContextWindowExceeded as the finished reason.
fn context_window_exceeded_event() -> ResponseEvent {
    ResponseEvent {
        r#type: Some(response_event::Type::Finished(
            response_event::StreamFinished {
                reason: Some(stream_finished::Reason::ContextWindowExceeded(
                    stream_finished::ContextWindowExceeded::default(),
                )),
                ..Default::default()
            },
        )),
    }
}

/// SPEC §5.2 loop termination condition 3: ContextWindowExceeded mid-loop (turn_count > 0)
/// must emit MoveMessagesToNewTask, synthesise a fresh task, and continue to completion.
/// If the brand-new task also exhausts context (turn_count == 0 after reset), the loop
/// must emit Finished(ContextWindowExceeded).
#[tokio::test]
async fn context_window_exceeded_mid_loop_emits_move_and_continues() {
    let task_id = "task-cwe";

    // Turn 1: tool call — increments turn_count to 1.
    let turn1 = vec![
        tool_call_event(task_id, "tc-cwe-1", true),
        finished_done(),
    ];
    // Turn 2: ContextWindowExceeded fires with pending_tool_calls empty (exhaustion signal).
    let turn2 = vec![context_window_exceeded_event()];
    // Turn 3 (new task): content chunk + natural stop.
    let turn3 = vec![
        content_chunk_event(task_id, "recovered after move"),
        finished_done(),
    ];

    let backend = ScriptedBackend::new(vec![turn1, turn2, turn3]);
    let dispatcher = MockDispatcher::ok();
    let params = RequestParams {
        request: make_request_with_query("big query"),
    };

    let stream = run_tool_loop(backend, dispatcher, params, no_cancel()).await;
    let events: Vec<_> = stream
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .filter_map(|r| r.ok())
        .collect();

    // Must emit MoveMessagesToNewTask.
    let has_move = events.iter().any(|ev| {
        matches!(
            ev.r#type,
            Some(response_event::Type::ClientActions(ref ca))
            if ca.actions.iter().any(|a| matches!(a.action, Some(client_action::Action::MoveMessagesToNewTask(_))))
        )
    });
    assert!(has_move, "ContextWindowExceeded mid-loop must emit MoveMessagesToNewTask");

    // Must NOT emit RollbackTransaction on the mid-loop CWE path.
    let has_rollback = events.iter().any(|ev| {
        matches!(
            ev.r#type,
            Some(response_event::Type::ClientActions(ref ca))
            if ca.actions.iter().any(|a| matches!(a.action, Some(client_action::Action::RollbackTransaction(_))))
        )
    });
    assert!(!has_rollback, "mid-loop ContextWindowExceeded must NOT emit RollbackTransaction");

    // Must complete with Finished(Done) since the new task succeeded.
    let last = events.last().expect("must emit events");
    assert!(
        matches!(
            last.r#type,
            Some(response_event::Type::Finished(ref f))
            if matches!(f.reason, Some(stream_finished::Reason::Done(_)))
        ),
        "loop must finish Done after successful task continuation, got {:?}", last.r#type
    );
}

/// SPEC §5.2 guard: if the brand-new task after MoveMessagesToNewTask immediately
/// hits ContextWindowExceeded (turn_count reset to 0), the loop must emit
/// Finished(ContextWindowExceeded) rather than loop forever.
#[tokio::test]
async fn context_window_exceeded_on_fresh_task_is_fatal() {
    let task_id = "task-cwe-fatal";

    // Turn 1: tool call — increments turn_count to 1.
    let turn1 = vec![
        tool_call_event(task_id, "tc-cwe-f1", true),
        finished_done(),
    ];
    // Turn 2: ContextWindowExceeded → triggers MoveMessagesToNewTask + reset.
    let turn2 = vec![context_window_exceeded_event()];
    // Turn 3 (fresh task, turn_count == 0): ContextWindowExceeded again → must be fatal.
    let turn3 = vec![context_window_exceeded_event()];

    let backend = ScriptedBackend::new(vec![turn1, turn2, turn3]);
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

    // First MoveMessagesToNewTask must still be emitted.
    let has_move = events.iter().any(|ev| {
        matches!(
            ev.r#type,
            Some(response_event::Type::ClientActions(ref ca))
            if ca.actions.iter().any(|a| matches!(a.action, Some(client_action::Action::MoveMessagesToNewTask(_))))
        )
    });
    assert!(has_move, "first MoveMessagesToNewTask must still be emitted");

    // Second ContextWindowExceeded must produce RollbackTransaction + Finished(ContextWindowExceeded).
    let has_rollback = events.iter().any(|ev| {
        matches!(
            ev.r#type,
            Some(response_event::Type::ClientActions(ref ca))
            if ca.actions.iter().any(|a| matches!(a.action, Some(client_action::Action::RollbackTransaction(_))))
        )
    });
    assert!(has_rollback, "second ContextWindowExceeded (turn_count==0) must emit RollbackTransaction");

    let last = events.last().expect("must emit events");
    assert!(
        matches!(
            last.r#type,
            Some(response_event::Type::Finished(ref f))
            if matches!(f.reason, Some(stream_finished::Reason::ContextWindowExceeded(_)))
        ),
        "second ContextWindowExceeded must produce Finished(ContextWindowExceeded), got {:?}", last.r#type
    );
}

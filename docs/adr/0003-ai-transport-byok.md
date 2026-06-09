# ADR-0003: AI transport — replace Warp-proxied `AIClient` with a direct-to-provider BYOK client

- **Status:** Accepted
- **Date:** 2026-06-08
- **Deciders:** project author

## Context

We keep Warp's native terminal⇄AI integration but must sever its dependency on Warp's backend and account. Today every LLM call is proxied through Warp's servers and authenticated with a Firebase bearer token; Warp's *server* also translates Warp's internal request format into provider-native API calls. "Keep the LLM, drop auth + network" is therefore a re-architecture of the AI transport, not a deletion.

## Technical context

From `architecture-map.md` §6 (AI map):

- The `AIClient` trait (`app/src/server/server_api/ai.rs:998`) has ~60 methods, but most are **cloud features** (task management, billing, conversation sync). The sole impl is `ServerApi`.
- The **actual chat/agent stream bypasses the trait**: `generate_multi_agent_output()` (`app/src/ai/agent/api/impl.rs:14` → `app/src/server/server_api.rs:1291`) POSTs a protobuf `warp_multi_agent_api::Request` and reads an SSE stream of protobuf `ResponseEvent`s. The provider translation happens **server-side today**.
- `ApiKeys` / `CustomEndpoint` (`crates/ai/src/api_keys.rs:23,36`) already model OpenAI/Anthropic/Google **and** a custom endpoint (url + key + models).
- Single injection point: `let ai_client = …get_ai_client()` at `app/src/lib.rs:1162`.
- **Codebase semantic search is server-side** (`GetRelevantFragmentsQuery`) — the deepest coupling.

## Decision drivers

- Preserve native, terminal-aware AI; BYO key; no Warp backend or account.
- Support OpenAI, Anthropic, Google, **and** a generic OpenAI-compatible / local (Ollama) endpoint.
- Minimize the rebuild surface; reuse existing model/key structures.

## Considered options

1. **`LocalAIClient` + `LocalMultiAgentBackend`** — pull the protobuf→provider translation client-side; inject locally.
2. **Local proxy shim** — a tiny localhost server replicating Warp's `/ai/multi-agent` contract. (Adds a process; conflicts with the zero-egress simplicity.)
3. **BYO-CLI only** — drop the native agent. Rejected: loses the differentiating depth (see ADR-0008).

## Decision

We will implement a **`LocalAIClient`** (functional local stubs for `get_feature_model_choices` / `get_available_harnesses` / `get_request_limit_info`; graceful errors for cloud-only methods) and a **`LocalMultiAgentBackend`** that translates `warp_multi_agent_api::Request` into provider-native calls (OpenAI / Anthropic / Google / custom-or-local), injected at `app/src/lib.rs:1162`. The protobuf→provider translation Warp does server-side is ported client-side. **`SearchCodebase` is dropped in P1** and re-added later atop a local embedding runtime.

## Consequences

- **Positive:** native AI with BYO keys and zero Warp backend; the `CustomEndpoint` path gives local/Ollama "for free."
- **Negative / cost:** porting Warp's server-side request translation client-side is the main engineering effort; codebase-search parity is deferred.
- **Neutral / follow-ups:** tool-call schemas already map closely to Anthropic's tool-use format; a local embedding runtime (e.g. `fastembed` + a local vector store) is a later workstream.

## Implementation notes (Wave 2.2)

**reqwest as a prod dep in `crates/ai`:** `ProviderError::Network(reqwest::Error)` holds the
`reqwest::Error` type directly, so `reqwest` must be a prod (not dev-only) dependency even though
no adapter stores a raw `reqwest::Client`. The defect intent — no adapter constructs its own
HTTP client, all traffic is gated through `http_client::Client` — is fully met. Migrating
`Network` to `Box<dyn Error>` or `String` is a Wave 2.3 API-break follow-up if desired.

**FieldMask path `"message.agent_output.text"`** in `AppendToMessageContent` is derived from
proto field naming conventions (`app/src/ai/agent/conversation.rs:2852`) and is not validated
by a proto reflection test in Wave 2.2. A sentinel test (`#[ignore]`) exists in
`crates/ai/src/local_backend/mod.rs`; replace it with a real integration test in Wave 2.3.

## References

- `architecture-map.md` §6.
- Source: `server_api/ai.rs:998`; `ai/agent/api/impl.rs:14`; `server_api.rs:1291`; `crates/ai/src/api_keys.rs:23,36`; `app/src/lib.rs:1162`.
- Related: ADR-0002 (egress), ADR-0004 (auth), ADR-0008 (AI scope), ADR-0011 (MCP).

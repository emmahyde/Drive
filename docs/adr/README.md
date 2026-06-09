# Architecture Decision Records

Format: Michael Nygard + MADR, extended with **Technical context** and **References** (see [0000-template.md](0000-template.md)).
Status values: **Proposed** · **Accepted** · **Needs-grill** · **Superseded**.

| # | Title | Status |
|---|-------|--------|
| [0001](0001-licensing-posture.md) | Licensing posture: fork-and-strip under AGPL-3.0 | Accepted |
| [0002](0002-zero-egress-invariant.md) | Zero-egress privacy invariant (enforced, not deleted) | Accepted |
| [0003](0003-ai-transport-byok.md) | AI transport: replace Warp-proxied `AIClient` with direct-to-provider BYOK | Accepted |
| [0004](0004-remove-auth-local-user.md) | Remove auth; run as a permanent local user | Accepted |
| [0005](0005-remove-telemetry.md) | Remove analytics / telemetry / crash reporting | Accepted |
| [0006](0006-local-persistence.md) | Keep Diesel/SQLite local-first; drop cloud-object sync | Accepted |
| [0007](0007-macos-metal-first.md) | macOS/Metal first; full cross-platform is roadmap | Accepted |
| [0008](0008-ai-scope.md) | AI scope: native BYOK agent + CLI-agent hosting + generic endpoint | Accepted |
| [0009](0009-cli-agent-integration-depth.md) | Multi-agent CLI integration — harness chassis + richest structured surface per agent | Accepted |
| [0010](0010-agent-assets-first-class.md) | Agent assets — discover in place, load natively, manage in-app | Accepted |
| [0011](0011-mcp-full-protocol.md) | MCP host — full protocol coverage, phased, consent-gated sampling | Accepted |
| [0012](0012-full-parity-definition-of-done.md) | Fidelity: full local parity = definition of done | Accepted |
| [0013](0013-mcp-config-propagation.md) | MCP server config — Drive as bidirectional config authority | Accepted |
| [0014](0014-token-budgets-primitive.md) | Token budgets as a first-class primitive (per-run, opt-in on exhaustion) | Accepted (mechanism deferred) |
| [0015](0015-secrets-vault-backend.md) | Secrets vault backend — OS keychain via `secure_storage` | Accepted (Linux/Windows audit deferred) |

*Accepted* ADRs are decided and grounded in `../architecture-map.md`. No ADRs are currently Needs-grill; the deferred threads (0014 enforcement mechanism, 0015 non-macOS fallback audit) reopen with their owning waves.

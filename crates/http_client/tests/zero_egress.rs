/// Zero-egress audit tests — ADR-0002 / SPEC §5.1 / ROADMAP Wave 1 gate.
///
/// A default-configured `Client` (empty allowlist) must deny requests to every
/// known telemetry/infra host.  These tests are the standing CI gate: if any
/// host is accidentally re-admitted, the corresponding assertion fails.
use http_client::{Client, ClientError};

/// Hosts that must NEVER be reachable on a default Drive build (ADR-0002,
/// SPEC §5.1 "Default emitters to eliminate").
const BLOCKED_HOSTS: &[&str] = &[
    "app.warp.dev",
    "rtc.app.warp.dev",
    "sessions.app.warp.dev",
    "releases.warp.dev",
    // Firebase
    "securetoken.googleapis.com",
    "identitytoolkit.googleapis.com",
    // RudderStack (production data plane)
    "hosted.rudderlabs.com",
    "dataplane.rudderstack.com",
    // Sentry
    "o1007651.ingest.sentry.io",
    "sentry.io",
    // GCP IAM / STS (managed-secrets path)
    "sts.amazonaws.com",
    "iamcredentials.googleapis.com",
];

fn assert_egress_denied(url: &str) {
    let client = Client::new();
    // Build the request synchronously — no async runtime needed because the
    // allowlist check happens before any I/O.
    let request = client
        .get(url)
        .build()
        .expect("request should build for a valid URL");

    // Drive the async fn to completion on a minimal single-threaded executor.
    let result = futures::executor::block_on(client.execute(request));

    match result {
        Err(ClientError::EgressDenied(host)) => {
            // Correct — the allowlist blocked this host.
            assert!(
                url.contains(&host),
                "EgressDenied host '{host}' should appear in url '{url}'"
            );
        }
        Err(ClientError::Reqwest(e)) => {
            panic!("expected EgressDenied for {url}, got reqwest error: {e}");
        }
        Ok(_) => {
            panic!("expected EgressDenied for {url} but request was allowed");
        }
    }
}

#[test]
fn default_client_blocks_all_telemetry_hosts() {
    for host in BLOCKED_HOSTS {
        let url = format!("https://{host}/test");
        assert_egress_denied(&url);
    }
}

#[test]
fn default_client_allows_localhost() {
    // Localhost must always be reachable (local_control, MCP stdio proxy, tests).
    // The request will fail with a connection-refused reqwest error, not EgressDenied.
    let client = Client::new();
    let request = client
        .get("http://localhost:19999/healthz")
        .build()
        .expect("request should build");
    let result = futures::executor::block_on(client.execute(request));
    assert!(
        !matches!(result, Err(ClientError::EgressDenied(_))),
        "localhost must not be blocked by the egress allowlist"
    );
}

#[test]
fn allowlisted_host_is_permitted() {
    let mut client = Client::new();
    client.set_egress_allowlist(vec!["api.anthropic.com".to_owned()]);
    let request = client
        .get("https://api.anthropic.com/v1/messages")
        .build()
        .expect("request should build");
    let result = futures::executor::block_on(client.execute(request));
    // Must not be an EgressDenied — a network error is fine (no real server).
    assert!(
        !matches!(result, Err(ClientError::EgressDenied(_))),
        "allowlisted host should not be blocked"
    );
}

/// Provider API hosts used by drive_providers — must be blocked by default (ADR-0002)
/// and only reachable when explicitly allowlisted by the caller who supplies the client.
const PROVIDER_HOSTS: &[&str] = &[
    "api.openai.com",
    "api.anthropic.com",
    "generativelanguage.googleapis.com",
];

#[test]
fn default_client_blocks_provider_hosts() {
    for host in PROVIDER_HOSTS {
        let url = format!("https://{host}/test");
        assert_egress_denied(&url);
    }
}

#[test]
// This test makes real TCP connection attempts per host.  In sandboxed CI the
// connections will be refused or time out, but that is fine: any error except
// `EgressDenied` confirms the allowlist pass-through is working.  The single-
// host `allowlisted_host_is_permitted` test above uses the same pattern.
fn provider_host_is_reachable_when_allowlisted() {
    for host in PROVIDER_HOSTS {
        let mut client = Client::new();
        client.set_egress_allowlist(vec![host.to_string()]);
        let url = format!("https://{host}/v1/test");
        let request = client.get(&url).build().expect("should build");
        let result = futures::executor::block_on(client.execute(request));
        assert!(
            !matches!(result, Err(ClientError::EgressDenied(_))),
            "allowlisted provider host '{host}' must not be blocked"
        );
    }
}

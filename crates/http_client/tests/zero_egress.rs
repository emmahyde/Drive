// ADR-0002 / SPEC §5.1 standing gate — re-admission of any blocked host fails CI.
use http_client::{Client, ClientError};

const BLOCKED_HOSTS: &[&str] = &[
    "app.warp.dev",
    "rtc.app.warp.dev",
    "sessions.app.warp.dev",
    "releases.warp.dev",
    "securetoken.googleapis.com",
    "identitytoolkit.googleapis.com",
    "hosted.rudderlabs.com",
    "dataplane.rudderstack.com",
    "o1007651.ingest.sentry.io",
    "sentry.io",
    "sts.amazonaws.com",
    "iamcredentials.googleapis.com",
];

fn assert_egress_denied(url: &str) {
    let client = Client::new();
    let request = client
        .get(url)
        .build()
        .expect("request should build for a valid URL");

    let result = futures::executor::block_on(client.execute(request));

    match result {
        Err(ClientError::EgressDenied(host)) => {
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
    assert!(
        !matches!(result, Err(ClientError::EgressDenied(_))),
        "allowlisted host should not be blocked"
    );
}

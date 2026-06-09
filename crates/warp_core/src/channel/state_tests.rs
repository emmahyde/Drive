use super::{ChannelState, WarpServerConfig, derive_http_origin_from_ws_url};

// Wave-1 egress audit (ADR-0002): RTC, session-sharing, Firebase must be absent from production config.
// server_root_url (app.warp.dev) is stripped in Wave 2.4.
const WAVE1_FORBIDDEN_HOSTS: &[&str] = &[
    "rtc.app.warp.dev",
    "sessions.app.warp.dev",
    "identitytoolkit.googleapis.com",
    "securetoken.googleapis.com",
];

fn host_of(url: &str) -> Option<String> {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned))
}

#[test]
fn egress_audit_wave1_stripped_hosts_absent_from_production_config() {
    let cfg = WarpServerConfig::production();
    // server_root_url still points to app.warp.dev (Wave 2.4 removes it).
    let candidates: &[&str] = &[
        &cfg.rtc_server_url,
        cfg.session_sharing_server_url.as_deref().unwrap_or(""),
        &cfg.firebase_auth_api_key,
    ];
    for url in candidates {
        if url.is_empty() {
            continue;
        }
        if let Some(host) = host_of(url) {
            assert!(
                !WAVE1_FORBIDDEN_HOSTS.contains(&host.as_str()),
                "production config URL {url:?} resolves to Wave-1 forbidden host {host:?} (ADR-0002)"
            );
        }
    }
    assert!(
        cfg.firebase_auth_api_key.is_empty(),
        "firebase_auth_api_key must be empty in production config (ADR-0002)"
    );
    assert!(
        cfg.rtc_server_url.is_empty(),
        "rtc_server_url must be empty in Drive production config (ADR-0002)"
    );
    assert!(
        cfg.session_sharing_server_url.is_none(),
        "session_sharing_server_url must be None in Drive production config (ADR-0002)"
    );
}

#[test]
#[ignore = "Wave 2.4: server_root_url must be emptied when Warp-cloud GraphQL is removed"]
fn server_root_url_empty_after_wave_2_4() {
    assert!(
        WarpServerConfig::production().server_root_url.is_empty(),
        "server_root_url still points to app.warp.dev — remove it in Wave 2.4 (ADR-0002)"
    );
}

#[test]
fn channel_state_session_sharing_url_is_none() {
    assert!(ChannelState::session_sharing_server_url().is_none());
}

#[test]
fn rtc_http_url_is_empty_end_to_end() {
    assert!(ChannelState::rtc_http_url().is_empty());
    assert!(derive_http_origin_from_ws_url("").is_none());
}

#[test]
fn wss_becomes_https_and_strips_path() {
    let got = derive_http_origin_from_ws_url("wss://rtc.app.warp.dev/graphql/v2");
    assert_eq!(got.as_deref(), Some("https://rtc.app.warp.dev"));
}

#[test]
fn ws_becomes_http_and_preserves_port() {
    let got = derive_http_origin_from_ws_url("ws://localhost:8080/graphql/v2");
    assert_eq!(got.as_deref(), Some("http://localhost:8080"));
}

#[test]
fn unparseable_input_returns_none() {
    assert!(derive_http_origin_from_ws_url("not a url").is_none());
    assert!(derive_http_origin_from_ws_url("https://app.warp.dev").is_none());
}

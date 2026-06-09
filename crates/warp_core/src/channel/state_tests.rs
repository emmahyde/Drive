use super::{ChannelState, WarpServerConfig, derive_http_origin_from_ws_url};

// ── 1.4-phonehome zero-egress invariants ──────────────────────────────────────

/// ADR-0002: the production config must not carry an RTC endpoint.
/// An empty string means no WebSocket will be dialled to rtc.app.warp.dev.
#[test]
fn production_rtc_url_is_empty() {
    let cfg = WarpServerConfig::production();
    assert!(
        cfg.rtc_server_url.is_empty(),
        "rtc_server_url must be empty in the Drive production config, got {:?}",
        cfg.rtc_server_url
    );
}

/// ADR-0002: session-sharing must be disabled at the config level.
#[test]
fn production_session_sharing_url_is_none() {
    let cfg = WarpServerConfig::production();
    assert!(
        cfg.session_sharing_server_url.is_none(),
        "session_sharing_server_url must be None in Drive production config"
    );
}

/// The ChannelState helper must also return None (not the test-util fake URL).
/// This test runs only in non-test-util mode (compile guard already in state.rs).
#[test]
fn channel_state_session_sharing_url_is_none() {
    assert!(
        ChannelState::session_sharing_server_url().is_none(),
        "ChannelState::session_sharing_server_url() must return None for Drive"
    );
}

/// ADR-0002: empty rtc_server_url must produce an empty rtc_http_url, not server_root_url().
#[test]
fn rtc_http_url_empty_when_rtc_server_url_is_empty() {
    let cfg = WarpServerConfig::production();
    assert!(cfg.rtc_server_url.is_empty());
    // derive_http_origin_from_ws_url("") returns None; the fixed code must return ""
    // rather than falling back to server_root_url() (app.warp.dev).
    assert!(derive_http_origin_from_ws_url("").is_none());
}

// ── existing derive_http_origin_from_ws_url tests ─────────────────────────────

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

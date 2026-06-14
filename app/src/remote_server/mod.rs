// Re-exports from the external remote_server crate for items that
// callers still reference as `crate::remote_server::<item>`.
pub use ::remote_server::client;
pub use ::remote_server::manager;
pub use ::remote_server::proto;
pub use ::remote_server::protocol;
pub use ::remote_server::repo_metadata_proto;
pub use ::remote_server::setup;

#[cfg(not(target_family = "wasm"))]
pub mod auth_context;
#[cfg(not(target_family = "wasm"))]
pub mod codebase_index_model;
#[cfg(not(target_family = "wasm"))]
mod codebase_index_status;
pub mod diff_state_proto;
#[cfg(not(target_family = "wasm"))]
pub mod diff_state_tracker;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod handoff_snapshot;
#[cfg(not(target_family = "wasm"))]
pub mod server_buffer_tracker;
#[cfg(not(target_family = "wasm"))]
pub mod server_model;
#[cfg(not(target_family = "wasm"))]
pub mod ssh_transport;
#[cfg(unix)]
pub mod unix;


/// Run the `remote-server-proxy` subcommand.
#[cfg(unix)]
pub fn run_proxy(identity_key: String) -> anyhow::Result<()> {
    unix::proxy::run(&identity_key)
}

#[cfg(not(unix))]
pub fn run_proxy(_identity_key: String) -> anyhow::Result<()> {
    anyhow::bail!("remote-server-proxy is not supported on this platform")
}

/// Run the `remote-server-daemon` subcommand.
#[cfg(unix)]
pub fn run_daemon(identity_key: String) -> anyhow::Result<()> {
    unix::run_daemon(identity_key)
}

#[cfg(not(unix))]
pub fn run_daemon(_identity_key: String) -> anyhow::Result<()> {
    anyhow::bail!("remote-server-daemon is not supported on this platform")
}

/// Stub — remote server manager is not initialized in Drive (SPEC §5.9.2).
#[cfg(not(target_family = "wasm"))]
pub fn wire_auth_token_rotation(_ctx: &mut warpui::AppContext) {}

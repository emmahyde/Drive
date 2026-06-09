mod collector;
mod context;
pub mod context_provider;
mod events;
mod macros;
pub mod rudder_message;
pub mod secret_redaction;

use std::fs::File;
#[cfg(not(target_family = "wasm"))]
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};

use anyhow::Result;
pub use collector::*;
pub use context::telemetry_context;
pub use events::*;
use rudder_message::BatchMessageItem as RudderBatchMessage;
use warpui::telemetry::Event;

use crate::auth::UserUid;
use crate::features::FeatureFlag;
use crate::server::telemetry_ext::TelemetryExt;
use crate::settings::PrivacySettingsSnapshot;
use crate::ChannelState;

/// Filename for file where telemetry events are written on app quit.
const RUDDER_TELEMETRY_EVENTS_FILE_NAME: &str = "rudder_telemetry_events.json";

/// Filepath where the Rudder events should be written on app quit.
fn rudder_event_file_path() -> PathBuf {
    warp_core::paths::secure_state_dir()
        .unwrap_or_else(warp_core::paths::state_dir)
        .join(RUDDER_TELEMETRY_EVENTS_FILE_NAME)
}

/// Removes all telemetry events from the app telemetry event queue.
pub fn clear_event_queue() {
    let _ = warpui::telemetry::flush_events();
}

pub struct TelemetryApi;

impl Default for TelemetryApi {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryApi {
    pub fn new() -> Self {
        Self
    }

    // Drains the global event queue and discards events (ADR-0005); returns drain count.
    pub async fn flush_events(&self, settings_snapshot: PrivacySettingsSnapshot) -> Result<usize> {
        let events = warpui::telemetry::flush_events();
        let event_count = events.len();

        #[cfg(not(target_family = "wasm"))]
        if FeatureFlag::SendTelemetryToFile.is_enabled() {
            self.persist_events_to_telemetry_log_file(events)?;
        }

        // ADR-0005: no outbound network path; events are discarded after optional file logging.
        let _ = settings_snapshot;

        Ok(event_count)
    }

    /// Removes any persisted telemetry file without reading or sending its contents.
    pub async fn flush_persisted_events_to_rudder(
        &self,
        path: &Path,
        _settings_snapshot: PrivacySettingsSnapshot,
    ) -> Result<()> {
        if path.exists() {
            std::fs::remove_file(path)?;
            log::info!("Removed persisted telemetry file without sending (ADR-0005)");
        }
        Ok(())
    }

    /// Writes the last `max_event_count` events into disk. This is useful for persisting events
    /// where we can't make a network call to Rudder (such as when the app quits). To flush these
    /// events to Rudder, call `flush_events_to_rudder_from_disk`.
    pub fn flush_and_persist_events(
        &self,
        max_event_count: usize,
        settings_snapshot: PrivacySettingsSnapshot,
    ) -> Result<()> {
        self.flush_and_persist_events_at_path(
            max_event_count,
            settings_snapshot,
            rudder_event_file_path(),
        )
    }

    fn flush_and_persist_events_at_path(
        &self,
        max_event_count: usize,
        settings_snapshot: PrivacySettingsSnapshot,
        path: impl AsRef<Path>,
    ) -> Result<()> {
        if settings_snapshot.should_disable_telemetry() {
            log::info!("Not writing queued events to disk because telemetry is disabled.");
            return Result::Ok(());
        }

        let events = warpui::telemetry::flush_events();
        // Queue is always empty (ADR-0005: record_event is a no-op); skip the write if so.
        if events.is_empty() {
            return Ok(());
        }

        log::info!("Writing queued events to disk.");
        let file = File::create(path)?;

        if events.len() > max_event_count {
            log::error!("More telemetry events in queue than the limit to persist")
        }

        self.persist_events_at_path(&file, max_event_count, events)?;

        Ok(())
    }

    fn persist_events_at_path(
        &self,
        file: &File,
        max_event_count: usize,
        events: Vec<Event>,
    ) -> Result<()> {
        let rudder_events_to_persist: Vec<_> = events
            .into_iter()
            .rev()
            .take(max_event_count)
            .map(TelemetryExt::to_rudder_batch_message)
            .filter_map(|message| (!message.contains_ugc).then_some(message.message))
            .collect();
        serde_json::to_writer(file, &rudder_events_to_persist)?;
        Ok(())
    }

    #[cfg(not(target_family = "wasm"))]
    fn persist_events_to_telemetry_log_file(&self, events: Vec<Event>) -> Result<()> {
        let log_directory = warp_logging::log_directory()?;
        let telemetry_file_path = log_directory.join(&*ChannelState::telemetry_file_name());

        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&telemetry_file_path)?;

        self.persist_events_at_path(&file, events.len(), events)
    }

    /// Sends a `TelemetryEvent` to the Rudderstack API.
    pub async fn send_telemetry_event(
        &self,
        user_id: Option<UserUid>,
        anonymous_id: String,
        event: impl warp_core::telemetry::TelemetryEvent,
        _settings_snapshot: PrivacySettingsSnapshot,
    ) -> Result<()> {
        // ADR-0005: record into the no-op store; no network call is ever made.
        let _ = warpui::telemetry::create_event(
            user_id.map(|uid| uid.as_string()),
            anonymous_id,
            event.name().into(),
            event.payload(),
            event.contains_ugc(),
            warpui::time::get_current_time(),
        );
        Ok(())
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

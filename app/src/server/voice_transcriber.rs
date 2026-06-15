use async_trait::async_trait;
use warpui::{Entity, SingletonEntity};

use super::server_api::TranscribeError;
use crate::voice::transcriber::Transcriber;

/// Voice transcription via a cloud endpoint is not available in Drive (zero-egress mode).
/// All transcription attempts immediately return an error.
pub struct ServerVoiceTranscriber;

impl ServerVoiceTranscriber {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ServerVoiceTranscriber {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl Transcriber for ServerVoiceTranscriber {
    async fn transcribe(&self, _wav_base64: String) -> Result<String, TranscribeError> {
        Err(TranscribeError::Other(
            anyhow::anyhow!("Voice transcription requires a cloud connection (zero-egress mode)"),
        ))
    }
}

impl Entity for ServerVoiceTranscriber {
    type Event = ();
}

impl SingletonEntity for ServerVoiceTranscriber {}

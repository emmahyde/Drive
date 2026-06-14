//! Local codebase embedding store — Phase A.
//!
//! Replaces the cloud `StoreClient for ServerApi` impl (whose every method is a
//! `send_graphql_request` to Warp's embedding service) with a local store, so the
//! `ServerApiProvider` god-object can be unhooked (see
//! `docs/plans/wave-2.4-serverapi-unwind.md`).
//!
//! Product rule: *Ollama running → embed with `nomic-embed-text`; otherwise do not
//! embed.* Phase A implements the "otherwise" branch only — every method is a no-op
//! (identical to [`MockStoreClient`](super::store_client::MockStoreClient)) — while
//! probing Ollama so the capability is detected and logged. Phase B (a later project
//! phase) fills the Ollama-present path: `nomic-embed-text` embedding generation,
//! local vector persistence, cosine retrieval, and local Merkle dedup.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use super::store_client::{IntermediateNode, StoreClient};
use super::{
    CodebaseContextConfig, ContentHash, EmbeddingConfig, Error, Fragment, NodeHash, RepoMetadata,
};

/// Host/port where an Ollama server is expected (localhost only — never egress).
const OLLAMA_ADDR: &str = "127.0.0.1:11434";
/// Embedding model Phase B will request from Ollama.
const EMBED_MODEL: &str = "nomic-embed-text";

/// Local replacement for the cloud embedding `StoreClient`.
///
/// Phase A: no-op store that records whether Ollama is reachable. Phase B will use
/// `ollama_available` to gate real embedding generation.
pub struct LocalEmbeddingStore {
    /// Whether an Ollama server answered at [`OLLAMA_ADDR`] when this store was built.
    /// Phase A only logs it; Phase B gates `nomic-embed-text` embedding on it.
    #[allow(dead_code)]
    ollama_available: bool,
}

impl LocalEmbeddingStore {
    pub fn new() -> Self {
        let ollama_available = probe_ollama();
        if ollama_available {
            log::info!(
                "[codebase-index] Ollama reachable at {OLLAMA_ADDR}; \
                 local embedding with `{EMBED_MODEL}` lands in Phase B (no-op for now)."
            );
        } else {
            log::info!(
                "[codebase-index] Ollama not reachable at {OLLAMA_ADDR}; \
                 codebase embeddings disabled (do not embed)."
            );
        }
        Self { ollama_available }
    }
}

impl Default for LocalEmbeddingStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Best-effort, non-blocking-ish reachability probe for a local Ollama server.
/// A refused connection (Ollama not running) returns immediately; the short timeout
/// only applies to a non-responsive host. Localhost only — does not touch egress.
#[cfg(not(target_family = "wasm"))]
fn probe_ollama() -> bool {
    use std::net::{TcpStream, ToSocketAddrs};

    OLLAMA_ADDR
        .to_socket_addrs()
        .ok()
        .and_then(|mut addrs| addrs.next())
        .map(|addr| TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok())
        .unwrap_or(false)
}

#[cfg(target_family = "wasm")]
fn probe_ollama() -> bool {
    false
}

#[cfg_attr(not(target_family = "wasm"), async_trait::async_trait)]
#[cfg_attr(target_family = "wasm", async_trait::async_trait(?Send))]
impl StoreClient for LocalEmbeddingStore {
    async fn update_intermediate_nodes(
        &self,
        _embedding_config: EmbeddingConfig,
        _nodes: Vec<IntermediateNode>,
    ) -> Result<HashMap<NodeHash, bool>, Error> {
        Ok(HashMap::new())
    }

    async fn generate_embeddings(
        &self,
        _embedding_config: EmbeddingConfig,
        _fragments: Vec<Fragment>,
        _root_hash: NodeHash,
        _repo_metadata: RepoMetadata,
    ) -> Result<HashMap<ContentHash, bool>, Error> {
        // Phase A: do not embed. Phase B embeds via Ollama `nomic-embed-text`.
        Ok(HashMap::new())
    }

    async fn populate_merkle_tree_cache(
        &self,
        _embedding_config: EmbeddingConfig,
        _root_hash: NodeHash,
        _repo_metadata: RepoMetadata,
    ) -> Result<bool, Error> {
        Ok(true)
    }

    async fn sync_merkle_tree(
        &self,
        _nodes: Vec<NodeHash>,
        _embedding_config: EmbeddingConfig,
    ) -> Result<HashSet<NodeHash>, Error> {
        Ok(HashSet::new())
    }

    async fn rerank_fragments(
        &self,
        _query: String,
        fragments: Vec<Fragment>,
    ) -> Result<Vec<Fragment>, Error> {
        // No local embeddings yet — preserve input order.
        Ok(fragments)
    }

    async fn get_relevant_fragments(
        &self,
        _embedding_config: EmbeddingConfig,
        _query: String,
        _root_hash: NodeHash,
        _repo_metadata: RepoMetadata,
    ) -> Result<Vec<ContentHash>, Error> {
        Ok(Vec::new())
    }

    async fn codebase_context_config(&self) -> Result<CodebaseContextConfig, Error> {
        Ok(CodebaseContextConfig {
            embedding_config: EmbeddingConfig::default(),
            embedding_cadence: Duration::from_secs(300),
        })
    }
}

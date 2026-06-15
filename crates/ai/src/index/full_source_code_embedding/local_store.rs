//! Local codebase embedding store — Phase B.
//!
//! Phase A probed Ollama and stubbed every StoreClient method as a no-op.
//! Phase B gates on `ollama_available` and, when Ollama is reachable, calls
//! `nomic-embed-text` to produce real embeddings, stores them in an in-memory
//! cache, and ranks retrieved fragments by cosine similarity.
//!
//! Product rule: *Ollama running → embed; Ollama absent → do not embed.*
//! The cache is per-process (not persisted); on restart embeddings are
//! re-generated on demand.

use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::store_client::{IntermediateNode, StoreClient};
use super::{
    CodebaseContextConfig, ContentHash, EmbeddingConfig, Error, Fragment, NodeHash, RepoMetadata,
};

/// Host/port where an Ollama server is expected (localhost only — never egress).
const OLLAMA_ADDR: &str = "127.0.0.1:11434";
/// HTTP endpoint for Ollama embedding generation.
const OLLAMA_EMBED_URL: &str = "http://127.0.0.1:11434/api/embeddings";
/// Embedding model used for codebase indexing.
const EMBED_MODEL: &str = "nomic-embed-text";
/// Maximum fragments to embed in one call (avoids very large request bodies).
const EMBED_BATCH_SIZE: usize = 32;

/// Local replacement for the cloud embedding `StoreClient`.
///
/// Phase B: when Ollama is reachable, embeds fragments via `nomic-embed-text`
/// and ranks search results by cosine similarity against the query embedding.
/// When Ollama is absent, every method falls back to the Phase A no-op.
pub struct LocalEmbeddingStore {
    ollama_available: bool,
    client: reqwest::Client,
    /// content-hash (hex string) → embedding vector
    embeddings: Arc<Mutex<HashMap<String, Vec<f32>>>>,
    /// root-hash (hex string) → set of content-hash keys belonging to that repo
    repo_hashes: Arc<Mutex<HashMap<String, HashSet<String>>>>,
}

impl LocalEmbeddingStore {
    pub fn new() -> Self {
        let ollama_available = probe_ollama();
        if ollama_available {
            log::info!(
                "[codebase-index] Ollama reachable at {OLLAMA_ADDR}; \
                 embedding with `{EMBED_MODEL}` (Phase B active)."
            );
        } else {
            log::info!(
                "[codebase-index] Ollama not reachable at {OLLAMA_ADDR}; \
                 codebase embeddings disabled (do not embed)."
            );
        }
        Self {
            ollama_available,
            client: reqwest::Client::new(),
            embeddings: Arc::new(Mutex::new(HashMap::new())),
            repo_hashes: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl Default for LocalEmbeddingStore {
    fn default() -> Self {
        Self::new()
    }
}

// ── Ollama wire types ──────────────────────────────────────────────────────────

#[derive(Serialize)]
struct EmbedRequest<'a> {
    model: &'a str,
    prompt: &'a str,
}

#[derive(Deserialize)]
struct EmbedResponse {
    embedding: Vec<f32>,
}

// ── Helpers ───────────────────────────────────────────────────────────────────

async fn embed_text(client: &reqwest::Client, text: &str) -> Result<Vec<f32>, anyhow::Error> {
    let resp = client
        .post(OLLAMA_EMBED_URL)
        .timeout(Duration::from_secs(30))
        .json(&EmbedRequest {
            model: EMBED_MODEL,
            prompt: text,
        })
        .send()
        .await?
        .error_for_status()?
        .json::<EmbedResponse>()
        .await?;
    Ok(resp.embedding)
}

fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let norm_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norm_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm_a == 0.0 || norm_b == 0.0 {
        0.0
    } else {
        dot / (norm_a * norm_b)
    }
}

// ── StoreClient impl ──────────────────────────────────────────────────────────

#[cfg_attr(not(target_family = "wasm"), async_trait::async_trait)]
#[cfg_attr(target_family = "wasm", async_trait::async_trait(?Send))]
impl StoreClient for LocalEmbeddingStore {
    async fn update_intermediate_nodes(
        &self,
        _embedding_config: EmbeddingConfig,
        _nodes: Vec<IntermediateNode>,
    ) -> Result<HashMap<NodeHash, bool>, Error> {
        // Intermediate (non-leaf) nodes are Merkle dedup only; local store has
        // no remote persistence to check, so every node is treated as new.
        Ok(HashMap::new())
    }

    async fn generate_embeddings(
        &self,
        _embedding_config: EmbeddingConfig,
        fragments: Vec<Fragment>,
        root_hash: NodeHash,
        _repo_metadata: RepoMetadata,
    ) -> Result<HashMap<ContentHash, bool>, Error> {
        if !self.ollama_available {
            return Ok(HashMap::new());
        }

        let root_key = root_hash.to_string();
        let mut result = HashMap::with_capacity(fragments.len());

        for batch in fragments.chunks(EMBED_BATCH_SIZE) {
            for fragment in batch {
                let hash_key = fragment.content_hash().to_string();

                // Skip if already cached — check under lock, release immediately.
                let already_cached = self
                    .embeddings
                    .lock()
                    .unwrap()
                    .contains_key(&hash_key);

                if already_cached {
                    self.repo_hashes
                        .lock()
                        .unwrap()
                        .entry(root_key.clone())
                        .or_default()
                        .insert(hash_key);
                    result.insert(fragment.content_hash().clone(), true);
                    continue;
                }

                match embed_text(&self.client, fragment.content()).await {
                    Ok(embedding) => {
                        self.embeddings
                            .lock()
                            .unwrap()
                            .insert(hash_key.clone(), embedding);
                        self.repo_hashes
                            .lock()
                            .unwrap()
                            .entry(root_key.clone())
                            .or_default()
                            .insert(hash_key);
                        result.insert(fragment.content_hash().clone(), true);
                    }
                    Err(e) => {
                        log::warn!("[codebase-index] Ollama embedding failed: {e}");
                        result.insert(fragment.content_hash().clone(), false);
                    }
                }
            }
        }

        Ok(result)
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
        nodes: Vec<NodeHash>,
        _embedding_config: EmbeddingConfig,
    ) -> Result<HashSet<NodeHash>, Error> {
        // Local store has no remote persistence — treat every node as dirty.
        Ok(nodes.into_iter().collect())
    }

    async fn rerank_fragments(
        &self,
        query: String,
        fragments: Vec<Fragment>,
    ) -> Result<Vec<Fragment>, Error> {
        if !self.ollama_available || fragments.is_empty() {
            return Ok(fragments);
        }

        let query_embedding = match embed_text(&self.client, &query).await {
            Ok(e) => e,
            Err(err) => {
                log::warn!("[codebase-index] Ollama query embedding failed, preserving order: {err}");
                return Ok(fragments);
            }
        };

        // Score each fragment; fragments with no cached embedding score 0.
        let mut scored: Vec<(f32, Fragment)> = fragments
            .into_iter()
            .map(|f| {
                let score = {
                    let cache = self.embeddings.lock().unwrap();
                    cache
                        .get(&f.content_hash().to_string())
                        .map(|emb| cosine_similarity(&query_embedding, emb))
                        .unwrap_or(0.0)
                };
                (score, f)
            })
            .collect();

        scored.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        Ok(scored.into_iter().map(|(_, f)| f).collect())
    }

    async fn get_relevant_fragments(
        &self,
        _embedding_config: EmbeddingConfig,
        query: String,
        root_hash: NodeHash,
        _repo_metadata: RepoMetadata,
    ) -> Result<Vec<ContentHash>, Error> {
        if !self.ollama_available {
            return Ok(Vec::new());
        }

        let query_embedding = match embed_text(&self.client, &query).await {
            Ok(e) => e,
            Err(err) => {
                log::warn!("[codebase-index] Ollama query embedding failed: {err}");
                return Ok(Vec::new());
            }
        };

        // Collect the set of content hashes belonging to this repo, then drop
        // the lock before acquiring the embeddings lock to avoid lock ordering issues.
        let root_key = root_hash.to_string();
        let repo_set: Option<HashSet<String>> = self
            .repo_hashes
            .lock()
            .unwrap()
            .get(&root_key)
            .cloned();

        // Score only embeddings that belong to the requested repository.
        let mut scored: Vec<(f32, ContentHash)> = {
            let cache = self.embeddings.lock().unwrap();
            cache
                .iter()
                .filter(|(hash_str, _)| {
                    repo_set.as_ref().map_or(false, |s| s.contains(*hash_str))
                })
                .filter_map(|(hash_str, emb)| {
                    ContentHash::from_str(hash_str).ok().map(|h| {
                        (cosine_similarity(&query_embedding, emb), h)
                    })
                })
                .collect()
        };

        scored.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        Ok(scored.into_iter().map(|(_, h)| h).collect())
    }

    async fn codebase_context_config(&self) -> Result<CodebaseContextConfig, Error> {
        Ok(CodebaseContextConfig {
            embedding_config: EmbeddingConfig::default(),
            embedding_cadence: Duration::from_secs(300),
        })
    }
}

// ── Ollama reachability probe ─────────────────────────────────────────────────

/// Best-effort, non-blocking-ish reachability probe for a local Ollama server.
/// A refused connection returns immediately; the short timeout only applies to
/// a non-responsive host. Localhost only — does not touch egress.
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

mod embedder;
mod facts;
mod import;
mod limits;
mod look_back;
mod noting;
mod question;
mod recall;
mod types;

use std::{path::Path, time::Duration};

use jiff::{Timestamp, tz::TimeZone};
use tokio::time::Instant;

use crate::clients::remote_embeddings::RemoteEmbeddings;
use crate::error_chain::error_chain;
use crate::features::assistant::{GaveUp, LookBackReport};
use crate::storage::{
    ForgetReceipt, ImportReceipt, MemoryId, MemoryRepository, MemorySummary, SourceId, Speaker,
};

pub(crate) use embedder::{EmbedError, EmbedderState};
pub(crate) use facts::{facts_message, new_facts_message};
pub(crate) use limits::{LimitNotes, has_new_limit_waiting, limits_for, with_limits};
pub(crate) use noting::FactNoter;
pub(crate) use recall::{MAX_CONTEXT_DOCUMENTS, RecallMode};
pub(crate) use types::{IdlePass, MemoryError, MemoryStatus, RecallSnapshot};

use embedder::{EmbedKind, Embedder};
pub(crate) use look_back::START_FIELD;
use look_back::{LOOK_BACK_DEADLINE, Looked, Query, UNASKED_BAR};

/// How long a foreground recall waits for an in-flight idle embedding.
const RECALL_QUEUE_WAIT: Duration = Duration::from_secs(2);
const IDLE_PAGE_SIZE: usize = 4;

/// Long-term memory: SQLite (via the repository) owns every durable fact, and
/// the embedder adds vectors in idle time. Recall is hybrid keyword + vector
/// search and degrades to keyword-only while vectors are unavailable.
pub(crate) struct MemoryService {
    repository: MemoryRepository,
    embedder: Embedder,
    /// Notes facts from turns while idle; `None` leaves the idle time to embedding.
    noter: Option<FactNoter>,
}

impl MemoryService {
    /// Returns immediately; the embedding server is checked in the background.
    pub(crate) fn open(repository: MemoryRepository, embeddings: RemoteEmbeddings) -> Self {
        Self {
            repository,
            embedder: Embedder::connect(embeddings),
            noter: None,
        }
    }

    /// Lets the idle time also examine turns for facts (see [`FactNoter`]).
    pub(crate) fn with_fact_noting(mut self, noter: FactNoter) -> Self {
        self.noter = Some(noter);
        self
    }

    /// The idle noting pass, when the service was given one.
    pub(crate) fn fact_noter(&self) -> Option<&FactNoter> {
        self.noter.as_ref()
    }

    /// Searches what `speaker` said for the topic of `query`.
    pub(crate) async fn recall(
        &self,
        query: &str,
        speaker: Speaker,
        excluded: &[SourceId],
    ) -> RecallSnapshot {
        let topic = recall::topic(query);
        let keyword_query = recall::search_query(&topic, speaker);
        let mut warning = None;
        let vector = match self
            .embedder
            .embed(&topic, EmbedKind::Query, RECALL_QUEUE_WAIT)
            .await
        {
            Ok(vector) => Some(vector),
            Err(error) => {
                warning = Some(format!(
                    "memory recall is keyword-only because {}",
                    error_chain(&error)
                ));
                None
            }
        };
        if keyword_query.is_none() && vector.is_none() {
            return RecallSnapshot {
                warning,
                ..RecallSnapshot::default()
            };
        }

        match self
            .search(query, speaker, keyword_query, vector, excluded)
            .await
        {
            Ok((documents, source_ids)) => RecallSnapshot {
                documents,
                source_ids,
                warning,
            },
            // A storage error's message already contains its causes.
            Err(error) => RecallSnapshot::unavailable(format!("memory recall failed: {error}")),
        }
    }

    async fn search(
        &self,
        prompt: &str,
        speaker: Speaker,
        keyword_query: Option<String>,
        vector: Option<Vec<f32>>,
        excluded: &[SourceId],
    ) -> Result<(Vec<rig_core::completion::Document>, Vec<SourceId>), MemoryError> {
        let mut candidates = recall::Candidates::default();
        if let Some(keyword_query) = keyword_query {
            candidates.keyword = self
                .repository
                .search_keyword(keyword_query, speaker, recall::SEARCH_LIMIT)
                .await?;
        }
        if let Some(vector) = vector {
            candidates.semantic = self
                .repository
                .search_vector(
                    vector,
                    self.embedder.fingerprint(),
                    speaker,
                    recall::SEARCH_LIMIT,
                )
                .await?;
        }
        let ordered = candidates.fused();
        let hydrated = self.repository.hydrate(ordered.clone()).await?;
        Ok(recall::select_context(
            prompt,
            &TimeZone::system(),
            &ordered,
            &candidates.keyword,
            hydrated,
            excluded,
        ))
    }

    /// Looks back without being asked (memory-quality 13): what Darren himself said,
    /// and only a strong match for `prompt`. It warns of nothing: with no answer in
    /// [`LOOK_BACK_DEADLINE`], or a failure, the run goes without. The report says
    /// which, for the diagnostics.
    pub(crate) async fn look_back(
        &self,
        prompt: &str,
        excluded: &[SourceId],
    ) -> (RecallSnapshot, LookBackReport) {
        let Some(query) = look_back::query(prompt) else {
            return (RecallSnapshot::default(), LookBackReport::NotSearched);
        };
        let started = Instant::now();
        let looked = tokio::time::timeout(
            LOOK_BACK_DEADLINE,
            self.search_unasked(prompt, query, excluded),
        )
        .await;
        let elapsed = started.elapsed();
        let gave_up = |why| {
            (
                RecallSnapshot::default(),
                LookBackReport::GaveUp { why, elapsed },
            )
        };
        match looked {
            Ok(Ok(looked)) => {
                let report = LookBackReport::Searched {
                    elapsed,
                    brought_up: looked.documents.len(),
                    cosine_with_words: UNASKED_BAR.cosine_with_words,
                    cosine_alone: UNASKED_BAR.cosine_alone,
                    candidates: looked.candidates,
                };
                let found = RecallSnapshot {
                    documents: looked.documents,
                    source_ids: looked.source_ids,
                    warning: None,
                };
                (found, report)
            }
            Ok(Err(MemoryError::Embedding(EmbedError::Busy | EmbedError::TimedOut))) | Err(_) => {
                gave_up(GaveUp::NoAnswer)
            }
            Ok(Err(MemoryError::Embedding(_))) => gave_up(GaveUp::Embedder),
            Ok(Err(
                MemoryError::Storage(_)
                | MemoryError::Io(_)
                | MemoryError::InvalidImport
                | MemoryError::SourceTooLarge,
            )) => gave_up(GaveUp::Storage),
        }
    }

    async fn search_unasked(
        &self,
        prompt: &str,
        query: Query,
        excluded: &[SourceId],
    ) -> Result<Looked, MemoryError> {
        let vector = self
            .embedder
            .embed(&query.topic, EmbedKind::Query, LOOK_BACK_DEADLINE)
            .await?;
        let candidates = recall::Candidates {
            keyword: self
                .repository
                .search_keyword(query.keywords, Speaker::Darren, recall::SEARCH_LIMIT)
                .await?,
            semantic: self
                .repository
                .search_vector(
                    vector,
                    self.embedder.fingerprint(),
                    Speaker::Darren,
                    recall::SEARCH_LIMIT,
                )
                .await?,
        };
        let nearest = candidates.semantic.iter().map(|(id, _)| *id).collect();
        let hydrated = self.repository.hydrate(nearest).await?;
        Ok(look_back::judge(
            UNASKED_BAR,
            prompt,
            Timestamp::now(),
            &TimeZone::system(),
            &candidates,
            hydrated,
            excluded,
        ))
    }

    pub(crate) async fn import_file(&self, path: &Path) -> Result<ImportReceipt, MemoryError> {
        import::import_file(&self.repository, path).await
    }

    pub(crate) async fn forget(&self, id: MemoryId) -> Result<ForgetReceipt, MemoryError> {
        Ok(self.repository.forget_memory(id).await?)
    }

    pub(crate) async fn forget_source(&self, id: SourceId) -> Result<ForgetReceipt, MemoryError> {
        Ok(self.repository.forget_source(id).await?)
    }

    /// See [`MemoryRepository::still_there`].
    pub(crate) async fn still_there(
        &self,
        listed: Vec<MemorySummary>,
    ) -> Result<Vec<MemorySummary>, MemoryError> {
        Ok(self.repository.still_there(listed).await?)
    }

    pub(crate) async fn list(
        &self,
        query: Option<String>,
        limit: usize,
    ) -> Result<Vec<MemorySummary>, MemoryError> {
        Ok(self.repository.list_memories(query, limit).await?)
    }

    pub(crate) async fn status(&self) -> Result<MemoryStatus, MemoryError> {
        Ok(MemoryStatus {
            embedder: self.embedder.state(),
            stats: self.repository.stats(self.embedder.fingerprint()).await?,
        })
    }

    /// Discards every vector; idle passes then re-embed all memories.
    pub(crate) async fn rebuild(&self) -> Result<usize, MemoryError> {
        Ok(self.repository.reset_embeddings().await?)
    }

    /// Embeds a few pending memories. Safe to drop at any `.await`: each vector
    /// is stored in its own transaction, and nothing else is held durably.
    pub(crate) async fn run_idle_pass(&self) -> Result<IdlePass, MemoryError> {
        let mut pass = IdlePass::default();
        if self.embedder.state() != EmbedderState::Ready {
            return Ok(pass);
        }
        let model = self.embedder.fingerprint();
        let pending = self
            .repository
            .pending_embeddings(model, IDLE_PAGE_SIZE)
            .await?;
        for (id, text) in pending {
            let vector = self
                .embedder
                .embed(&text, EmbedKind::Document, Duration::ZERO)
                .await?;
            if self.repository.store_embedding(id, model, vector).await? {
                pass.embedded += 1;
            }
        }
        Ok(pass)
    }

    /// Resolves once no embedding request is in flight.
    pub(crate) async fn wait_until_embedder_idle(&self) {
        self.embedder.wait_until_idle().await;
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/memory/memory_tests.rs"]
mod tests;

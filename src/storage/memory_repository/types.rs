//! Typed values for memory sources, memories, and their receipts.

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct SourceId(pub(crate) i64);

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct MemoryId(pub(crate) i64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SourceKind {
    Conversation,
    Import,
}

impl SourceKind {
    pub(super) fn from_sql(value: &str) -> Result<Self, rusqlite::Error> {
        match value {
            "conversation" => Ok(Self::Conversation),
            "import" => Ok(Self::Import),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MemoryKind {
    /// Verbatim text from a conversation turn or an imported file.
    Excerpt,
    /// A fact extracted by the retired LLM extraction pipeline (schema v3).
    Fact,
}

impl MemoryKind {
    pub(super) fn from_sql(value: &str) -> Result<Self, rusqlite::Error> {
        match value {
            "excerpt" => Ok(Self::Excerpt),
            "fact" => Ok(Self::Fact),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}

/// Whose words a memory search reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Speaker {
    /// Every memory but an exchange: what Darren said, imports and facts.
    Darren,
    /// Exchange memories only, which hold what Jarvis replied.
    Jarvis,
}

/// Which text of an exchange a conversation memory holds. Imports and extracted
/// facts have neither.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ConversationText {
    /// Darren's words alone: what an ordinary search reads.
    User,
    /// Both sides, so it repeats what Jarvis said.
    Exchange,
}

impl ConversationText {
    pub(super) fn as_sql(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Exchange => "exchange",
        }
    }
}

/// What happened to the memory side of an archived turn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MemorySaveState {
    /// Failed or archive-only turns are not remembered.
    NotEligible,
    /// What the turn keeps (see `MemoryEligibility`) is searchable by keyword now
    /// and by meaning once embedded.
    Saved,
    /// A memory this answer depended on was forgotten while it was generated.
    /// Darren's words are saved; the exchange, which holds the answer, is not.
    Suppressed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ImportState {
    Created,
    AlreadyCurrent,
    Reactivated,
    /// This exact revision was forgotten earlier and stays forgotten.
    Forgotten,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ImportReceipt {
    pub(crate) source_id: SourceId,
    pub(crate) state: ImportState,
    pub(crate) chunks: usize,
}

/// What a forget removed, counted as the memory list shows it: an exchange is one
/// memory. Turns built on the forgotten source are counted in `affected_turns`,
/// though they keep Darren's words.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct ForgetReceipt {
    pub(crate) forgotten_memories: usize,
    pub(crate) forgotten_sources: usize,
    pub(crate) affected_turns: usize,
}

impl ForgetReceipt {
    pub(crate) fn is_empty(&self) -> bool {
        self.forgotten_memories == 0 && self.forgotten_sources == 0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MemorySummary {
    pub(crate) id: MemoryId,
    pub(crate) source_id: SourceId,
    pub(crate) kind: MemoryKind,
    pub(crate) text: String,
}

/// A memory hydrated for recall, with enough provenance to label it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RecalledMemory {
    pub(crate) id: MemoryId,
    pub(crate) source_id: SourceId,
    pub(crate) source_kind: SourceKind,
    pub(crate) source_name: Option<String>,
    pub(crate) source_created_at_unix_ms: i64,
    pub(crate) kind: MemoryKind,
    /// The stored chunk; for an exchange memory, the whole exchange it is a chunk of.
    pub(crate) text: String,
    /// Darren's half of the exchange; `Some` only for an exchange memory.
    pub(crate) exchange_user_text: Option<String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct MemoryStats {
    /// As the memory list shows them: an exchange is one.
    pub(crate) memories: usize,
    /// Stored rows without a vector. An exchange has at least two rows.
    pub(crate) pending_embeddings: usize,
    /// Active conversations that still hold a memory.
    pub(crate) conversation_sources: usize,
    pub(crate) import_sources: usize,
}

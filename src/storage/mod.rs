mod archive;
mod chunking;
mod error;
mod facts;
mod memory_repository;
mod noting;
mod schema;
mod sqlite_vec;
mod time;
mod timers;
mod turn_reports;

pub(crate) use archive::{ArchiveOutcome, ConversationArchive, MemoryEligibility};
pub(crate) use error::StorageError;
pub(crate) use facts::{
    FACT_LINE_OVERHEAD_BYTES, Fact, FactError, FactId, FactOrigin, FactsRepository, MAX_FACT_BYTES,
};
pub(crate) use memory_repository::*;
pub(crate) use noting::{Examination, TurnId};
pub(crate) use timers::{Timer, TimerError, TimerId, TimerState, TimersRepository};
#[cfg_attr(
    not(test),
    expect(
        unused_imports,
        reason = "turn-reports 02 builds a report and 03 reads one"
    )
)]
pub(crate) use turn_reports::{
    AnswerAverages, Average, ModelStageReport, SavedReport, ToolOutcome, ToolReport, TurnKind,
};
pub(crate) use turn_reports::{TurnReport, TurnReportsRepository};

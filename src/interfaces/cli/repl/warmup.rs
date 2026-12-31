use std::time::Duration;

use tokio::{task::JoinHandle, time::Instant};

use crate::error_chain::error_chain;
use crate::features::assistant::{Assistant, CacheWarmup, ReadAheadError};
use crate::features::conversation::ConversationSession;
use crate::storage::StorageError;

/// How long a prompt waits for the warm-up before it goes ahead beside it. A cold
/// read of a whole request takes about this long.
pub(super) const WARMUP_WAIT: Duration = Duration::from_secs(40);

/// How long it is quiet before conversations are read ahead, so that he is not in the
/// middle of a talk: a question then waits for what the server is reading.
const READ_AHEAD_QUIET: Duration = Duration::from_secs(10);

const READ_AHEAD_POLL: Duration = Duration::from_millis(500);

/// Why no more conversations are read ahead. The messages hold nothing of one.
#[derive(Debug, thiserror::Error)]
pub(super) enum AheadError {
    #[error("the conversations could not be read")]
    Storage(#[from] StorageError),
    #[error(transparent)]
    Model(#[from] ReadAheadError),
}

/// The cache warm-up in flight, if any.
///
/// A warm-up runs beside the loop, so it overlaps the spoken answer, the wait for
/// the next input, listening and transcribing. The next model run waits for it to
/// end: sent beside it, the prompt goes to the server's other slot, which has read
/// nothing, and both read the whole conversation at half the speed (on the Pi 22 s
/// for what takes 15 s; stopping the warm-up first is no better, as the server
/// ends its batch). Stopping it is safe, because a warm-up stores nothing.
#[derive(Default)]
pub(super) struct WarmupTask {
    task: Option<JoinHandle<()>>,
}

impl WarmupTask {
    /// Starts sending `warmup`, replacing any warm-up still running. A failure is
    /// reported as one diagnostics line; the only cost is a slower next answer.
    pub(super) fn start(&mut self, assistant: &Assistant, warmup: CacheWarmup) {
        self.cancel();
        let warming = assistant.warm_cache(warmup);
        self.task = Some(tokio::spawn(async move {
            if let Err(error) = warming.await {
                eprintln!(
                    "Cache warm-up did not finish, so the next answer may start slowly: {}",
                    error_chain(&error)
                );
            }
        }));
    }

    /// Waits for the warm-up to end, if one is running, for [`WARMUP_WAIT`] at most;
    /// one still running then is stopped, as it is when this future is dropped.
    pub(super) async fn finish(mut self) {
        let Some(task) = self.task.as_mut().filter(|task| !task.is_finished()) else {
            return;
        };
        let started = Instant::now();
        // A warm-up that failed has said so itself.
        let _ = tokio::time::timeout(WARMUP_WAIT, task).await;
        eprintln!(
            "Waited for the conversation to be read: {:?}",
            started.elapsed()
        );
    }

    fn is_running(&self) -> bool {
        self.task.as_ref().is_some_and(|task| !task.is_finished())
    }

    /// Stops the warm-up, if one is running.
    pub(super) fn cancel(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// Sends the conversation ahead again when noting while idle changed how it begins:
/// an older fact made room for a new one (fast-memory 11).
pub(super) struct FactsWarmup<'a> {
    pub(super) task: &'a mut WarmupTask,
    pub(super) assistant: &'a Assistant,
    pub(super) session: &'a mut ConversationSession,
}

impl FactsWarmup<'_> {
    /// Has the last conversations read ahead, so that going back to one is fast
    /// (sessions 09). Waits while the server has something more urgent to read. Safe
    /// to drop at any `.await`: one that was not finished is read again later.
    pub(super) async fn read_ahead(&mut self) -> Result<(), AheadError> {
        if !self.assistant.can_read_ahead() {
            return Ok(());
        }
        tokio::time::sleep(READ_AHEAD_QUIET).await;
        if self.session.has_saved_prompts() && !self.assistant.has_saved_prompts().await {
            self.session.forget_saved_prompts();
        }
        loop {
            while self.task.is_running() || self.session.waits_for_a_limit_note().await {
                tokio::time::sleep(READ_AHEAD_POLL).await;
            }
            let Some(next) = self.session.next_to_read_ahead().await? else {
                return Ok(());
            };
            let reading = self.assistant.read_ahead(next.warmup, next.saving.save_as);
            reading.await?;
            self.session.has_read_ahead(next.saving);
        }
    }

    pub(super) async fn start(&mut self) {
        if let Some(warmup) = self.session.warmup_after_facts().await {
            self.task.start(self.assistant, warmup);
        }
    }
}

impl Drop for WarmupTask {
    fn drop(&mut self) {
        self.cancel();
    }
}

use std::time::Duration;

use tokio::{task::JoinHandle, time::Instant};

use crate::error_chain::error_chain;
use crate::features::assistant::{Assistant, CacheWarmup};
use crate::features::conversation::ConversationSession;

/// How long a prompt waits for the warm-up before it goes ahead beside it. A cold
/// read of a whole request takes about this long.
pub(super) const WARMUP_WAIT: Duration = Duration::from_secs(40);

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

    /// Stops the warm-up, if one is running.
    pub(super) fn cancel(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// Sends the conversation ahead again once a fact is noted while idle. The facts
/// stand before the conversation, so without this the next answer waits for the
/// model to read all of it again (fast-memory 11).
pub(super) struct FactsWarmup<'a> {
    pub(super) task: &'a mut WarmupTask,
    pub(super) assistant: &'a Assistant,
    pub(super) session: &'a ConversationSession,
}

impl FactsWarmup<'_> {
    pub(super) async fn start(&mut self) {
        let warmup = self.session.present_warmup().await;
        self.task.start(self.assistant, warmup);
    }
}

impl Drop for WarmupTask {
    fn drop(&mut self) {
        self.cancel();
    }
}

use std::io;

use tokio::io::AsyncBufRead;

use crate::error_chain::error_chain;
use crate::features::conversation::Titling;
use crate::features::memory::{EmbedError, IdlePass, MemoryError, MemoryService};
use crate::interfaces::cli::input::{InputLine, InputReader, read_input_line};
use crate::interfaces::cli::presentation::AssistantPresenter;
use crate::storage::{Examination, FactId};

use super::InputFuture;
use super::warmup::FactsWarmup;

/// Waits for the next input line, using the wait to embed pending memories, then
/// to note facts from turns not yet examined, then to title ended conversations and
/// to have the last ones read ahead. A typed line always wins: it is returned at once, and whatever was left undone is
/// done in a later idle.
/// Returns the line and an optional warning to print.
///
/// Each fact noted is shown with `presenter` as soon as it is stored; they are
/// terminal lines, not spoken. `last_noted` is set to the last fact shown, so the
/// caller can make it the "forget that" focus; it is an out-parameter, not part of the
/// result, so it still holds the fact when a tap drops this future before it returns.
/// `warmup` is started after each turn that changed the facts, and outlives this future.
pub(super) async fn read_line_during_idle_work<R, P>(
    input: &mut InputReader<R>,
    memory: Option<&MemoryService>,
    titling: Option<Titling>,
    presenter: &mut P,
    last_noted: &mut Option<FactId>,
    mut warmup: Option<FactsWarmup<'_>>,
) -> io::Result<(InputLine, Option<String>)>
where
    R: AsyncBufRead + Unpin,
    P: AssistantPresenter,
{
    let mut input_future: InputFuture<'_> = Box::pin(read_input_line(input));
    let Some(memory) = memory else {
        return input_future.await.map(|line| (line, None));
    };
    enum Event {
        Input(io::Result<InputLine>),
        Idle(Result<IdlePass, MemoryError>),
        WorkerIdle,
    }
    // At most one line per kind of trouble in this idle period, printed with the line.
    let mut warnings: Vec<String> = Vec::new();

    // Embedding first. It ends when nothing is left to embed or embedding cannot
    // continue; neither stops the noting below, which talks to another server.
    loop {
        // LEARNING: `biased` polls input first, so a ready line always wins.
        // Dropping the losing idle future is safe: every stored vector commits
        // on its own, and dropping an in-flight embedding request only stops
        // Jarvis waiting for it, so nothing durable is left half-done.
        let event = tokio::select! {
            biased;
            line = &mut input_future => Event::Input(line),
            result = memory.run_idle_pass() => Event::Idle(result),
        };
        let event = match event {
            Event::Idle(Err(MemoryError::Embedding(EmbedError::Busy))) => tokio::select! {
                biased;
                line = &mut input_future => Event::Input(line),
                () = memory.wait_until_embedder_idle() => Event::WorkerIdle,
            },
            other => other,
        };

        match event {
            Event::Input(line) => return with_warnings(line, warnings),
            Event::WorkerIdle => {}
            Event::Idle(Ok(pass)) if pass.has_made_progress() => {}
            Event::Idle(Ok(_)) => break,
            Event::Idle(Err(error)) => {
                warnings.push(format!("local memory indexing paused: {error}"));
                break;
            }
        }
    }

    // Then facts, one turn at a time, oldest first.
    if let Some(noter) = memory.fact_noter() {
        loop {
            // The model run is the part that waits, and the only part input may cut
            // short: it stores nothing, so a dropped run leaves its turn unexamined.
            let extracted = tokio::select! {
                biased;
                line = &mut input_future => return with_warnings(line, warnings),
                extracted = noter.extract_next_turn() => extracted,
            };
            let turn = match extracted {
                Ok(Some(turn)) => turn,
                Ok(None) => break,
                Err(error) => {
                    // The message is fixed and carries no text from the turn or the
                    // model. The loop ends here, so a failing turn is not retried
                    // before the next idle period. Titles are left too: they ask
                    // the same server.
                    warnings.push(format!("fact noting paused: {error}"));
                    return with_warnings(input_future.await, warnings);
                }
            };
            // Storing is not raced with input: it is one short transaction that
            // finishes even if its caller stops waiting, so it is awaited here, and
            // a line typed meanwhile is read right after.
            match noter.commit(turn).await {
                Ok(examination) => {
                    show_noted(presenter, &examination)?;
                    if let Some(fact) = examination.noted.last() {
                        *last_noted = Some(fact.id);
                    }
                    let facts_changed =
                        !examination.noted.is_empty() || !examination.dropped.is_empty();
                    if facts_changed && let Some(warmup) = &mut warmup {
                        warmup.start().await;
                    }
                }
                Err(error) => {
                    warnings.push(format!("fact noting paused: {error}"));
                    return with_warnings(input_future.await, warnings);
                }
            }
        }
    }

    // Then titles, one conversation at a time, newest first. Nothing is printed.
    if let Some(Titling { titler, current }) = titling {
        loop {
            // As above: only the run that stores nothing is raced with input.
            let written = tokio::select! {
                biased;
                line = &mut input_future => return with_warnings(line, warnings),
                written = titler.write_next_title(current) => written,
            };
            let committed = match written {
                Ok(Some(written)) => titler.commit(written).await,
                Ok(None) => break,
                Err(error) => Err(error),
            };
            if let Err(error) = committed {
                warnings.push(format!("conversation titling paused: {error}"));
                break;
            }
        }
    }

    // Last, as it helps only when he goes back to a conversation.
    if let Some(warmup) = &mut warmup {
        tokio::select! {
            biased;
            line = &mut input_future => return with_warnings(line, warnings),
            read = warmup.read_ahead() => if let Err(error) = read {
                warnings.push(format!(
                    "reading conversations ahead paused: {}",
                    error_chain(&error)
                ));
            }
        }
    }

    with_warnings(input_future.await, warnings)
}

fn with_warnings(
    line: io::Result<InputLine>,
    warnings: Vec<String>,
) -> io::Result<(InputLine, Option<String>)> {
    let warning = (!warnings.is_empty()).then(|| warnings.join(" "));
    line.map(|line| (line, warning))
}

/// Shows the facts one examination kept, and in one more line which older noted facts
/// it dropped to make room.
fn show_noted<P: AssistantPresenter>(
    presenter: &mut P,
    examination: &Examination,
) -> io::Result<()> {
    for fact in &examination.noted {
        presenter.notice(&format!("Noted: {}", fact.text))?;
    }
    if !examination.dropped.is_empty() {
        let dropped: Vec<&str> = examination
            .dropped
            .iter()
            .map(|fact| fact.text.as_str())
            .collect();
        presenter.notice(&format!(
            "Dropped to make room for them: {}",
            dropped.join("; ")
        ))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../tests/unit/interfaces/cli/repl/idle_tests.rs"]
mod tests;

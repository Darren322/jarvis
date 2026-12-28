//! `/report` (turn-reports D7): how the last answer went and the recent averages.

use std::time::Duration;

use jiff::{Timestamp, tz::TimeZone};

use super::Notice;
use crate::features::conversation::ConversationSession;
use crate::storage::{
    AVERAGED_ANSWERS, AnswerAverages, Average, SavedReport, StorageError, ToolOutcome, ToolReport,
    TurnReportsRepository,
};

const NO_ARCHIVE: &str = "there is no report: local memory storage is unavailable";
const NO_ANSWERS: &str = "No answers have a report yet.";
/// The three times do not start together, so they must not be subtracted.
const TIME_STARTS: &str = "First audio counts from your prompt, total from the model run (after the memory search), first text from the model call that wrote the answer.";
const FILLER_AUDIO: &str = "After a memory search, first audio is usually the filler line.";
const UNKNOWN: &str = "unknown";
/// Anything shorter is not shown as a number.
const SHORTEST_SHOWN: Duration = Duration::from_millis(100);
const ANSWERED_FORMAT: &str = "%Y-%m-%d %H:%M";

/// Runs `Command::Report`. The lines are for printing, never for speaking.
pub(crate) async fn show_report(session: &ConversationSession) -> Vec<Notice> {
    let Some(reports) = session.turn_reports_repository() else {
        return vec![Notice::Warning(NO_ARCHIVE.to_owned())];
    };
    match read(&reports).await {
        Ok(Some((last, averages))) => report_lines(&last, &averages, &TimeZone::system())
            .into_iter()
            .map(Notice::Info)
            .collect(),
        Ok(None) => vec![Notice::Info(NO_ANSWERS.to_owned())],
        // The message of a `StorageError` already names its cause.
        Err(error) => vec![Notice::Warning(format!(
            "the report could not be read: {error}"
        ))],
    }
}

/// The last answer's report and the averages; `None` before the first answer.
async fn read(
    reports: &TurnReportsRepository,
) -> Result<Option<(SavedReport, AnswerAverages)>, StorageError> {
    let Some(last) = reports.latest_answer().await? else {
        return Ok(None);
    };
    Ok(Some((last, reports.answer_averages().await?)))
}

/// The report as the lines to print. A value that was not observed reads
/// [`UNKNOWN`], never zero.
fn report_lines(
    last: &SavedReport,
    averages: &AnswerAverages,
    time_zone: &TimeZone,
) -> Vec<String> {
    let report = &last.report;
    let answered = Timestamp::from_millisecond(last.created_at_unix_ms).map_or_else(
        |_| UNKNOWN.to_owned(),
        |at| {
            at.to_zoned(time_zone.clone())
                .strftime(ANSWERED_FORMAT)
                .to_string()
        },
    );
    let searched = if report.searched_memory { "yes" } else { "no" };
    let tool = match &report.tool {
        Some(tool) => tool_words(tool),
        // With no model calls observed, a tool may have run unseen.
        None if report.stages.is_empty() => UNKNOWN.to_owned(),
        None => "none".to_owned(),
    };
    // The last call's, as in the averages: it is the one that wrote the answer.
    let first_text = report.stages.last().and_then(|stage| stage.first_text);
    let mut lines = vec![
        "Last answer:".to_owned(),
        format!("Answered: {answered}"),
        format!("Memory searched: {searched}"),
        format!("Tool: {tool}"),
        format!("First text: {}", seconds(first_text)),
        format!("First audio: {}", seconds(last.first_audio)),
        format!("Total: {}", seconds(Some(report.total))),
    ];
    if report.stages.is_empty() {
        lines.push(format!("Model calls: {UNKNOWN}"));
    }
    for (number, stage) in (1..).zip(&report.stages) {
        lines.push(format!(
            "Model call {number}: input tokens {}, cached {}, output tokens {}",
            count(stage.input_tokens),
            count(stage.cached_input_tokens),
            count(stage.output_tokens),
        ));
    }
    lines.extend([
        format!("Averages of the last {AVERAGED_ANSWERS} answers at most:"),
        average_line("First text", averages.first_text),
        average_line("First audio", averages.first_audio),
        average_line("Total", averages.total),
        TIME_STARTS.to_owned(),
    ]);
    if report.searched_memory {
        lines.push(FILLER_AUDIO.to_owned());
    }
    lines
}

fn tool_words(tool: &ToolReport) -> String {
    let outcome = match tool.outcome {
        ToolOutcome::Incomplete => "did not finish",
        ToolOutcome::Success => "succeeded",
        ToolOutcome::Error => "failed",
        ToolOutcome::Refused => "refused",
        ToolOutcome::Skipped => "skipped",
    };
    let time = match tool.elapsed {
        Some(elapsed) => seconds(Some(elapsed)),
        None => format!("time {UNKNOWN}"),
    };
    format!("{}, {outcome}, {time}", tool.name)
}

fn average_line(label: &str, average: Option<Average>) -> String {
    let counted = average.map_or(0, |average| average.counted);
    let answers = if counted == 1 { "answer" } else { "answers" };
    format!(
        "{label}: {} over {counted} {answers}",
        seconds(average.map(|average| average.mean))
    )
}

/// Seconds with one decimal. What would round to zero says so in words, since a
/// zero reads as nothing measured.
fn seconds(duration: Option<Duration>) -> String {
    match duration {
        None => UNKNOWN.to_owned(),
        Some(duration) if duration < SHORTEST_SHOWN => "under 0.1 s".to_owned(),
        Some(duration) => format!("{:.1} s", duration.as_secs_f64()),
    }
}

fn count(value: Option<u64>) -> String {
    value.map_or_else(|| UNKNOWN.to_owned(), |value| value.to_string())
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/report_tests.rs"]
mod tests;

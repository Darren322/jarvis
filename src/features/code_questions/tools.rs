//! The two tools a code question offers the cloud model. Both only read the
//! published code; neither is one of the assistant's tools.

use std::{fmt::Write as _, sync::Arc};

use rig_agent::tool::{Tool, ToolContext, ToolExecutionError};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    record::RunRecord,
    repo::{LookupError, MAX_READ_LINES, MAX_SEARCH_HITS, Snapshot},
};

/// What the model is told of a refusal: the message itself, which names nothing
/// on this machine. Rig's default would send a bare "failed".
fn told_to_model(error: LookupError) -> ToolExecutionError {
    let feedback = error.to_string();
    ToolExecutionError::from_error(error).with_model_feedback(feedback)
}

pub(super) struct SearchCode {
    pub(super) snapshot: Arc<Snapshot>,
    pub(super) record: RunRecord,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SearchArgs {
    words: String,
}

impl Tool for SearchCode {
    const NAME: &'static str = "search_code";
    type Args = SearchArgs;
    type Output = String;
    type Error = LookupError;

    fn description(&self) -> String {
        format!(
            "Search every file of the published repository for fixed words, in any letter case. \
             It returns at most {MAX_SEARCH_HITS} lines, each as path:line: text. Use it to find \
             where something is."
        )
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "words": {
                    "type": "string",
                    "description": "The exact words to find, on one line. Not a pattern."
                }
            },
            "required": ["words"],
            "additionalProperties": false
        })
    }

    fn map_error(&self, error: Self::Error) -> ToolExecutionError {
        told_to_model(error)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        let matches = self.snapshot.search(&args.words).await?;
        if matches.hits.is_empty() {
            return Ok("No lines hold those words.".to_owned());
        }
        let mut output = String::new();
        for hit in &matches.hits {
            self.record.matched_file(&hit.path);
            // Writing to a String cannot fail.
            let _ = writeln!(output, "{}:{}: {}", hit.path, hit.line, hit.text);
        }
        if matches.more {
            output.push_str("More lines match. Search for more exact words to see them.\n");
        }
        Ok(output)
    }
}

pub(super) struct ReadCode {
    pub(super) snapshot: Arc<Snapshot>,
    pub(super) record: RunRecord,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReadArgs {
    path: String,
    #[serde(default)]
    first_line: u64,
}

impl Tool for ReadCode {
    const NAME: &'static str = "read_code";
    type Args = ReadArgs;
    type Output = String;
    type Error = LookupError;

    fn description(&self) -> String {
        format!(
            "Read {MAX_READ_LINES} lines of one file of the published repository, starting at a \
             line you choose."
        )
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "The file as search_code writes it, such as src/main.rs."
                },
                "first_line": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "The first line to read. Leave it out to start at line 1."
                }
            },
            "required": ["path"],
            "additionalProperties": false
        })
    }

    fn map_error(&self, error: Self::Error) -> ToolExecutionError {
        told_to_model(error)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        let excerpt = self.snapshot.read(&args.path, args.first_line).await?;
        let total = if excerpt.file_cut {
            format!(
                "{} read; the rest of the file is too large",
                excerpt.total_lines
            )
        } else {
            excerpt.total_lines.to_string()
        };
        if excerpt.lines.is_empty() {
            return Ok(format!("The file has {total} lines."));
        }
        self.record.read_file(&args.path);
        let last = excerpt.first_line + excerpt.lines.len() - 1;
        let mut output = format!(
            "{}, lines {} to {last} of {total}:\n",
            args.path, excerpt.first_line
        );
        for line in &excerpt.lines {
            output.push_str(line);
            output.push('\n');
        }
        Ok(output)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/code_questions/tools_tests.rs"]
mod tests;

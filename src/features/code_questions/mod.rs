//! Questions about Jarvis's own code, answered by a cloud model that searches
//! and reads the published repository (the code-questions spec). Off until an
//! OpenRouter key is set.
//!
//! What can leave the house: the question as it was said, the instructions, and
//! what the two tools read from `origin/dev`. Code decides that a question is one
//! (`control::asks_about_the_code`, or `/code`), never a model.

mod error;
mod models;
mod record;
mod repo;
mod run;
mod tools;

use std::{
    future::Future,
    sync::atomic::{AtomicUsize, Ordering},
};

use crate::clients::internet::Reach;
use crate::clients::openrouter::{OpenRouter, OpenRouterError};
use crate::config::CodeQuestionsConfig;
use crate::features::internet::{Connectivity, InternetHandle};

pub(crate) use error::CodeQuestionError;
pub(crate) use models::{ModelChoice, ModelFileError, ModelList};
pub(crate) use record::RunRecord;
use repo::PublishedRepo;

/// Said for `/code` when no key is set.
const OFF: &str = "Code questions are off: set OPENROUTER_API_KEY and restart me.";
/// Said for `/code` when a key is set but the feature could not start.
const UNUSABLE: &str =
    "Code questions are off: they could not start, as the warning at startup says.";

/// Why a set key still gives no code questions.
#[derive(Debug, thiserror::Error)]
pub(crate) enum SetupError {
    #[error("the model list {path} cannot be used")]
    Models {
        path: String,
        #[source]
        source: ModelFileError,
    },
    #[error(transparent)]
    Client(#[from] OpenRouterError),
}

pub(crate) struct CodeQuestions(State);

enum State {
    /// No key.
    Off,
    Unusable(SetupError),
    Ready(Box<Ready>),
}

struct Ready {
    cloud: OpenRouter,
    models: ModelList,
    /// Which of `models` is asked. It lasts until the next start.
    selected: AtomicUsize,
    repo: PublishedRepo,
    /// `None` when nothing checks for internet: a question is then just sent.
    internet: Option<InternetHandle>,
}

impl Ready {
    fn selected(&self) -> &ModelChoice {
        let models = self.models.all();
        // Only `select` writes the index, and only with one that is in the list.
        &models[self.selected.load(Ordering::Relaxed)]
    }
}

impl CodeQuestions {
    pub(crate) fn off() -> Self {
        Self(State::Off)
    }

    /// Reads the model list and builds the client. Never fails Jarvis's start:
    /// what is wrong is in [`Self::setup_error`].
    pub(crate) fn open(config: Option<&CodeQuestionsConfig>) -> Self {
        let Some(config) = config else {
            return Self::off();
        };
        match Self::ready(config) {
            Ok(ready) => Self(State::Ready(Box::new(ready))),
            Err(error) => Self(State::Unusable(error)),
        }
    }

    fn ready(config: &CodeQuestionsConfig) -> Result<Ready, SetupError> {
        let models = ModelList::load(&config.models_file).map_err(|source| SetupError::Models {
            path: config.models_file.display().to_string(),
            source,
        })?;
        Ok(Ready {
            cloud: OpenRouter::new(&config.api_key)?,
            models,
            selected: AtomicUsize::new(0),
            repo: PublishedRepo::new(config.checkout.clone()),
            internet: None,
        })
    }

    /// Lets a question that cannot be answered for want of internet say so
    /// (offline 01). It changes nothing when code questions are off.
    pub(crate) fn with_internet(mut self, internet: InternetHandle) -> Self {
        if let State::Ready(ready) = &mut self.0 {
            ready.internet = Some(internet);
        }
        self
    }

    pub(crate) fn setup_error(&self) -> Option<&SetupError> {
        match &self.0 {
            State::Unusable(error) => Some(error),
            State::Off | State::Ready(_) => None,
        }
    }

    pub(crate) fn is_ready(&self) -> bool {
        matches!(self.0, State::Ready(_))
    }

    /// Starts one question: what it sends is noted in the record as it goes, and
    /// the future gives the answer. Dropping the future stops the wait. When the
    /// feature is off, the line that says so.
    ///
    /// This is the only way text reaches the cloud.
    pub(crate) fn ask<'a>(
        &'a self,
        question: &'a str,
    ) -> Result<
        (
            RunRecord,
            impl Future<Output = Result<String, CodeQuestionError>> + 'a,
        ),
        &'static str,
    > {
        let ready = match &self.0 {
            State::Off => return Err(OFF),
            State::Unusable(_) => return Err(UNUSABLE),
            State::Ready(ready) => ready,
        };
        let model = ready.selected();
        let record = RunRecord::new(&model.name);
        let noted = record.clone();
        let answer = async move {
            let internet = ready.internet.as_ref();
            // What the checks last proved may be old, so one is made now before
            // the question is given up.
            let looks_offline = internet.is_some_and(|internet| {
                matches!(
                    internet.state(),
                    Connectivity::NoInternet | Connectivity::NoNetwork
                )
            });
            if looks_offline
                && matches!(
                    check_now(internet).await,
                    Some(Reach::Unanswered | Reach::Unreachable)
                )
            {
                return Err(CodeQuestionError::NoInternet);
            }
            match run::answer(ready.cloud.model(&model.id), &ready.repo, question, &noted).await {
                Err(CodeQuestionError::Unreachable) => Err(match check_now(internet).await {
                    Some(Reach::Answered) => CodeQuestionError::NotAnswering,
                    Some(Reach::Unanswered | Reach::Unreachable) => CodeQuestionError::NoInternet,
                    None => CodeQuestionError::Unreachable,
                }),
                result => result,
            }
        };
        Ok((record, answer))
    }

    /// The models and which one is asked, or the line that says the feature is
    /// off.
    pub(crate) fn models(&self) -> Result<(&[ModelChoice], &ModelChoice), &'static str> {
        match &self.0 {
            State::Off => Err(OFF),
            State::Unusable(_) => Err(UNUSABLE),
            State::Ready(ready) => Ok((ready.models.all(), ready.selected())),
        }
    }

    /// Asks `name` from now on, until the next start. `false` when no model has
    /// that name.
    pub(crate) fn select(&self, name: &str) -> bool {
        let State::Ready(ready) = &self.0 else {
            return false;
        };
        let position = ready
            .models
            .all()
            .iter()
            .position(|model| model.name.eq_ignore_ascii_case(name));
        if let Some(position) = position {
            ready.selected.store(position, Ordering::Relaxed);
        }
        position.is_some()
    }
}

/// What a check made now finds; `None` when nothing checks.
async fn check_now(internet: Option<&InternetHandle>) -> Option<Reach> {
    internet?.check_now().await.ok()
}

#[cfg(test)]
#[path = "../../../tests/unit/features/code_questions/code_questions_tests.rs"]
mod tests;

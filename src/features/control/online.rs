//! "Are you online?": a check of the internet and a fixed answer, without the
//! model (offline 01, N8).

use super::Notice;
use crate::clients::internet::Reach;
use crate::features::internet::InternetHandle;

/// What is configured that needs the internet. Nothing else is named.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CloudFeatures {
    pub(crate) calendar: bool,
    pub(crate) code_questions: bool,
    pub(crate) web_search: bool,
}

impl CloudFeatures {
    /// What has to wait without internet, if anything does.
    pub(crate) fn must_wait(self) -> Option<String> {
        let waiting: Vec<&str> = [
            (self.calendar, "the calendar"),
            (self.web_search, "web searches"),
            (self.code_questions, "code questions"),
        ]
        .into_iter()
        .filter_map(|(is_on, name)| is_on.then_some(name))
        .collect();
        let (last, others) = waiting.split_last()?;
        let mut line = match others {
            [] => (*last).to_owned(),
            others => format!("{} and {last}", others.join(", ")),
        };
        // Every name above is ASCII.
        line[..1].make_ascii_uppercase();
        Some(format!("{line} must wait."))
    }
}

const ONLINE: &str = "Yes, sir. The internet works.";
const NO_INTERNET: &str = "No, sir. The network is there, but the internet is not.";
const NO_NETWORK: &str = "No, sir. I have no network at all.";
/// Said when nothing checks, which only a fault of Jarvis's own brings.
const CANNOT_TELL: &str = "I cannot tell right now, sir.";

/// Runs `Command::Online`. It asks for a check now and answers by what that one
/// check found: the proven state may still say online after one failed check,
/// and Darren asks about now. It takes as long as the check, at most seconds.
pub(crate) async fn online(internet: Option<&InternetHandle>, configured: CloudFeatures) -> Notice {
    let reached = match internet {
        Some(internet) => internet.check_now().await.ok(),
        None => None,
    };
    let missing = match reached {
        Some(Reach::Answered) => return Notice::Info(ONLINE.to_owned()),
        Some(Reach::Unanswered) => NO_INTERNET,
        Some(Reach::Unreachable) => NO_NETWORK,
        None => return Notice::Info(CANNOT_TELL.to_owned()),
    };
    Notice::Info(match configured.must_wait() {
        Some(waits) => format!("{missing} {waits}"),
        None => missing.to_owned(),
    })
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/online_tests.rs"]
mod tests;

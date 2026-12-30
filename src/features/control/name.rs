//! "Stop listening for your name" and "listen for your name": the switch and a
//! fixed answer, without the model (wake-word 05).

use super::Notice;
use crate::features::wake_word::{Answer, Calls, Switched, WakeWordStatus};
use crate::storage::WakeWordSwitch;

const NOW_OFF: &str = "Very well, sir.";
const NOW_ON: &str = "I am listening for my name, sir.";
const ALREADY_OFF: &str = "I had already stopped listening for my name, sir.";
const ALREADY_ON: &str = "I am already listening for my name, sir.";
const NOT_SET_UP: &str = "Listening for my name is not set up, sir.";
const NOT_WORKING: &str = "Listening for my name is not working, sir.";
/// Said when no answer came in time, which the switch may still take effect after.
const CANNOT_TELL: &str = "I cannot tell right now, sir.";

/// Runs `Command::ListenForName`. To switch on takes as long as the detector
/// needs to load and the microphone to give sound, at most seconds.
pub(crate) async fn listen_for_name(calls: &Calls, wanted: WakeWordSwitch) -> Notice {
    Notice::Info(reply(wanted, calls.switch(wanted).await).to_owned())
}

fn reply(wanted: WakeWordSwitch, switched: Switched) -> &'static str {
    let answer = match switched {
        Switched::NotSetUp => return NOT_SET_UP,
        Switched::NoAnswer => return CANNOT_TELL,
        Switched::Answered(answer) => answer,
    };
    let Answer { was, now } = answer;
    let had_it = was == Some(now);
    match (wanted, now) {
        (_, WakeWordStatus::Failed) => NOT_WORKING,
        (WakeWordSwitch::On, WakeWordStatus::On) if had_it => ALREADY_ON,
        (WakeWordSwitch::On, WakeWordStatus::On) => NOW_ON,
        (WakeWordSwitch::Off, WakeWordStatus::Off) if had_it => ALREADY_OFF,
        (WakeWordSwitch::Off, WakeWordStatus::Off) => NOW_OFF,
        // Another request came in between and had the last word.
        (WakeWordSwitch::On, WakeWordStatus::Off) | (WakeWordSwitch::Off, WakeWordStatus::On) => {
            CANNOT_TELL
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/name_tests.rs"]
mod tests;

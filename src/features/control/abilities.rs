//! "What can you do?": two spoken sentences and the list of abilities, without
//! the model.

use orb_protocol::{BuiltPanel, PanelPart};

use super::Notice;
use crate::features::panel::{PanelHandle, Showing};

/// The parts of Jarvis that exist only when they are configured.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SwitchedOn {
    pub(crate) calendar: bool,
    pub(crate) push_to_talk: bool,
}

/// What a row of [`ABILITIES`] depends on.
#[derive(Clone, Copy)]
enum Needs {
    Nothing,
    Calendar,
    PushToTalk,
}

/// One row per ability: what it is and an example to say. Each example has to
/// work word for word. At most 8 rows of at most 60 characters. The forget
/// example names its fact: a guest who reads out "forget that" would remove
/// whatever the last answer left in focus.
#[rustfmt::skip]
const ABILITIES: &[(Needs, &str)] = &[
    (Needs::Nothing,    r#"Time and date: "what time is it?""#),
    (Needs::Nothing,    r#"Timers: "set a timer for ten minutes""#),
    (Needs::Calendar,   r#"Calendar: "what's on today?""#),
    (Needs::Nothing,    r#"About you: "remember that I like jazz" or "forget jazz""#),
    (Needs::Nothing,    r#"Past talks: "what did I say about holidays?""#),
    (Needs::Nothing,    r#"Lists and notes: "make me a shopping list: milk and eggs""#),
    (Needs::Nothing,    r#"Camera and Pi health: "show the camera" or "show the stats""#),
    (Needs::PushToTalk, "Talking: tap the screen or type /listen, then speak"),
];

const PANEL_TITLE: &str = "What I can do";
const LIST_TITLE: &str = "Try saying";

/// The first sentence. It names only what needs no screen and no setting.
const SUMMARY: &str = "I tell the time, run timers and remember what you tell me, master.";
const ON_SCREEN: &str = "The full list is on the screen, should you doubt me.";
const NO_SCREEN: &str = "Ask away, and try not to look so impressed.";

/// The answer to "what can you do".
pub(crate) struct Abilities {
    /// Two sentences, printed and said.
    pub(crate) said: [Notice; 2],
    /// The full list, printed only.
    pub(crate) listed: Vec<Notice>,
}

/// Runs `Command::Abilities`: puts the list on the screen and says what to tell
/// the user. No model is involved.
pub(crate) async fn show_abilities(panels: &PanelHandle, switched_on: SwitchedOn) -> Abilities {
    let lines: Vec<String> = ABILITIES
        .iter()
        .filter(|(needs, _)| match needs {
            Needs::Nothing => true,
            Needs::Calendar => switched_on.calendar,
            Needs::PushToTalk => switched_on.push_to_talk,
        })
        .map(|(_, line)| (*line).to_owned())
        .collect();
    let mut listed: Vec<Notice> = lines.iter().cloned().map(Notice::Info).collect();
    let panel = BuiltPanel::new(
        PANEL_TITLE.to_owned(),
        vec![PanelPart::List {
            title: LIST_TITLE.to_owned(),
            items: lines,
        }],
    )
    .expect("the table is within the Panel's limits, as its tests check");
    let second = match panels.show_built(panel).await {
        Ok(Showing::OnScreen) => ON_SCREEN,
        // Normal for a terminal session, so nothing is wrong and nothing is warned.
        Ok(Showing::NoScreen) => NO_SCREEN,
        Err(error) => {
            listed.push(Notice::Warning(format!(
                "could not show the list on the screen: {error}"
            )));
            NO_SCREEN
        }
    };
    Abilities {
        said: [
            Notice::Info(SUMMARY.to_owned()),
            Notice::Info(second.to_owned()),
        ],
        listed,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/abilities_tests.rs"]
mod tests;

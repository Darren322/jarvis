//! The panel commands: "bring up the stats", "show the camera", "close it" and
//! "what's on the screen", without the model.

use orb_protocol::PanelName;

use super::Notice;
use crate::features::panel::{PanelHandle, Showing};

/// Runs `Command::Close`: closes the shown panel, if any, and says what happened.
/// No model is involved.
pub(crate) async fn close_panel(panels: &PanelHandle) -> Notice {
    if panels.shown().is_none() {
        return Notice::Info("No panel is open.".to_owned());
    }
    match panels.close().await {
        Ok(()) => Notice::Info("Panel closed.".to_owned()),
        Err(error) => Notice::Warning(format!("could not close the panel: {error}")),
    }
}

/// Runs `Command::Show`: shows `panel` (again, if it is already up, which
/// restarts its timeout) and says what happened. No model is involved.
pub(crate) async fn show_panel(panels: &PanelHandle, panel: PanelName) -> Notice {
    match panels.show(panel).await {
        Ok(Showing::NoScreen) => Notice::Info("No screen is connected to show it on.".to_owned()),
        Ok(Showing::OnScreen) => Notice::Info(match panel {
            PanelName::Stats => "Showing the stats.".to_owned(),
            PanelName::Camera => "Showing the camera.".to_owned(),
            // Never reached: `show` refuses these by name, and no phrase that
            // parses to `Show` names them.
            PanelName::Built
            | PanelName::Calendar
            | PanelName::Board
            | PanelName::Activity
            | PanelName::Memory
            | PanelName::Alerts
            | PanelName::Conversations
            | PanelName::Search => "Showing the panel.".to_owned(),
        }),
        Err(error) => Notice::Warning(format!("could not show the panel: {error}")),
    }
}

/// Runs `Command::WhatIsShown`: says which panel is on the screen. No model is involved.
pub(crate) fn what_is_shown(panels: &PanelHandle) -> Notice {
    Notice::Info(match panels.on_screen() {
        Some(panel) => format!("On the screen: {}.", panel.described()),
        None => "Nothing is on the screen.".to_owned(),
    })
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/panel_tests.rs"]
mod tests;

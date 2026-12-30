//! The microphone button (wake-word 05): whether Jarvis listens for his name
//! going out, and what the screen wants coming back.

use orb_protocol::{ToOrb, WakeWordStatus as OnWire};
use tokio::sync::{mpsc, watch};

use crate::features::wake_word::{SwitchHandle, WakeWordStatus};
use crate::storage::WakeWordSwitch;

fn message(status: WakeWordStatus) -> ToOrb {
    ToOrb::WakeWord {
        status: match status {
            WakeWordStatus::On => OnWire::On,
            WakeWordStatus::Off => OnWire::Off,
            WakeWordStatus::Failed => OnWire::Failed,
        },
    }
}

/// Sends the status to the orbs each time it is published, until the service or
/// the orb server is gone. Nothing is sent before the first status.
async fn publish_status(
    mut status: watch::Receiver<Option<WakeWordStatus>>,
    to_orb: mpsc::Sender<ToOrb>,
) {
    loop {
        let now = *status.borrow_and_update();
        if let Some(now) = now
            && to_orb.send(message(now)).await.is_err()
        {
            return;
        }
        if status.changed().await.is_err() {
            return;
        }
    }
}

/// Passes what the screen asks to the service. The answer is the next status.
async fn pass_on(mut taps: mpsc::Receiver<WakeWordSwitch>, switch: SwitchHandle) {
    while let Some(wanted) = taps.recv().await {
        switch.ask(wanted).await;
    }
}

/// Runs both directions of the button. Safe to drop at any `.await`.
pub(crate) async fn serve_wake_word(
    taps: mpsc::Receiver<WakeWordSwitch>,
    switch: SwitchHandle,
    to_orb: mpsc::Sender<ToOrb>,
) {
    tokio::join!(
        publish_status(switch.status(), to_orb),
        pass_on(taps, switch)
    );
}

#[cfg(test)]
#[path = "../../../tests/unit/interfaces/orb/wake_word_tests.rs"]
mod tests;
